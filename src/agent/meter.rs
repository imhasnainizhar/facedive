//! What requests on Facedive's own keys cost the person (docs/architecture/billing.md, "Decisions"). On the platform
//! the wallet is asked before each request and charged after it; in self-host nothing is.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use laravel::ai::{
    self, InsufficientCredits, Next, Overloaded, PendingStep, ProviderError, RateLimited, StepResult, Usage,
};
use laravel::db;
use laravel::http::client::Error as HttpError;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::task;
use serde::Serialize;

use crate::agent::run::MAX_MINUTES;
use crate::billing::prices;
use crate::billing::wallet::{self, Cost, Work};
use crate::config::facedive::Facedive;
use crate::models::{AiTurn, Provider, UnpaidRequest};
use crate::runs::powers::http::never_left;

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

/// Charges what a crash left behind, as an estimate. A row that cannot be charged is reported and left, so that it
/// holds up neither the others nor learning.
pub async fn charge_left_behind() -> laravel::Result<()> {
    let before = laravel::now().timestamp() - ABANDONED_MINUTES.minutes();
    let left_behind = UnpaidRequest::query()
        .filter(UnpaidRequest::created_at.lt(before))
        .get()
        .await?;

    for request in left_behind {
        if let Err(error) = charge(&request, Cost::Estimated(request.micros)).await {
            laravel::report(error);
        }
    }

    Ok(())
}

/// One request, from before it is sent until it is charged.
#[derive(Clone)]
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

    /// The request failed. A provider that refused it, or that it never reached, did no work and asks nothing for it;
    /// after anything else, such as silence or a cut connection, it may have worked and be billing us.
    pub fn failed(&mut self, error: &laravel::Error) {
        self.refused = self.streamed == 0 && self.real.is_none() && (is_refusal(error) || never_reached(error));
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

/// No connection, or a request that could not be built. A timeout does not say which side of the sending it hit.
fn never_reached(error: &laravel::Error) -> bool {
    match error.downcast_ref::<HttpError>() {
        Some(HttpError::Connection(connection)) => !connection.is_timeout() && never_left(connection),
        Some(HttpError::Invalid(_)) => true,
        _ => false,
    }
}

/// What a request outside a turn reports that it used. Read between the steps, because an answer that does not fit its
/// type is dropped, and its usage with it.
#[derive(Clone, Default)]
pub struct Reported(Arc<Mutex<Usage>>);

impl Reported {
    pub fn usage(&self) -> Usage {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl ai::Middleware for Reported {
    async fn handle(&self, step: PendingStep, next: Next) -> laravel::Result<StepResult> {
        let reported = self.clone();

        Ok(next.run(step).await?.on_complete(move |answer| {
            *reported.0.lock().unwrap_or_else(PoisonError::into_inner) = answer.usage.clone();
        }))
    }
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
    /// Held while a request is written down or charged, so that the end of the turn waits for it.
    writing: Arc<tokio::sync::Mutex<()>>,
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
            writing: Arc::default(),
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
        let _writing = self.writing.lock().await;
        let sent = {
            let mut now = self.now();
            now.ended = true;
            now.sent
        };
        self.charge_sent().await?;

        // Written for a step that never left, because the turn ended first.
        UnpaidRequest::query()
            .filter(UnpaidRequest::turn_id.eq(self.turn_id) & UnpaidRequest::step.ge(sent))
            .delete()
            .await
            .map(drop)
    }

    /// Charges the request that was sent. It stays in `now` until the charge is committed, so that one that fails is
    /// tried again when the turn ends.
    async fn charge_sent(&self) -> laravel::Result<()> {
        let request = {
            let now = self.now();
            now.request
                .clone()
                .filter(|request| request.row.step.is_some_and(|step| step < now.sent))
        };
        if let Some(request) = request {
            request.close().await?;
            self.now().request = None;
        }

        Ok(())
    }

    /// Charges the step before and writes down the next one. `false` when that one must not be sent.
    async fn prepare(&self, number: i32, model: &str, prompt: Usage) -> laravel::Result<bool> {
        let _writing = self.writing.lock().await;
        self.charge_sent().await?;
        if self.now().ended {
            return Ok(false);
        }

        let turn_step = Some((self.turn_id, number));
        let Some(request) = Metered::open(self.user_id, turn_step, self.provider, model, prompt).await? else {
            return Ok(false);
        };
        self.now().request = Some(request);

        Ok(true)
    }
}

impl ai::Middleware for Meter {
    async fn handle(&self, step: PendingStep, next: Next) -> laravel::Result<StepResult> {
        let number = i32::try_from(step.number)?;
        let prompt = prompt_for(&step)?;
        let (meter, model) = (self.clone(), step.model.clone());
        // In a task of its own: a stop drops this future, and must not cut off a charge or a row half way.
        let may_send = task::spawn(async move { meter.prepare(number, &model, prompt).await }).await??;
        if !may_send {
            return Ok(StepResult::stop());
        }
        {
            // Nothing is awaited from here until the request leaves, so the turn cannot end unnoticed in between.
            let mut now = self.now();
            if now.ended {
                return Ok(StepResult::stop());
            }
            now.sent = number + 1;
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
