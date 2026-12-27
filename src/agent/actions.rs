//! What the chat agent's tools and the connector's tools share: reading arguments, dates, doing the change through the
//! planner and recording it for its `Source`. A refusal comes back as the sentence the person would have read
//! (BR-AGT-06), so either caller can hand it to a model as it is.
//!
//! Dates are `YYYY-MM-DD` and times `HH:MM` on the person's clock. Every function takes the person from its caller,
//! never from an argument (BR-AGT-05, BR-CON-10).

use laravel::ai::Schema;
use laravel::db;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{InvalidInput, Sometimes};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::changes;
use crate::agent::item::{self, Item};
use crate::models::{Event, EventSource, ItemKind, Tag, Task, TaskStatus, User};
use crate::planner::events::{self, EditEvent, NewEvent};
use crate::planner::tasks::{self, Creation, EditTask, NewTask};
use crate::planner::{self, parse_id};

/// A longer answer says that it was cut instead of flooding the chat.
const MAX_SCHEDULE_ROWS: usize = 100;
const MAX_FOUND_TASKS: usize = 50;
const MAX_ASKED_ITEMS: usize = 50;
const MAX_DAYS: i32 = 31;
const GOOGLE: &str = "This event comes from Google Calendar, so it can't be changed here.";

/// Who made a change: a chat turn of the agent or a connected app. Its changes are recorded under it, and the person
/// undoes them from the chat or from Settings > Connected apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Turn(Uuid),
    Connection(Uuid),
}

impl Source {
    pub fn turn_id(self) -> Option<Uuid> {
        match self {
            Source::Turn(id) => Some(id),
            Source::Connection(_) => None,
        }
    }

    pub fn connection_id(self) -> Option<Uuid> {
        match self {
            Source::Turn(_) => None,
            Source::Connection(id) => Some(id),
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Schema)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Open,
    Done,
    Overdue,
    NoDate,
}

/// A field of a task that an edit can empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Schema)]
#[serde(rename_all = "snake_case")]
pub enum Clearable {
    Date,
    Start,
    Tag,
}

#[derive(Debug, Clone, Serialize, Deserialize, Schema)]
pub struct ItemRef {
    pub kind: ItemKind,
    /// The id from get_schedule or find_tasks.
    pub id: String,
}

/// The arguments of `add_task`, as a model or an app sends them.
#[derive(Debug, Clone, Deserialize)]
pub struct AddTask {
    pub title: String,
    pub date: Option<String>,
    pub start: Option<String>,
    pub minutes: Option<i16>,
    pub tag: Option<Tag>,
}

/// The arguments of `edit_task`: only the fields given are changed.
#[derive(Debug, Clone, Deserialize)]
pub struct ChangeTask {
    pub id: String,
    pub title: Option<String>,
    pub date: Option<String>,
    pub start: Option<String>,
    pub minutes: Option<i16>,
    pub tag: Option<Tag>,
    pub done: Option<bool>,
    pub clear: Option<Vec<Clearable>>,
}

/// The arguments of `add_event`.
#[derive(Debug, Clone, Deserialize)]
pub struct AddEvent {
    pub title: String,
    pub date: String,
    pub start: String,
    pub end_date: Option<String>,
    pub end: String,
}

/// The arguments of `edit_event`: only the fields given are changed.
#[derive(Debug, Clone, Deserialize)]
pub struct ChangeEvent {
    pub id: String,
    pub title: Option<String>,
    pub date: Option<String>,
    pub start: Option<String>,
    pub end_date: Option<String>,
    pub end: Option<String>,
}

/// An item that was just added: the item itself, for a caller that records more about it, and the answer for the model.
#[derive(Debug, Clone)]
pub struct Added {
    pub item: Item,
    pub reply: Value,
}

/// A refusal the model reads as a sentence.
pub fn refuse(message: impl Into<String>) -> laravel::Error {
    laravel::abort_with(422, message)
}

/// Turns what the planner refused with into the sentence a person would have read (BR-AGT-06).
fn explain_refusal(error: laravel::Error, what: &str, id: &str) -> laravel::Error {
    if let Some(invalid) = error.downcast_ref::<InvalidInput>() {
        let sentences: Vec<&str> = invalid.errors().values().flatten().map(String::as_str).collect();

        return refuse(sentences.join(" "));
    }

    match error.status() {
        StatusCode::NOT_FOUND => laravel::abort_with(
            404,
            format!(
                "There is no {what} with the id {id} in this calendar. Look the id up with get_schedule or find_tasks."
            ),
        ),
        StatusCode::FORBIDDEN => laravel::abort_with(403, GOOGLE),
        _ => error,
    }
}

fn day(text: &str) -> laravel::Result<Date> {
    text.trim().parse().map_err(|_| {
        refuse(format!(
            "\"{text}\" is not a date: write it as YYYY-MM-DD, like 2026-12-29."
        ))
    })
}

fn minute_of_day(text: &str) -> laravel::Result<i16> {
    let not_a_time = || refuse(format!("\"{text}\" is not a time: write it as HH:MM, like 09:30."));
    let (hours, minutes) = text.trim().split_once(':').ok_or_else(not_a_time)?;
    let (hours, minutes): (i16, i16) = (
        hours.parse().map_err(|_| not_a_time())?,
        minutes.parse().map_err(|_| not_a_time())?,
    );

    if !(0..24).contains(&hours) || !(0..60).contains(&minutes) {
        return Err(not_a_time());
    }

    Ok(hours * 60 + minutes)
}

/// A field that was given, emptied, or left alone.
fn given_or_cleared<T>(given: Option<Option<T>>, cleared: bool) -> Sometimes<Option<T>> {
    match (given, cleared) {
        (Some(value), _) => Sometimes::Present(value),
        (None, true) => Sometimes::Present(None),
        (None, false) => Sometimes::Missing,
    }
}

fn instant(user: &User, day: Date, minute: i16) -> laravel::Result<Timestamp> {
    let asked = day.at((minute / 60) as i8, (minute % 60) as i8, 0, 0);
    let zoned = asked
        .to_zoned_datetime(planner::zone(user))
        .map_err(|_| refuse(planner::OUTSIDE_CALENDAR))?;

    // A time that the clock skips when it goes forward comes back as a later one.
    if zoned.datetime() != asked {
        return Err(refuse("That time does not exist on that day."));
    }

    Ok(zoned.timestamp())
}

fn local(user: &User, moment: Timestamp) -> (Date, i16) {
    let zoned = moment.to_zoned_datetime(planner::zone(user));

    (zoned.date(), i16::from(zoned.hour()) * 60 + i16::from(zoned.minute()))
}

/// As the middleware does with what a person types.
fn trimmed(title: &str) -> String {
    title.trim().to_owned()
}

/// Only the times that were asked for. A new day or start alone takes the end along, so the event keeps its length.
fn new_times(
    user: &User,
    current: &Event,
    (date, start): (Option<&str>, Option<&str>),
    (end_date, end): (Option<&str>, Option<&str>),
) -> laravel::Result<(Sometimes<Timestamp>, Sometimes<Timestamp>)> {
    let (start_day, start_minute) = local(user, current.starts_at);
    let new_start_day = date.map(day).transpose()?.unwrap_or(start_day);

    let new_start = if date.is_some() || start.is_some() {
        let start_time = start.map(minute_of_day).transpose()?.unwrap_or(start_minute);
        Some(instant(user, new_start_day, start_time)?)
    } else {
        None
    };
    let new_end = if end_date.is_some() || end.is_some() {
        let last_day = end_date.map(day).transpose()?.unwrap_or(new_start_day);
        let (_, end_minute) = local(user, current.ends_at);
        let end_time = end.map(minute_of_day).transpose()?.unwrap_or(end_minute);
        Some(instant(user, last_day, end_time)?)
    } else {
        let length = current.ends_at.duration_since(current.starts_at);
        new_start.map(|start| start.checked_add(length)).transpose()?
    };

    Ok((given(new_start), given(new_end)))
}

fn given<T>(value: Option<T>) -> Sometimes<T> {
    value.map_or(Sometimes::Missing, Sometimes::Present)
}

/// The person's tasks and events from one day to another, with ids and whether each task is done. Tasks without a
/// date are not listed here: use `find_tasks` for them.
pub async fn get_schedule(user: &User, from: &str, to: &str) -> laravel::Result<Value> {
    let (first, last) = (day(from)?, day(to)?);

    if last < first {
        return Err(refuse("The last day must not be before the first day."));
    }
    if !planner::in_calendar(first) || !planner::in_calendar(last) {
        return Err(refuse(planner::OUTSIDE_CALENDAR));
    }
    if first.until(last)?.get_days() + 1 > MAX_DAYS {
        return Err(refuse(format!("Ask for at most {MAX_DAYS} days at a time.")));
    }

    let zone = planner::zone(user);
    let starts = first.to_zoned_datetime(zone.clone())?.timestamp();
    let ends = last.checked_add(1.days())?.to_zoned_datetime(zone)?.timestamp();

    let mut tasks = Task::query()
        .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null() & Task::due_on.between(first, last))
        .order_by(Task::due_on.asc())
        .order_by(Task::start_minute.asc())
        .limit(MAX_SCHEDULE_ROWS as u64 + 1)
        .get()
        .await?;
    let mut events = Event::query()
        .filter(
            Event::user_id.eq(user.id)
                & Event::deleted_at.is_null()
                & Event::starts_at.lt(ends)
                & Event::ends_at.gt(starts),
        )
        .order_by(Event::starts_at.asc())
        .limit(MAX_SCHEDULE_ROWS as u64 + 1)
        .get()
        .await?;

    let cut = tasks.len() > MAX_SCHEDULE_ROWS || events.len() > MAX_SCHEDULE_ROWS;
    tasks.truncate(MAX_SCHEDULE_ROWS);
    events.truncate(MAX_SCHEDULE_ROWS);

    let mut schedule = json!({
        "from": first.to_string(),
        "to": last.to_string(),
        "tasks": tasks.iter().map(item::task_line).collect::<Vec<_>>(),
        "events": events.iter().map(|event| item::event_line(user, event)).collect::<Vec<_>>(),
    });
    if cut {
        schedule["note"] = json!(format!(
            "Only the first {MAX_SCHEDULE_ROWS} of each are listed. Ask for fewer days to see the rest."
        ));
    }

    Ok(schedule)
}

/// The person's tasks that match, at most 50.
pub async fn find_tasks(user: &User, words: Option<&str>, state: TaskState) -> laravel::Result<Value> {
    let mut query = Task::query().filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null());

    if let Some(words) = words.map(str::trim).filter(|words| !words.is_empty()) {
        query = query.filter(Task::title.contains(words));
    }
    query = match state {
        TaskState::Open => query.filter(Task::status.eq(TaskStatus::Todo)),
        TaskState::Done => query.filter(Task::status.eq(TaskStatus::Done)),
        TaskState::Overdue => {
            let today = planner::local_now(user).date();

            query.filter(Task::status.eq(TaskStatus::Todo) & Task::due_on.lt(today))
        }
        TaskState::NoDate => query.filter(Task::status.eq(TaskStatus::Todo) & Task::due_on.is_null()),
    };
    query = match state {
        TaskState::Done => query.order_by(Task::done_at.desc()),
        _ => query.order_by(Task::due_on.asc()).order_by(Task::created_at.asc()),
    };

    let mut tasks = query.limit(MAX_FOUND_TASKS as u64 + 1).get().await?;
    let more = tasks.len() > MAX_FOUND_TASKS;
    tasks.truncate(MAX_FOUND_TASKS);

    let mut found = json!({ "tasks": tasks.iter().map(item::task_line).collect::<Vec<_>>() });
    if more {
        found["note"] = json!(format!(
            "Only the first {MAX_FOUND_TASKS} are listed. Add words to narrow the search."
        ));
    }

    Ok(found)
}

/// Adds a task and records it under `source`. 409 at the monthly limit (BR-CON-14).
pub async fn add_task(user: &User, source: Source, input: AddTask) -> laravel::Result<Added> {
    let new = NewTask {
        key: uuid7(),
        title: trimmed(&input.title),
        due_on: input.date.as_deref().map(day).transpose()?,
        start_minute: input.start.as_deref().map(minute_of_day).transpose()?,
        duration_minutes: input.minutes,
        tag: input.tag,
    };

    db::transaction(async |_| {
        let task = match tasks::create(user, &new)
            .await
            .map_err(|error| explain_refusal(error, "task", ""))?
        {
            Creation::Created(task) | Creation::Repeated(task) => task,
            Creation::AtLimit => return Err(laravel::abort_with(409, tasks::limit_message())),
        };
        let item = Item::Task(task);
        changes::record_add(user, source, &item).await?;

        Ok(Added {
            reply: item::added(user, &item),
            item,
        })
    })
    .await
}

/// Changes a task, only the fields given, and records it under `source`.
pub async fn edit_task(user: &User, source: Source, input: ChangeTask) -> laravel::Result<Value> {
    let ChangeTask {
        id,
        title,
        date,
        start,
        minutes,
        tag,
        done,
        clear,
    } = input;
    let clear = clear.unwrap_or_default();

    for (given, field, name) in [
        (date.is_some(), Clearable::Date, "date"),
        (start.is_some(), Clearable::Start, "start"),
        (tag.is_some(), Clearable::Tag, "tag"),
    ] {
        if given && clear.contains(&field) {
            return Err(refuse(format!("Give the {name} or clear it, not both.")));
        }
    }

    let edit = EditTask {
        title: given(title.as_deref().map(trimmed)),
        status: given(done.map(|done| if done { TaskStatus::Done } else { TaskStatus::Todo })),
        due_on: given_or_cleared(
            date.as_deref().map(day).transpose()?.map(Some),
            clear.contains(&Clearable::Date),
        ),
        start_minute: given_or_cleared(
            start.as_deref().map(minute_of_day).transpose()?.map(Some),
            clear.contains(&Clearable::Start),
        ),
        duration_minutes: given(minutes.map(Some)),
        tag: given_or_cleared(tag.map(Some), clear.contains(&Clearable::Tag)),
    };

    db::transaction(async |_| {
        let edited = tasks::edit(user, &id, &edit)
            .await
            .map_err(|error| explain_refusal(error, "task", &id))?;
        let (before, after) = (Item::Task(edited.before), Item::Task(edited.after));
        let change = changes::record_edit(user, source, &before, &after).await?;

        Ok(item::edited(user, &after, change.as_ref()))
    })
    .await
}

/// Adds an event and records it under `source`.
pub async fn add_event(user: &User, source: Source, input: AddEvent) -> laravel::Result<Added> {
    let first_day = day(&input.date)?;
    let last_day = input.end_date.as_deref().map(day).transpose()?.unwrap_or(first_day);
    let new = NewEvent {
        key: uuid7(),
        title: trimmed(&input.title),
        starts_at: instant(user, first_day, minute_of_day(&input.start)?)?,
        ends_at: instant(user, last_day, minute_of_day(&input.end)?)?,
    };

    db::transaction(async |_| {
        let event = match events::create(user, &new)
            .await
            .map_err(|error| explain_refusal(error, "event", ""))?
        {
            events::Creation::Created(event) | events::Creation::Repeated(event) => event,
        };
        let item = Item::Event(event);
        changes::record_add(user, source, &item).await?;

        Ok(Added {
            reply: item::added(user, &item),
            item,
        })
    })
    .await
}

/// Changes an event, only the fields given, and records it under `source`. Giving only a day or a start time moves the
/// whole event and keeps its length. Events that came from Google Calendar cannot be changed.
pub async fn edit_event(user: &User, source: Source, input: ChangeEvent) -> laravel::Result<Value> {
    let ChangeEvent {
        id,
        title,
        date,
        start,
        end_date,
        end,
    } = input;

    db::transaction(async |_| {
        let current = Event::lock_live(user, &id)
            .await
            .map_err(|error| explain_refusal(error, "event", &id))?;
        let (starts_at, ends_at) = new_times(
            user,
            &current,
            (date.as_deref(), start.as_deref()),
            (end_date.as_deref(), end.as_deref()),
        )?;
        let edit = EditEvent {
            title: given(title.as_deref().map(trimmed)),
            starts_at,
            ends_at,
        };
        let edited = events::edit(user, &id, &edit)
            .await
            .map_err(|error| explain_refusal(error, "event", &id))?;
        let (before, after) = (Item::Event(edited.before), Item::Event(edited.after));
        let change = changes::record_edit(user, source, &before, &after).await?;

        Ok(item::edited(user, &after, change.as_ref()))
    })
    .await
}

/// Asks the person whether to delete these items. Nothing is deleted by this call: the person decides inside Facedive,
/// whoever asks (BR-AGT-02, BR-CON-13).
pub async fn ask_to_delete(user: &User, source: Source, items: &[ItemRef]) -> laravel::Result<Value> {
    if items.len() > MAX_ASKED_ITEMS {
        return Err(refuse(format!("Ask about at most {MAX_ASKED_ITEMS} items at a time.")));
    }

    db::transaction(async |_| {
        let mut asked = Vec::new();

        for ItemRef { kind, id } in items {
            let uuid = parse_id(id).map_err(|error| explain_refusal(error, "item", id))?;
            if asked.iter().any(|(seen, _): &(Uuid, String)| *seen == uuid) {
                continue;
            }

            let item = match kind {
                ItemKind::Task => Item::Task(
                    Task::find_live(user, id)
                        .await
                        .map_err(|error| explain_refusal(error, "task", id))?,
                ),
                ItemKind::Event => {
                    let event = Event::find_live(user, id)
                        .await
                        .map_err(|error| explain_refusal(error, "event", id))?;
                    if event.source == EventSource::Google {
                        return Err(laravel::abort_with(403, GOOGLE));
                    }
                    Item::Event(event)
                }
            };

            changes::record_ask(user, source, &item).await?;
            asked.push((item.id(), item.title().to_owned()));
        }

        Ok(json!({
            "asked": asked.iter().map(|(id, title)| json!({ "id": id, "title": title })).collect::<Vec<_>>(),
            "result": "The person has been asked. Nothing is deleted until they press Delete; do not call this again for the same items.",
        }))
    })
    .await
}
