//! One turn from start to end. The runner is separate from the request: closing the page neither loses the answer
//! nor cuts a change in half (BH-AGT-19).

use std::collections::HashMap;
use std::pin::pin;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use laravel::ai::{Agent, Event, FinishReason, Message, ProviderTarget, Response as Answer, Step, StoppedBy};
use laravel::ai::{InsufficientCredits, Overloaded, ProviderError, RateLimited};
use laravel::http::client::{ConnectionError, Error as HttpError};
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use laravel::task;
use tokio::sync::{Notify, watch};

use crate::agent::tools::PlannerAgent;
use crate::agent::{changes, prompt};
use crate::http::payloads::{PartPayload, TurnPayload};
use crate::models::{AiChange, AiTurn, NoticeCode, Provider, StoredPart, TurnStatus};

/// What the panel says until the first words arrive (BH-AGT-17).
pub const THINKING: &str = "Thinking";

const MAX_STEPS: usize = 25;
const MAX_STEP_TOKENS: u32 = 16_000;
const MAX_MINUTES: i64 = 10;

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
    // A runner that does not answer in time is left to the 60 seconds after which it counts as dead.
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
}

pub fn watch(turn: &AiTurn) -> TurnWatch {
    TurnWatch {
        turn_id: turn.id,
        user_id: turn.user_id,
        runner: live().get(&turn.id).map(|runner| runner.turn.clone()),
        begun: false,
        ended: false,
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

        match turn {
            Some(turn) => Ok(Some(shown(&turn).await?)),
            None => Ok(None),
        }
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

/// The turn as the person sees it, with its changes as they are now. A change that no part names yet comes last: a
/// tool can finish just as the turn is stopped, and what it did must be there to undo (BH-AGT-36).
pub async fn shown(turn: &AiTurn) -> laravel::Result<TurnPayload> {
    let changes = changes::for_turn(turn.id).await?;
    let mut payload = TurnPayload::new(turn, &changes);

    payload.parts.extend(
        changes
            .into_iter()
            .filter(|change| !names(&turn.parts, change.id))
            .map(|change| PartPayload::Change { change }),
    );

    Ok(payload)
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
        if answer.stopped_by == StoppedBy::MaxSteps {
            return Self::stopped(Some(NoticeCode::StepLimit));
        }
        if answer.finish_reason == FinishReason::ContentFilter {
            return Self::failed(NoticeCode::Declined);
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
}

impl Runner {
    fn new(turn: AiTurn, seen: watch::Sender<AiTurn>) -> Self {
        Self {
            turn,
            seen,
            unseen: false,
            finished: Vec::new(),
            step: String::new(),
        }
    }

    async fn run(mut self, provider: ProviderTarget, stop: Arc<Notify>) -> laravel::Result<()> {
        let ending = self.follow(provider, &stop).await?;

        self.name_changes().await?;
        self.turn.status = ending.status;
        self.turn.notice_code = ending.notice;
        self.turn.activity = None;
        self.turn.finished_at = Some(laravel::now().timestamp());
        // Not written when someone closed or deleted the turn meanwhile: then the row is what counts.
        if self.write().await? {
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
        let mut answer = agent
            .prompt(prompt::message(&self.turn.context, &self.turn.message))
            .messages(prompt::history(&self.turn).await?)
            .provider(provider)
            .model(self.turn.model.clone())
            .max_tokens(MAX_STEP_TOKENS)
            .max_steps(MAX_STEPS)
            .repair_unknown_tools(true)
            .cache_instructions(true)
            .cache_tool_definitions(true)
            .stream();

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
                    Some(Ok(Event::Finished(answer))) => return Ok(Ending::of(&answer)),
                    Some(Ok(event)) => self.take(event).await?,
                    Some(Err(error)) => return Ok(Ending::failed(self.notice_of(&error))),
                    None => return Ok(Ending::failed(NoticeCode::Other)),
                },
            }
        }
    }

    async fn take(&mut self, event: Event) -> laravel::Result<()> {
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
        if !text.is_empty() || !calls.is_empty() {
            self.finished
                .push(Message::assistant_step(text, String::new(), calls, Vec::new(), None));
        }
        if !step.tool_results.is_empty() {
            self.finished.push(Message::tool_results(step.tool_results));
        }

        let count = |tokens: u64| i64::try_from(tokens).unwrap_or(i64::MAX);
        self.turn.input_tokens += count(step.usage.input_tokens);
        self.turn.output_tokens += count(step.usage.output_tokens);
        self.turn.cache_read_tokens += count(step.usage.cache_read_input_tokens.unwrap_or(0));
        self.turn.cache_write_tokens += count(step.usage.cache_write_input_tokens.unwrap_or(0));
    }

    /// Writes the turn as it is now, so that a crash after any write leaves a turn that can be shown and replayed.
    /// `false` means the turn is no longer this runner's to go on with: it was stopped, closed or deleted.
    async fn write(&mut self) -> laravel::Result<bool> {
        let mut row = AiTurn::query().filter(AiTurn::id.eq(self.turn.id) & AiTurn::status.eq(TurnStatus::Running));
        if self.turn.is_running() {
            row = row.filter(AiTurn::stop_requested.eq(false));
        }

        let cut_off = (!self.step.is_empty()).then(|| Message::assistant(self.step.clone()));
        let messages: Vec<&Message> = self.finished.iter().chain(&cut_off).collect();

        let written = update!(row {
            status: self.turn.status,
            activity: self.turn.activity.clone(),
            parts: self.turn.parts.clone(),
            messages: serde_json::to_value(messages)?,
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
        let notice = notice_of(error, self.turn.provider);
        let status = error.downcast_ref::<ProviderError>().and_then(|error| error.status);

        // Never the error itself: a provider can repeat the key or the person's words in it.
        tracing::warn!(turn = %self.turn.id, provider = self.turn.provider.as_str(), ?notice, status, "The provider ended a turn");

        notice
    }
}

fn activity_of(tool: &str) -> &'static str {
    match tool {
        "get_schedule" => "Looking at your schedule",
        "find_tasks" => "Looking through your tasks",
        "add_task" => "Adding a task",
        "edit_task" => "Changing a task",
        "add_event" => "Adding an event",
        "edit_event" => "Changing an event",
        "ask_to_delete" => "Preparing a question for you",
        _ => THINKING,
    }
}

/// Which sentence of BH-AGT-35 an error of the provider is.
fn notice_of(error: &laravel::Error, provider: Provider) -> NoticeCode {
    if error.is::<InsufficientCredits>() {
        return NoticeCode::NoCredit;
    }
    if let Some(limited) = error.downcast_ref::<RateLimited>() {
        // OpenAI says "out of credit" with the status of "too many requests".
        return if provider == Provider::Openai && limited.message.contains("exceeded your current quota") {
            NoticeCode::NoCredit
        } else {
            NoticeCode::RateLimited
        };
    }
    // A stream cut in the middle, and one that stays silent too long, come as the client's own error, not as its parts.
    let connection = error.is::<ConnectionError>()
        || error
            .downcast_ref::<HttpError>()
            .is_some_and(|error| matches!(error, HttpError::Connection(_)));
    if error.is::<Overloaded>() || connection || error.is::<task::TimedOut>() {
        return NoticeCode::Unavailable;
    }
    let Some(error) = error.downcast_ref::<ProviderError>() else {
        return NoticeCode::Other;
    };

    let code = error.code.as_deref().unwrap_or_default();
    let message = error.message.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|words| message.contains(words));

    // The status alone does not tell these apart: they all come as a 400, or without one from inside a stream.
    if code == "context_length_exceeded"
        || says(&[
            "prompt is too long",
            "context window",
            "maximum context length",
            "maximum number of tokens",
        ])
    {
        return NoticeCode::TooLong;
    }
    if code == "invalid_api_key" || says(&["api key not valid", "incorrect api key"]) {
        return NoticeCode::KeyRefused;
    }
    if code == "model_not_found" || (says(&["model"]) && says(&["does not exist"])) {
        return NoticeCode::ModelGone;
    }

    match error.status {
        Some(401 | 403) => NoticeCode::KeyRefused,
        Some(402) => NoticeCode::NoCredit,
        Some(404) => NoticeCode::ModelGone,
        Some(413) => NoticeCode::TooLong,
        Some(429) => NoticeCode::RateLimited,
        Some(408 | 500..=599) => NoticeCode::Unavailable,
        _ => NoticeCode::Other,
    }
}
