//! The drafted week: the agent's turn, the check of what it suggests, and the person's answer (BR-MEM-17 to 21).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use laravel::ai::Schema;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::civil::{Date, DateTime};
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{InvalidInput, Sometimes};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::actions::{Source, day, minute_of_day};
use crate::agent::item::Item;
use crate::agent::refusal::refuse;
use crate::agent::{self, NewTurn, Sent, changes};
use crate::http::payloads::{ChangePayload, UndoAllPayload};
use crate::models::{AiChange, AiTurn, Event, Suggestion, SuggestionState, Tag, Task, TaskStatus, User};
use crate::planner::tasks::{self, Creation, EditTask, NewTask};
use crate::planner::{self, OUTSIDE_CALENDAR, Week};

/// The most blocks one call of the tool takes.
pub const MAX_PROPOSED: usize = 50;

const MESSAGE: &str = "Plan my week";

/// Well past the longest a turn may run.
const DRAFT_KEPT: Duration = Duration::from_secs(60 * 60);

/// The body of POST /week-draft.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct DraftWeek {
    pub week_start: Date,
}

/// The query of GET /suggestions.
#[laravel::query]
pub struct SuggestionRange {
    pub from: Date,
    pub to: Date,
}

/// The body of POST /suggestions/accept and /dismiss.
#[laravel::input]
#[validate(authenticated)]
pub struct SuggestionIds {
    #[validate(required)]
    pub ids: Vec<Uuid>,
}

/// One block as the tool `suggest_times` gets it from the model: `date` is `YYYY-MM-DD` and `start` is `HH:MM` on the
/// person's clock.
#[derive(Debug, Clone, Serialize, Deserialize, Schema)]
pub struct ProposedTime {
    /// The unfinished task it places; leave out to propose a new block.
    pub task_id: Option<String>,
    /// Only for a new block.
    pub title: Option<String>,
    pub date: String,
    pub start: String,
    pub minutes: i32,
    pub tag: Option<Tag>,
    /// A few words on why it is there, at most 120 characters.
    pub why: String,
}

/// The days a "Plan my week" turn places blocks on.
#[derive(Clone, Copy)]
pub struct Draft {
    first: Date,
    last: Date,
}

impl Draft {
    /// Added to the instructions of the turn that drafts.
    pub fn instructions(&self) -> String {
        let named = |day: Date| format!("{} {day}", day.strftime("%A"));

        format!(
            "The person pressed Plan my week. Draft the days from {} to {}. Look at the schedule and the open tasks, \
             then call suggest_times. In this answer you only suggest: add and change nothing, and do not say that \
             anything is on the calendar, because the person accepts or dismisses each suggestion.",
            named(self.first),
            named(self.last),
        )
    }
}

/// The drafts asked for here, by the key of their turn. A turn runs in the process that took its request, and the key
/// never leaves the server, so no other request can start a draft.
static DRAFTS: LazyLock<Mutex<HashMap<Uuid, (Draft, Instant)>>> = LazyLock::new(Mutex::default);

fn drafts() -> MutexGuard<'static, HashMap<Uuid, (Draft, Instant)>> {
    DRAFTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `None` for a turn that "Plan my week" did not start.
pub async fn draft_of(turn_id: Uuid) -> laravel::Result<Option<Draft>> {
    let key: Option<Uuid> = AiTurn::query()
        .filter(AiTurn::id.eq(turn_id))
        .value(AiTurn::idempotency_key)
        .await?;

    Ok(key.and_then(|key| drafts().get(&key).map(|(draft, _)| *draft)))
}

/// Starts the agent turn "Plan my week" for the days left of that week. Fails as POST /agent/turns does.
pub async fn draft_week(user: &User, week_start: Date) -> laravel::Result<Sent> {
    let refused = |message: &str| {
        let mut errors = InvalidInput::new();
        errors.add("weekStart", message);
        laravel::Error::from(errors)
    };

    if !planner::in_calendar(week_start) {
        return Err(refused(OUTSIDE_CALENDAR));
    }
    let week = Week::containing(week_start)?;
    let last = week.end()?;
    let today = planner::local_now(user).date();
    if last < today {
        return Err(refused("That week is over."));
    }
    let draft = Draft {
        first: week.start.max(today),
        last,
    };

    let key = uuid7();
    {
        let mut drafts = drafts();
        drafts.retain(|_, (_, asked)| asked.elapsed() < DRAFT_KEPT);
        // Before the turn exists: its runner may ask at once.
        drafts.insert(key, (draft, Instant::now()));
    }

    let input = NewTurn {
        key,
        chat_id: None,
        message: MESSAGE.to_owned(),
        model: None,
    };
    let sent = agent::send(user, &input).await;
    if sent.is_err() {
        drafts().remove(&key);
    }

    sent
}

/// Replaces the open suggestions with those that are free, in the future and the person's to place, and answers the
/// model with the refused ones and why. The calls of one turn add up, so a refused block can be sent again alone.
pub async fn suggest_times(user: &User, turn_id: Uuid, proposed: Vec<ProposedTime>) -> laravel::Result<Value> {
    let Some(draft) = draft_of(turn_id).await? else {
        return Err(refuse(
            "Times are suggested only after the person presses Plan my week.",
        ));
    };

    db::transaction(async |_| {
        lock(user).await?;
        Suggestion::query()
            .filter(Suggestion::user_id.eq(user.id) & Suggestion::turn_id.ne(turn_id))
            .filter(Suggestion::state.eq(SuggestionState::Open))
            .delete()
            .await?;
        let mut kept = Suggestion::query()
            .filter(Suggestion::user_id.eq(user.id) & Suggestion::turn_id.eq(turn_id))
            .filter(Suggestion::state.eq(SuggestionState::Open))
            .get()
            .await?;
        let calendar = Calendar::load(user, draft.first, draft.last).await?;
        let mut refused = Vec::new();

        for proposal in &proposed {
            match checked(user, draft, &calendar, &kept, proposal).await {
                Ok(block) => {
                    let suggestion = create!(Suggestion {
                        user: user,
                        turn_id,
                        task_id: block.task_id,
                        title: block.title,
                        due_on: block.due_on,
                        start_minute: block.start_minute,
                        duration_minutes: block.duration_minutes,
                        tag: block.tag,
                        why: block.why,
                    })
                    .await?;
                    kept.push(suggestion);
                }
                Err(error) if error.status() == StatusCode::UNPROCESSABLE_ENTITY => {
                    refused.push(json!({ "block": proposal, "reason": error.to_string() }));
                }
                Err(error) => return Err(error),
            }
        }

        Ok(json!({
            "suggested": kept.len(),
            "refused": refused,
            "result": "The person sees the suggestions and decides. None is on the calendar yet.",
        }))
    })
    .await
}

struct Block {
    task_id: Option<Uuid>,
    title: String,
    due_on: Date,
    start_minute: i16,
    duration_minutes: i16,
    tag: Option<Tag>,
    why: String,
}

/// The proposal as it would be stored, or a 422 with what the model is told.
async fn checked(
    user: &User,
    draft: Draft,
    calendar: &Calendar,
    kept: &[Suggestion],
    proposal: &ProposedTime,
) -> laravel::Result<Block> {
    let due_on = day(&proposal.date)?;
    let start_minute = minute_of_day(&proposal.start)?;
    if due_on < draft.first || due_on > draft.last {
        return Err(refuse("That day is not one of the days being planned."));
    }
    let duration_minutes = i16::try_from(proposal.minutes)
        .ok()
        .filter(|minutes| (5..=1440).contains(minutes))
        .ok_or_else(|| refuse("A block lasts 5 to 1440 minutes."))?;
    if start_minute > 1435 || start_minute + duration_minutes > 1440 {
        return Err(refuse("A block starts by 23:55 and ends by midnight."));
    }
    let why = text(&proposal.why, 120).ok_or_else(|| refuse("Say why in 1 to 120 characters."))?;

    let (task_id, title, tag) = match proposal.task_id.as_deref().filter(|id| !id.is_empty()) {
        Some(id) => {
            let task = match id.parse::<Uuid>() {
                Ok(id) => placeable(user, id).await?,
                Err(_) => None,
            };
            let task = task.ok_or_else(|| refuse("There is no unfinished task without a time with that id."))?;
            if kept.iter().any(|other| other.task_id == Some(task.id)) {
                return Err(refuse("That task already has a time in this draft."));
            }

            (Some(task.id), task.title, task.tag)
        }
        None => {
            let title = text(proposal.title.as_deref().unwrap_or_default(), 200)
                .ok_or_else(|| refuse("A new block needs a title of 1 to 200 characters."))?;

            (None, title, proposal.tag)
        }
    };

    calendar.free(user, due_on, start_minute, duration_minutes)?;
    if kept
        .iter()
        .any(|other| overlap(due_on, start_minute, duration_minutes, other))
    {
        return Err(refuse("That overlaps another suggestion."));
    }

    Ok(Block {
        task_id,
        title,
        due_on,
        start_minute,
        duration_minutes,
        tag,
        why,
    })
}

/// Trimmed, without the NUL PostgreSQL cannot store; `None` when nothing or too much is left.
fn text(value: &str, max: usize) -> Option<String> {
    let value = value.replace('\0', "");
    let value = value.trim();

    (1..=max).contains(&value.chars().count()).then(|| value.to_owned())
}

fn overlap(day: Date, start: i16, minutes: i16, other: &Suggestion) -> bool {
    other.due_on == day && start < other.start_minute + other.duration_minutes && other.start_minute < start + minutes
}

/// The person's own unfinished task that has no time yet (BR-MEM-17).
async fn placeable(user: &User, id: Uuid) -> laravel::Result<Option<Task>> {
    Task::query()
        .filter(Task::user_id.eq(user.id) & Task::id.eq(id) & Task::deleted_at.is_null())
        .filter(Task::status.eq(TaskStatus::Todo) & Task::start_minute.is_null())
        .first()
        .await
}

/// What already has a time on some days, read once to check many blocks.
struct Calendar {
    tasks: Vec<Task>,
    events: Vec<Event>,
}

impl Calendar {
    async fn load(user: &User, first: Date, last: Date) -> laravel::Result<Self> {
        let zone = planner::zone(user);
        let starts = first.to_zoned_datetime(zone.clone())?.timestamp();
        let ends = last.checked_add(1.days())?.to_zoned_datetime(zone)?.timestamp();

        Ok(Self {
            tasks: Task::query()
                .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null())
                .filter(Task::due_on.between(first, last) & Task::start_minute.is_not_null())
                .get()
                .await?,
            events: Event::query()
                .filter(Event::user_id.eq(user.id) & Event::deleted_at.is_null())
                .filter(Event::starts_at.lt(ends) & Event::ends_at.gt(starts))
                .get()
                .await?,
        })
    }

    /// Whether a block can go there: still to come, on the person's clock, and over nothing (BR-MEM-18).
    fn free(&self, user: &User, day: Date, start: i16, minutes: i16) -> laravel::Result<()> {
        let (starts, ends) = instants(user, day, start, minutes)?;

        if starts <= laravel::now().timestamp() {
            return Err(refuse("That time is in the past."));
        }
        if self
            .events
            .iter()
            .any(|event| starts < event.ends_at && event.starts_at < ends)
        {
            return Err(refuse("That overlaps an event."));
        }
        if self.tasks.iter().any(|task| {
            let (Some(from), Some(to)) = (task.start_minute, task.end_minute()) else {
                return false;
            };
            task.due_on == Some(day) && start < to && from < start + minutes
        }) {
            return Err(refuse("That overlaps a task that has a time."));
        }

        Ok(())
    }
}

/// When the block begins and ends. A time the clock skips is refused. A block that ends in the hour the clock repeats
/// ends at the later one, so nothing in either is covered.
fn instants(user: &User, day: Date, start: i16, minutes: i16) -> laravel::Result<(Timestamp, Timestamp)> {
    let zone = planner::zone(user);
    let at =
        |minute: i16| -> laravel::Result<DateTime> { Ok(day.at(0, 0, 0, 0).checked_add(i64::from(minute).minutes())?) };

    let asked = at(start)?;
    let begins = asked.to_zoned_datetime(zone.clone())?;
    if begins.datetime() != asked {
        return Err(refuse("That time does not exist on that day."));
    }
    let ends = zone.to_ambiguous_timestamp(at(start + minutes)?).later()?;

    Ok((begins.timestamp(), ends))
}

/// The open ones that could still be accepted. A blocker that goes away brings its suggestion back.
async fn still_fitting(user: &User, open: Vec<Suggestion>) -> laravel::Result<Vec<Suggestion>> {
    let (Some(first), Some(last)) = (
        open.iter().map(|suggestion| suggestion.due_on).min(),
        open.iter().map(|suggestion| suggestion.due_on).max(),
    ) else {
        return Ok(open);
    };
    let calendar = Calendar::load(user, first, last).await?;

    let mut fitting = Vec::new();
    for suggestion in open {
        if fits(user, &calendar, &suggestion).await? {
            fitting.push(suggestion);
        }
    }

    Ok(fitting)
}

async fn fits(user: &User, calendar: &Calendar, suggestion: &Suggestion) -> laravel::Result<bool> {
    if let Some(id) = suggestion.task_id
        && placeable(user, id).await?.is_none()
    {
        return Ok(false);
    }

    match calendar.free(
        user,
        suggestion.due_on,
        suggestion.start_minute,
        suggestion.duration_minutes,
    ) {
        Err(error) if error.status() == StatusCode::UNPROCESSABLE_ENTITY => Ok(false),
        other => other.map(|()| true),
    }
}

pub async fn open_between(user: &User, from: Date, to: Date) -> laravel::Result<Vec<Suggestion>> {
    let from = from.max(planner::local_now(user).date());
    if to < from || !planner::in_calendar(from) || !planner::in_calendar(to) {
        return Ok(Vec::new());
    }

    let open = Suggestion::query()
        .filter(Suggestion::user_id.eq(user.id) & Suggestion::state.eq(SuggestionState::Open))
        .filter(Suggestion::due_on.between(from, to))
        .order_by(Suggestion::due_on.asc())
        .order_by(Suggestion::start_minute.asc())
        .get()
        .await?;

    still_fitting(user, open).await
}

/// Puts them on the calendar through the planner and records each as a change that can be undone.
pub async fn accept(user: &User, ids: &[Uuid]) -> laravel::Result<UndoAllPayload> {
    db::transaction(async |_| {
        // First, so that a second press waits here and then finds nothing open.
        lock(user).await?;
        let open = Suggestion::query()
            .filter(Suggestion::user_id.eq(user.id) & Suggestion::id.is_in(ids.to_vec()))
            .filter(Suggestion::state.eq(SuggestionState::Open))
            .order_by(Suggestion::due_on.asc())
            .order_by(Suggestion::start_minute.asc())
            .lock_for_update()
            .get()
            .await?;

        let (mut made, mut left) = (Vec::new(), 0);
        for mut suggestion in open {
            let Some((change, item)) = place(user, &suggestion).await? else {
                left += 1;
                continue;
            };
            update!(suggestion {
                state: SuggestionState::Accepted,
                change_id: Some(change.id),
            })
            .await?;
            made.push(ChangePayload::new(&change, Some(item.payload())));
        }

        Ok(UndoAllPayload { changes: made, left })
    })
    .await
}

/// `None` when it no longer fits. A task it places is held from the check to the write, so it cannot be finished or
/// given a time in between.
async fn place(user: &User, suggestion: &Suggestion) -> laravel::Result<Option<(AiChange, Item)>> {
    let held = match suggestion.task_id {
        Some(id) => match Task::lock_live(user, &id.to_string()).await {
            Err(error) if error.status() == StatusCode::NOT_FOUND => return Ok(None),
            task => Some(task?),
        },
        None => None,
    };
    let calendar = Calendar::load(user, suggestion.due_on, suggestion.due_on).await?;
    if !fits(user, &calendar, suggestion).await? {
        return Ok(None);
    }

    let (day, start, minutes) = (suggestion.due_on, suggestion.start_minute, suggestion.duration_minutes);
    let (change, task) = match held {
        Some(before) => {
            let input = EditTask {
                title: Sometimes::Missing,
                status: Sometimes::Missing,
                due_on: Sometimes::Present(Some(day)),
                start_minute: Sometimes::Present(Some(start)),
                duration_minutes: Sometimes::Present(Some(minutes)),
                tag: Sometimes::Missing,
            };
            let after = tasks::edit(user, &before.id.to_string(), &input).await?.after;
            let change = changes::record_edit(
                user,
                Source::Turn(suggestion.turn_id),
                &Item::Task(before),
                &Item::Task(after.clone()),
            )
            .await?
            // A task without a time that gets one has changed.
            .or_abort(500)?;

            (change, after)
        }
        None => {
            let input = NewTask {
                key: uuid7(),
                title: suggestion.title.clone(),
                due_on: Some(day),
                start_minute: Some(start),
                duration_minutes: Some(minutes),
                tag: suggestion.tag,
            };
            let task = match tasks::create(user, &input).await? {
                Creation::Created(task) | Creation::Repeated(task) => task,
                Creation::AtLimit => return Ok(None),
            };
            let change = changes::record_add(user, Source::Turn(suggestion.turn_id), &Item::Task(task.clone())).await?;

            (change, task)
        }
    };

    Ok(Some((change, Item::Task(task))))
}

pub async fn dismiss(user: &User, ids: &[Uuid]) -> laravel::Result<()> {
    update!(Suggestion::query()
        .filter(Suggestion::user_id.eq(user.id) & Suggestion::id.is_in(ids.to_vec()))
        .filter(Suggestion::state.eq(SuggestionState::Open))
    {
        state: SuggestionState::Dismissed,
    })
    .await?;

    Ok(())
}

/// The person's row, so that drafting and accepting take their turns.
async fn lock(user: &User) -> laravel::Result<()> {
    User::query()
        .filter(User::id.eq(user.id))
        .lock_for_update()
        .value(User::id)
        .await?;

    Ok(())
}
