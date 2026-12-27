//! One turn from start to end. The runner is separate from the request: closing the page neither loses the answer
//! nor cuts a change in half (BH-AGT-19).

use std::collections::HashMap;
use std::pin::pin;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use laravel::ai::ProviderError;
use laravel::ai::{Agent, Event, FinishReason, Message, ProviderTarget, Response as Answer, Step, Stop, StoppedBy};
use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use laravel::task;
use laravel::time::Timestamp;
use serde_json::Value;
use tokio::sync::{Notify, watch};

use crate::agent::changes;
use crate::agent::meter::Meter;
use crate::agent::notice::{THINKING, activity_of, classify_error};
use crate::agent::prompt;
use crate::agent::tools::PlannerAgent;
use crate::http::payloads::{ChangePayload, PartPayload, RememberedPayload, TurnPayload};
use crate::memory::{store, suggest};
use crate::models::{AiChange, AiTurn, Feature, NoticeCode, StoredPart, TurnStatus, User};

const MAX_STEPS: usize = 25;
const MAX_STEP_TOKENS: u32 = 16_000;
pub(super) const MAX_MINUTES: i64 = 10;

/// A runner in this process, for whoever watches or stops its turn.
#[derive(Clone)]
struct Live {
    turn: watch::Receiver<AiTurn>,
    stop: Arc<Notify>,
}

static LIVE: LazyLock<Mutex<HashMap<Uuid, Live>>> = LazyLock::new(Mutex::default);

fn live() -> MutexGuard<'static, HashMap<Uuid, Live>> {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the runner off the list however its task ends.
struct Listed(Uuid);

impl Drop for Listed {
    fn drop(&mut self) {
        live().remove(&self.0);
    }
}

/// Spawns the runner of a stored, running turn and returns at once.
pub async fn start(turn: AiTurn, provider: ProviderTarget) -> laravel::Result<()> {
    let id = turn.id;
    let stop = Arc::new(Notify::new());
    let (seen, watched) = watch::channel(turn.clone());
    live().insert(
        id,
        Live {
            turn: watched,
            stop: stop.clone(),
        },
    );
    let listed = Listed(id);

    let started = task::background(async move {
        let _listed = listed;
        let runner = Runner::new(turn, seen);

        // In a task of its own, so a panic in it still ends the turn.
        match task::spawn(runner.run(provider, stop)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                close_broken(id).await?;
                Err(error)
            }
            Err(panic) => {
                close_broken(id).await?;
                Err(panic.into())
            }
        }
    });
    if started.is_err() {
        close_broken(id).await?;
    }

    started
}

/// Ends a turn whose runner is gone, with what the last checkpoint kept.
async fn close_broken(id: Uuid) -> laravel::Result<()> {
    update!(AiTurn::query().filter(AiTurn::id.eq(id) & AiTurn::status.eq(TurnStatus::Running)) {
        status: TurnStatus::Failed,
        notice_code: Some(NoticeCode::Other),
        activity: None::<String>,
        finished_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(())
}

/// Asks the runner of the turn to stop and waits a moment for it, so the person can send again at once. What was
/// written and changed stays (BH-AGT-18). Also fine when the turn already ended.
pub async fn stop(turn: &AiTurn) -> laravel::Result<()> {
    // The row reaches a runner in another process at its next checkpoint, the signal one in this process at once.
    update!(AiTurn::query().filter(AiTurn::id.eq(turn.id) & AiTurn::status.eq(TurnStatus::Running)) {
        stop_requested: true,
    })
    .await?;
    if let Some(runner) = live().get(&turn.id) {
        runner.stop.notify_one();
    }

    let mut watched = watch(turn);
    let ended = task::timeout(3.seconds(), async {
        while watched.next().await?.is_some() {}
        laravel::Result::Ok(())
    });
    // A runner that does not answer in time is left to `AiTurn::close_dead`.
    ended.await.unwrap_or(Ok(()))
}

/// Follows a turn: the first call answers with the turn as it is, each later one waits for a newer version, and
/// `None` comes after the one whose status is not running, or when the turn was deleted.
pub struct TurnWatch {
    turn_id: Uuid,
    user_id: Uuid,
    runner: Option<watch::Receiver<AiTurn>>,
    begun: bool,
    ended: bool,
    /// The changes as last read, with their count and newest `updated_at` then: read again only when those differ.
    changes: Vec<ChangePayload>,
    read_at: Option<(u64, Option<Timestamp>)>,
}

pub fn watch(turn: &AiTurn) -> TurnWatch {
    TurnWatch {
        turn_id: turn.id,
        user_id: turn.user_id,
        runner: live().get(&turn.id).map(|runner| runner.turn.clone()),
        begun: false,
        ended: false,
        changes: Vec::new(),
        read_at: None,
    }
}

impl TurnWatch {
    pub async fn next(&mut self) -> laravel::Result<Option<TurnPayload>> {
        if self.ended {
            return Ok(None);
        }
        if self.begun {
            self.changed().await;
        }
        self.begun = true;

        let turn = match &mut self.runner {
            Some(runner) => Some(runner.borrow_and_update().clone()),
            None => {
                AiTurn::close_dead(self.user_id).await?;
                AiTurn::find(self.turn_id).await?
            }
        };
        self.ended = turn.as_ref().is_none_or(|turn| !turn.is_running());

        let Some(turn) = turn else {
            return Ok(None);
        };
        // What the changes say, not only how many: an Undo in another tab alters one and adds none.
        let written = AiChange::query().filter(AiChange::turn_id.eq(turn.id));
        let mark = (written.count().await?, written.max(AiChange::updated_at).await?);
        if self.ended || self.read_at != Some(mark) {
            self.changes = changes::for_turn(turn.id).await?;
            self.read_at = Some(mark);
        }

        let memories = store::remembered(turn.user_id, &memory_ids(&turn)).await?;

        Ok(Some(payload_of(&turn, &self.changes, &memories)))
    }

    /// The runner of another process cannot tell us, so its row is read once a second.
    async fn changed(&mut self) {
        match &mut self.runner {
            Some(runner) => {
                if runner.changed().await.is_err() {
                    self.runner = None;
                }
            }
            None => task::sleep(1.seconds()).await,
        }
    }
}

/// The turn as the person sees it, with its changes as they are now.
pub async fn shown(turn: &AiTurn) -> laravel::Result<TurnPayload> {
    Ok(shown_all(std::slice::from_ref(turn)).await?.remove(0))
}

/// Turns of one person as they see them, all their changes and memories read together.
pub async fn shown_all(turns: &[AiTurn]) -> laravel::Result<Vec<TurnPayload>> {
    let ids: Vec<Uuid> = turns.iter().map(|turn| turn.id).collect();
    let mut changes = changes::of_turns(&ids).await?;
    let memories = match turns.first() {
        Some(turn) => {
            let ids: Vec<Uuid> = turns.iter().flat_map(memory_ids).collect();
            store::remembered(turn.user_id, &ids).await?
        }
        None => Vec::new(),
    };

    Ok(turns
        .iter()
        .map(|turn| payload_of(turn, &changes.remove(&turn.id).unwrap_or_default(), &memories))
        .collect())
}

fn memory_ids(turn: &AiTurn) -> Vec<Uuid> {
    turn.parts
        .iter()
        .filter_map(|part| match part {
            StoredPart::Memory { memory_id } => Some(*memory_id),
            _ => None,
        })
        .collect()
}

/// A change that no part names yet comes last: a tool can finish just as the turn is stopped, and what it did must be
/// there to undo (BH-AGT-36).
fn payload_of(turn: &AiTurn, changes: &[ChangePayload], memories: &[RememberedPayload]) -> TurnPayload {
    let mut payload = TurnPayload::new(turn, changes, memories);

    payload.parts.extend(
        changes
            .iter()
            .filter(|change| !names(&turn.parts, change.id))
            .map(|change| PartPayload::Change { change: change.clone() }),
    );

    payload
}

fn names(parts: &[StoredPart], change: Uuid) -> bool {
    parts
        .iter()
        .any(|part| matches!(part, StoredPart::Change { change_id } if *change_id == change))
}

struct Ending {
    status: TurnStatus,
    notice: Option<NoticeCode>,
}

impl Ending {
    fn stopped(notice: Option<NoticeCode>) -> Self {
        Self {
            status: TurnStatus::Stopped,
            notice,
        }
    }

    fn failed(notice: NoticeCode) -> Self {
        Self {
            status: TurnStatus::Failed,
            notice: Some(notice),
        }
    }

    fn of(answer: &Answer) -> Self {
        // Only the meter stands between the steps, and it stops a turn that nothing is left for.
        if answer.stopped_by == StoppedBy::Middleware {
            return Self::stopped(Some(NoticeCode::NoMoney));
        }
        if answer.stopped_by == StoppedBy::MaxSteps {
            return Self::stopped(Some(NoticeCode::StepLimit));
        }
        if answer.finish_reason == FinishReason::ContentFilter {
            return Self::failed(NoticeCode::Declined);
        }
        if answer.finish_reason == FinishReason::Length {
            return Self::stopped(Some(NoticeCode::LengthLimit));
        }

        Self {
            status: TurnStatus::Done,
            notice: None,
        }
    }
}

struct Runner {
    turn: AiTurn,
    seen: watch::Sender<AiTurn>,
    /// Whether `turn` is newer than what `seen` holds.
    unseen: bool,
    /// The messages of the finished steps, as the next turn replays them.
    finished: Vec<Message>,
    /// The text of the step being written.
    step: String,
    meter: Option<Meter>,
}

impl Runner {
    fn new(turn: AiTurn, seen: watch::Sender<AiTurn>) -> Self {
        Self {
            meter: Meter::of(&turn),
            turn,
            seen,
            unseen: false,
            finished: Vec::new(),
            step: String::new(),
        }
    }

    async fn run(mut self, provider: ProviderTarget, stop: Arc<Notify>) -> laravel::Result<()> {
        let ending = self.follow(provider, &stop).await;
        // What was written is kept also when the charge fails: `meter::charge_left_behind` makes it later.
        if let Some(meter) = &self.meter
            && let Err(error) = meter.end().await
        {
            laravel::report(error);
        }
        let ending = ending?;

        self.name_changes().await?;
        self.turn.status = ending.status;
        self.turn.notice_code = ending.notice;
        self.turn.activity = None;
        self.turn.finished_at = Some(laravel::now().timestamp());
        // Not written when someone closed or deleted the turn meanwhile: then the row is what counts.
        if self.write_ending().await? {
            self.seen.send_replace(self.turn);
        }

        Ok(())
    }

    /// Reads the answer until it ends, or until it is stopped. Returning drops the stream, and with it the request to
    /// the provider and any tool call that has not finished.
    async fn follow(&mut self, provider: ProviderTarget, stop: &Notify) -> laravel::Result<Ending> {
        let agent = PlannerAgent {
            user_id: self.turn.user_id,
            turn_id: self.turn.id,
        };
        let mut request = agent
            .prompt(prompt::message(&self.turn))
            .messages(prompt::history(&self.turn).await?)
            .provider(provider)
            .model(self.turn.model.clone())
            .max_tokens(MAX_STEP_TOKENS)
            .max_steps(MAX_STEPS)
            .repair_unknown_tools(true)
            .stop_when(Stop::when(|so_far| so_far.steps.last().is_some_and(cut_in_a_call)))
            .cache_instructions(true)
            .cache_tool_definitions(true);
        if let Some(meter) = &self.meter {
            request = request.middleware(meter.clone());
        }
        let mut answer = request.stream();

        // Asked before every event, so it also ends an answer that never stops arriving.
        let mut too_long = pin!(task::sleep(MAX_MINUTES.minutes()));
        let mut tick = pin!(task::sleep(100.milliseconds()));
        let mut written = Instant::now();

        loop {
            task::select! {
                biased;
                () = stop.notified() => return Ok(Ending::stopped(None)),
                () = &mut too_long => return Ok(Ending::failed(NoticeCode::Interrupted)),
                () = &mut tick => {
                    if self.unseen {
                        self.seen.send_replace(self.turn.clone());
                        self.unseen = false;
                    }
                    if written.elapsed().as_secs() >= 1 {
                        if !self.write().await? {
                            return Ok(Ending::stopped(None));
                        }
                        written = Instant::now();
                    }
                    tick.set(task::sleep(100.milliseconds()));
                }
                event = answer.next() => match event {
                    Some(Ok(Event::Finished(answer))) => return self.ending_of(&answer).await,
                    Some(Ok(event)) => self.take(event).await?,
                    Some(Err(error)) => {
                        if let Some(meter) = &self.meter {
                            meter.failed(&error);
                        }
                        return Ok(Ending::failed(self.notice_of(&error)));
                    }
                    None => return Ok(Ending::failed(NoticeCode::Other)),
                },
            }
        }
    }

    async fn ending_of(&self, answer: &Answer) -> laravel::Result<Ending> {
        let mut ending = Ending::of(answer);
        // Nothing is left for a Basic person either, so the meter stops their turn in the same way.
        if ending.notice == Some(NoticeCode::NoMoney) {
            let person = User::find(self.turn.user_id).await?.or_abort(404)?;
            if !person.can(Feature::Agent) {
                ending.notice = Some(NoticeCode::NeedsPro);
            }
        }

        Ok(ending)
    }

    async fn take(&mut self, event: Event) -> laravel::Result<()> {
        if let Some(meter) = &self.meter
            && let Event::TextDelta { delta, .. }
            | Event::ReasoningDelta { delta, .. }
            | Event::ToolInputDelta { delta, .. } = &event
        {
            meter.streamed(delta);
        }

        match event {
            Event::StepStart { .. } => self.now_doing(THINKING),
            Event::TextDelta { delta, .. } => self.append(&delta),
            Event::ToolInputStart { tool_name, .. } => self.now_doing(activity_of(&tool_name)),
            Event::ToolCall(call) => self.now_doing(activity_of(&call.name)),
            Event::ToolResult { preliminary: false, .. } => self.name_changes().await?,
            Event::StepFinish(step) => {
                self.keep(step);
                self.write().await?;
            }
            _ => {}
        }

        Ok(())
    }

    fn now_doing(&mut self, activity: &str) {
        self.turn.activity = Some(activity.to_owned());
        self.unseen = true;
    }

    /// Text goes on in the last part while one step writes it. A new step, or a change in between, starts a new part.
    fn append(&mut self, delta: &str) {
        // PostgreSQL stores no NUL character.
        let delta = delta.replace('\0', "");
        if delta.is_empty() {
            return;
        }

        match self.turn.parts.last_mut() {
            Some(StoredPart::Text { text }) if !self.step.is_empty() => text.push_str(&delta),
            _ => self.turn.parts.push(StoredPart::Text { text: delta.clone() }),
        }
        self.step.push_str(&delta);
        self.turn.activity = None;
        self.unseen = true;
    }

    /// Adds the changes the tools made since, after the text that led to them.
    async fn name_changes(&mut self) -> laravel::Result<()> {
        let made: Vec<AiChange> = AiChange::query()
            .filter(AiChange::turn_id.eq(self.turn.id))
            .order_by(AiChange::position.asc())
            .get()
            .await?;

        for change in made {
            if !names(&self.turn.parts, change.id) {
                self.turn.parts.push(StoredPart::Change { change_id: change.id });
                self.unseen = true;
            }
        }

        Ok(())
    }

    /// Keeps a finished step for the next turn, without its reasoning, which only this provider and this turn can use.
    /// A call without a result is left out, because every provider refuses one.
    fn keep(&mut self, step: Step) {
        let mut calls = step.tool_calls;
        calls.retain(|call| step.tool_results.iter().any(|result| result.id == call.id));

        let text = std::mem::take(&mut self.step);
        let mut messages = Vec::new();
        if !text.is_empty() || !calls.is_empty() {
            messages.push(Message::assistant_step(text, String::new(), calls, Vec::new(), None));
        }
        if !step.tool_results.is_empty() {
            messages.push(Message::tool_results(step.tool_results));
        }
        self.finished.extend(prompt::sendable(messages));

        let count = |tokens: u64| i64::try_from(tokens).unwrap_or(i64::MAX);
        self.turn.input_tokens += count(step.usage.input_tokens);
        self.turn.output_tokens += count(step.usage.output_tokens);
        self.turn.cache_read_tokens += count(step.usage.cache_read_input_tokens.unwrap_or(0));
        self.turn.cache_write_tokens += count(step.usage.cache_write_input_tokens.unwrap_or(0));
    }

    /// A draft that is done replaces the earlier ones, also when it suggested nothing and so never called the tool that
    /// does (BR-MEM-21).
    async fn write_ending(&self) -> laravel::Result<bool> {
        if self.turn.status != TurnStatus::Done || self.turn.draft_first.is_none() {
            return self.write().await;
        }

        db::transaction(async |_| {
            User::hold(self.turn.user_id).await?;
            let written = self.write().await?;
            if written {
                suggest::replace_earlier(self.turn.user_id, self.turn.id).await?;
            }

            Ok(written)
        })
        .await
    }

    /// Writes the turn as it is now, so that a crash after any write leaves a turn that can be shown and replayed.
    /// `false` means the turn is no longer this runner's to go on with: it was stopped, closed or deleted.
    async fn write(&self) -> laravel::Result<bool> {
        let mut row = AiTurn::query().filter(AiTurn::id.eq(self.turn.id) & AiTurn::status.eq(TurnStatus::Running));
        if self.turn.is_running() {
            row = row.filter(AiTurn::stop_requested.eq(false));
        }

        let cut_off = (!self.step.trim().is_empty()).then(|| Message::assistant(self.step.clone()));
        let messages: Vec<&Message> = self.finished.iter().chain(&cut_off).collect();
        let mut messages = serde_json::to_value(messages)?;
        without_nul(&mut messages);

        let written = update!(row {
            status: self.turn.status,
            activity: self.turn.activity.clone(),
            parts: self.turn.parts.clone(),
            messages,
            notice_code: self.turn.notice_code,
            input_tokens: self.turn.input_tokens,
            output_tokens: self.turn.output_tokens,
            cache_read_tokens: self.turn.cache_read_tokens,
            cache_write_tokens: self.turn.cache_write_tokens,
            beat_at: laravel::now().timestamp(),
            finished_at: self.turn.finished_at,
        })
        .await?;

        Ok(written > 0)
    }

    fn notice_of(&self, error: &laravel::Error) -> NoticeCode {
        let notice = classify_error(error, self.turn.provider);
        let status = error.downcast_ref::<ProviderError>().and_then(|error| error.status);

        // Never the error itself: a provider can repeat the key or the person's words in it.
        tracing::warn!(turn = %self.turn.id, provider = self.turn.provider.as_str(), ?notice, status, "The provider ended a turn");

        notice
    }
}

/// A step the token limit ended in the middle of a call. Its arguments are no object, and every provider answers 400 to
/// the next request that carries them (BH-AGT-35); whole calls of the step have run and stay.
fn cut_in_a_call(step: &Step) -> bool {
    step.finish_reason == FinishReason::Length && step.tool_calls.iter().any(|call| !call.arguments.is_object())
}

/// PostgreSQL stores no NUL character, in text or in a key of `jsonb`; a model can send one in a tool's arguments.
fn without_nul(value: &mut Value) {
    match value {
        Value::String(text) if text.contains('\0') => *text = text.replace('\0', ""),
        Value::Array(items) => items.iter_mut().for_each(without_nul),
        Value::Object(fields) => {
            for (key, mut field) in std::mem::take(fields) {
                without_nul(&mut field);
                fields.insert(key.replace('\0', ""), field);
            }
        }
        _ => {}
    }
}
