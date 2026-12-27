//! What requests on Facedive's own keys cost the person (docs/architecture/billing.md, "Decisions"). On the platform
//! the wallet is asked before each request and charged after it; in self-host nothing is.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use laravel::ai::{
    self, InsufficientCredits, Next, Overloaded, PendingStep, ProviderError, RateLimited, StepResult, Usage,
};
use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use serde::Serialize;

use crate::agent::run::MAX_MINUTES;
use crate::billing::prices;
use crate::billing::wallet::{self, Cost, Work};
use crate::config::facedive::Facedive;
use crate::models::{AiTurn, Provider, UnpaidRequest};

const CHARACTERS_PER_TOKEN: usize = 4;

/// A request this old has nobody left who would charge it.
const ABANDONED_MINUTES: i64 = 15;
const _: () = assert!(MAX_MINUTES < ABANDONED_MINUTES);

/// Whether AI work is charged here: on the platform.
pub fn is_on() -> bool {
    laravel::config().section::<Facedive>().pays_for_ai()
}

/// Whether the person can pay for AI work now. Always so in self-host, where their own key pays.
pub async fn can_pay(user_id: Uuid) -> laravel::Result<bool> {
    if !is_on() {
        return Ok(true);
    }

    Ok(wallet::left(user_id).await?.micros > 0)
}

/// Charges what a crash left behind, as an estimate.
pub async fn charge_left_behind() -> laravel::Result<()> {
    let before = laravel::now().timestamp() - ABANDONED_MINUTES.minutes();
    let left_behind = UnpaidRequest::query()
        .filter(UnpaidRequest::created_at.lt(before))
        .get()
        .await?;

    for request in left_behind {
        charge(&request, Cost::Estimated(request.micros)).await?;
    }

    Ok(())
}

/// One request, from before it is sent until it is charged.
pub struct Metered {
    row: UnpaidRequest,
    provider: Provider,
    prompt: Usage,
    streamed: usize,
    real: Option<i64>,
    refused: bool,
}

impl Metered {
    /// `None` when the person has nothing left, or the model has no price: then the request must not be sent.
    pub async fn open(
        user_id: Uuid,
        turn_step: Option<(Uuid, i32)>,
        provider: Provider,
        model: &str,
        prompt: Usage,
    ) -> laravel::Result<Option<Self>> {
        let Some(micros) = prices::cost(provider, model, &prompt) else {
            return Ok(None);
        };
        if !can_pay(user_id).await? {
            return Ok(None);
        }

        let row = create!(UnpaidRequest {
            id: uuid7(),
            user_id,
            turn_id: turn_step.map(|(turn_id, _)| turn_id),
            step: turn_step.map(|(_, step)| step),
            model,
            micros,
        })
        .await?;

        Ok(Some(Self {
            row,
            provider,
            prompt,
            streamed: 0,
            real: None,
            refused: false,
        }))
    }

    /// The provider said what the request used. A report without a prompt is no report.
    pub fn answered(&mut self, usage: &Usage) {
        if usage.input_tokens > 0 {
            self.real = prices::cost(self.provider, &self.row.model, usage);
        }
    }

    /// The request failed. A provider that refused it did no work and asks nothing for it; after anything else, such as
    /// silence or a cut connection, it may have worked and be billing us.
    pub fn failed(&mut self, error: &laravel::Error) {
        self.refused = self.streamed == 0 && self.real.is_none() && is_refusal(error);
    }

    /// Charges the request, unless it cost nothing.
    pub async fn close(self) -> laravel::Result<()> {
        if self.refused {
            return self.row.delete().await;
        }

        let cost = match self.real {
            Some(micros) => Cost::Real(micros),
            None => Cost::Estimated(self.estimate()),
        };

        charge(&self.row, cost).await
    }

    fn estimate(&self) -> i64 {
        let used = Usage {
            output_tokens: tokens(self.streamed),
            ..self.prompt.clone()
        };

        prices::cost(self.provider, &self.row.model, &used).unwrap_or(self.row.micros)
    }
}

/// The charge and the end of the row are one, so no crash can leave both or neither.
async fn charge(request: &UnpaidRequest, cost: Cost) -> laravel::Result<()> {
    let work = match (request.turn_id, request.step) {
        (Some(turn_id), Some(step)) => Work::Turn {
            turn_id,
            step: step.unsigned_abs(),
        },
        _ => Work::Learning { request_id: request.id },
    };

    db::transaction(async |_| {
        wallet::charge(request.user_id, work, &request.model, cost).await?;
        UnpaidRequest::query()
            .filter(UnpaidRequest::id.eq(request.id))
            .delete()
            .await
            .map(drop)
    })
    .await
}

fn is_refusal(error: &laravel::Error) -> bool {
    error.is::<RateLimited>()
        || error.is::<Overloaded>()
        || error.is::<InsufficientCredits>()
        || error
            .downcast_ref::<ProviderError>()
            .is_some_and(|error| error.status.is_some())
}

/// A prompt of this many characters, for a request that may never report its own.
pub fn prompt_of(characters: usize) -> Usage {
    Usage {
        input_tokens: tokens(characters),
        ..Usage::default()
    }
}

fn tokens(characters: usize) -> u64 {
    characters.div_ceil(CHARACTERS_PER_TOKEN) as u64
}

/// Charges the steps of one turn. It stands between the steps, because the framework sends the next request without
/// waiting for whoever reads the answer.
#[derive(Clone)]
pub struct Meter {
    user_id: Uuid,
    turn_id: Uuid,
    provider: Provider,
    now: Arc<Mutex<Now>>,
}

#[derive(Default)]
struct Now {
    request: Option<Metered>,
    /// How many steps were sent.
    sent: i32,
    /// The turn ended: no further request may leave.
    ended: bool,
}

impl Meter {
    /// `None` in self-host, where nothing is charged.
    pub fn of(turn: &AiTurn) -> Option<Self> {
        is_on().then(|| Self {
            user_id: turn.user_id,
            turn_id: turn.id,
            provider: turn.provider,
            now: Arc::default(),
        })
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn streamed(&self, text: &str) {
        if let Some(request) = &mut self.now().request {
            request.streamed += text.chars().count();
        }
    }

    pub fn failed(&self, error: &laravel::Error) {
        if let Some(request) = &mut self.now().request {
            request.failed(error);
        }
    }

    /// The turn is over, however it ended: its last step is charged and no other can leave.
    pub async fn end(&self) -> laravel::Result<()> {
        let (last, sent) = {
            let mut now = self.now();
            now.ended = true;
            (now.request.take(), now.sent)
        };
        if let Some(request) = last {
            request.close().await?;
        }

        // Written for a step that never left, because the turn ended first.
        UnpaidRequest::query()
            .filter(UnpaidRequest::turn_id.eq(self.turn_id) & UnpaidRequest::step.ge(sent))
            .delete()
            .await
            .map(drop)
    }
}

impl ai::Middleware for Meter {
    async fn handle(&self, step: PendingStep, next: Next) -> laravel::Result<StepResult> {
        let earlier = self.now().request.take();
        if let Some(request) = earlier {
            request.close().await?;
        }

        let number = i32::try_from(step.number)?;
        let prompt = prompt_for(&step)?;
        let opened = Metered::open(
            self.user_id,
            Some((self.turn_id, number)),
            self.provider,
            &step.model,
            prompt,
        )
        .await?;
        let Some(request) = opened else {
            return Ok(StepResult::stop());
        };
        let unsent = {
            // Nothing is awaited from here until the request leaves, so the turn cannot end unnoticed in between.
            let mut now = self.now();
            if now.ended {
                Some(request)
            } else {
                now.request = Some(request);
                now.sent = number + 1;
                None
            }
        };
        if let Some(request) = unsent {
            // The turn ended while this was written, so it may have missed the row: nothing was sent.
            request.row.delete().await?;
            return Ok(StepResult::stop());
        }

        let meter = self.clone();
        Ok(next.run(step).await?.on_complete(move |answer| {
            if let Some(request) = &mut meter.now().request {
                request.answered(&answer.usage);
            }
        }))
    }
}

/// What the step's prompt uses, should the provider never say: the prompt of the step before, its answer and what its
/// tools returned. A first step has none before it, so its whole text is counted.
fn prompt_for(step: &PendingStep) -> laravel::Result<Usage> {
    let Some(before) = step.steps.last().filter(|before| before.usage.input_tokens > 0) else {
        return Ok(prompt_of(
            characters(&step.instructions)? + characters(&step.messages)? + characters(&step.tools)?,
        ));
    };

    let usage = &before.usage;
    let cached = usage.cache_read_input_tokens.unwrap_or(0) + usage.cache_write_input_tokens.unwrap_or(0);

    Ok(Usage {
        input_tokens: usage.input_tokens + usage.output_tokens + tokens(characters(&before.tool_results)?),
        cache_read_input_tokens: Some(cached),
        ..Usage::default()
    })
}

fn characters(part: &impl Serialize) -> laravel::Result<usize> {
    Ok(serde_json::to_string(part)?.chars().count())
}
