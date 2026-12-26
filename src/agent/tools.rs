//! The tools the model sees. The person comes from the running agent, never from an argument (BR-AGT-05).
//! Dates are `YYYY-MM-DD` and times `HH:MM` on the person's clock; an invalid value comes back to the model as a
//! refused call with the reason the person would have read.

use laravel::ai::{self, Agent, Schema, Tools};
use laravel::db;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{InvalidInput, Sometimes};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::changes::{self, Item};
use crate::models::{Event, EventSource, ItemKind, Tag, Task, TaskStatus, User};
use crate::planner::events::{self, EditEvent, NewEvent};
use crate::planner::tasks::{self, Creation, EditTask, NewTask};
use crate::planner::{self, parse_id};

/// The most items one call lists; a longer answer says so instead of flooding the chat.
const LISTED: usize = 100;
const MAX_LISTED: u64 = 101;
const MAX_DAYS: i32 = 31;
const GOOGLE: &str = "This event comes from Google Calendar, so it can't be changed here.";

/// The running agent: whose tasks and events it may touch, and the turn its changes belong to.
pub struct PlannerAgent {
    pub user_id: Uuid,
    pub turn_id: Uuid,
}

#[ai::agent(max_steps = 25)]
impl Agent for PlannerAgent {
    fn instructions(&self) -> String {
        super::prompt::instructions()
    }

    fn tools(&self) -> Tools<Self> {
        ai::tools![
            get_schedule,
            find_tasks,
            add_task,
            edit_task,
            add_event,
            edit_event,
            ask_to_delete
        ]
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

/// A field of a task that `edit_task` can empty.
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

impl PlannerAgent {
    /// The person this agent works for; never an argument of a tool (BR-AGT-05).
    async fn person(&self) -> laravel::Result<User> {
        User::query()
            .filter(User::id.eq(self.user_id))
            .first()
            .await?
            .or_abort(404)
    }
}

fn refuse(message: impl Into<String>) -> laravel::Error {
    laravel::abort_with(422, message)
}

/// Turns what the planner refused with into the sentence a person would have read (BR-AGT-06).
fn refused(error: laravel::Error, what: &str, id: &str) -> laravel::Error {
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

/// The instant of a day and a minute on the person's own clock.
fn instant(user: &User, day: Date, minute: i16) -> laravel::Result<Timestamp> {
    day.at((minute / 60) as i8, (minute % 60) as i8, 0, 0)
        .to_zoned_datetime(planner::zone(user))
        .map(|zoned| zoned.timestamp())
        .map_err(|_| refuse("That time does not exist on that day."))
}

/// The day and minute of an instant on the person's own clock.
fn local(user: &User, moment: Timestamp) -> (Date, i16) {
    let zoned = moment.to_zoned_datetime(planner::zone(user));

    (zoned.date(), i16::from(zoned.hour()) * 60 + i16::from(zoned.minute()))
}

fn task_line(task: &Task) -> String {
    let slot = match (task.due_on, task.start_minute) {
        (Some(day), Some(start)) => format!(
            "{day} {}-{}",
            changes::clock(start),
            changes::clock(start + task.duration_minutes.unwrap_or(60))
        ),
        (Some(day), None) => day.to_string(),
        _ => "no date".to_owned(),
    };
    let state = if task.status == TaskStatus::Done {
        "done"
    } else {
        "open"
    };
    let tag = task
        .tag
        .map(|tag| format!(" | {}", changes::tag_name(tag)))
        .unwrap_or_default();

    format!("{} | {slot} | {state}{tag} | {}", task.id, task.title)
}

fn event_line(user: &User, event: &Event) -> String {
    let zone = planner::zone(user);
    let (start, end) = (
        event.starts_at.to_zoned_datetime(zone.clone()),
        event.ends_at.to_zoned_datetime(zone),
    );
    let slot = if start.date() == end.date() {
        format!("{}-{}", start.format("%Y-%m-%d %H:%M"), end.format("%H:%M"))
    } else {
        format!("{} to {}", start.format("%Y-%m-%d %H:%M"), end.format("%Y-%m-%d %H:%M"))
    };
    let read_only = if event.source == EventSource::Google {
        " | from Google Calendar, cannot be changed"
    } else {
        ""
    };

    format!("{} | {slot}{read_only} | {}", event.id, event.title)
}

/// The person's tasks and events from one day to another, with ids and whether each task is done. Tasks without a
/// date are not listed here: use find_tasks for them.
#[ai::tool]
pub async fn get_schedule(
    agent: &PlannerAgent,
    /// First day, `YYYY-MM-DD`.
    from: String,
    /// Last day, `YYYY-MM-DD`, at most 31 days after the first.
    to: String,
) -> laravel::Result<Value> {
    let user = agent.person().await?;
    let (first, last) = (day(&from)?, day(&to)?);

    if last < first {
        return Err(refuse("The last day must not be before the first day."));
    }
    if !planner::in_calendar(first) || !planner::in_calendar(last) {
        return Err(refuse(planner::OUTSIDE_CALENDAR));
    }
    if first.until(last)?.get_days() + 1 > MAX_DAYS {
        return Err(refuse("Ask for at most 31 days at a time."));
    }

    let zone = planner::zone(&user);
    let starts = first.to_zoned_datetime(zone.clone())?.timestamp();
    let ends = last.checked_add(1.days())?.to_zoned_datetime(zone)?.timestamp();

    let mut tasks = Task::query()
        .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null() & Task::due_on.between(first, last))
        .order_by(Task::due_on.asc())
        .order_by(Task::start_minute.asc())
        .limit(MAX_LISTED)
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
        .limit(MAX_LISTED)
        .get()
        .await?;

    let cut = tasks.len() > LISTED || events.len() > LISTED;
    tasks.truncate(LISTED);
    events.truncate(LISTED);

    let mut schedule = json!({
        "from": first.to_string(),
        "to": last.to_string(),
        "tasks": tasks.iter().map(task_line).collect::<Vec<_>>(),
        "events": events.iter().map(|event| event_line(&user, event)).collect::<Vec<_>>(),
    });
    if cut {
        schedule["note"] = json!("Only the first 100 of each are listed. Ask for fewer days to see the rest.");
    }

    Ok(schedule)
}

/// Finds the person's tasks, at most 50.
#[ai::tool]
pub async fn find_tasks(
    agent: &PlannerAgent,
    /// Words the title must contain.
    words: Option<String>,
    /// Which tasks to list.
    state: TaskState,
) -> laravel::Result<Value> {
    const LIMIT: usize = 50;

    let user = agent.person().await?;
    let mut query = Task::query().filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null());

    if let Some(words) = words.as_deref().map(str::trim).filter(|words| !words.is_empty()) {
        query = query.filter(Task::title.contains(words));
    }
    query = match state {
        TaskState::Open => query.filter(Task::status.eq(TaskStatus::Todo)),
        TaskState::Done => query.filter(Task::status.eq(TaskStatus::Done)),
        TaskState::Overdue => {
            let today = planner::local_now(&user).date();

            query.filter(Task::status.eq(TaskStatus::Todo) & Task::due_on.lt(today))
        }
        TaskState::NoDate => query.filter(Task::status.eq(TaskStatus::Todo) & Task::due_on.is_null()),
    };
    query = match state {
        TaskState::Done => query.order_by(Task::done_at.desc()),
        _ => query.order_by(Task::due_on.asc()).order_by(Task::created_at.asc()),
    };

    let mut tasks = query.limit(LIMIT as u64 + 1).get().await?;
    let more = tasks.len() > LIMIT;
    tasks.truncate(LIMIT);

    let mut found = json!({ "tasks": tasks.iter().map(task_line).collect::<Vec<_>>() });
    if more {
        found["note"] = json!("Only the first 50 are listed. Add words to narrow the search.");
    }

    Ok(found)
}

/// Adds a task. Every change can be undone by the person.
#[ai::tool]
pub async fn add_task(
    agent: &PlannerAgent,
    /// What to do, at most 200 characters.
    title: String,
    /// Day, `YYYY-MM-DD`.
    date: Option<String>,
    /// Start time, `HH:MM`; needs a date.
    start: Option<String>,
    /// Length in minutes, 5 to 1440; needs a start time. Without it a task with a start time lasts 60 minutes.
    minutes: Option<i16>,
    tag: Option<Tag>,
) -> laravel::Result<Value> {
    let user = agent.person().await?;
    let input = NewTask {
        key: uuid7(),
        title,
        due_on: date.as_deref().map(day).transpose()?,
        start_minute: start.as_deref().map(minute_of_day).transpose()?,
        duration_minutes: minutes,
        tag,
    };

    db::transaction(async |_| {
        let task = match tasks::create(&user, &input)
            .await
            .map_err(|error| refused(error, "task", ""))?
        {
            Creation::Created(task) | Creation::Repeated(task) => task,
            Creation::AtLimit => return Err(laravel::abort_with(409, tasks::limit_message())),
        };
        let item = Item::Task(task);
        changes::record_add(&user, agent.turn_id, &item).await?;

        Ok(json!({
            "id": item.id(),
            "result": format!("Added task \"{}\": {}.", item.title(), changes::when(&user, &item)),
        }))
    })
    .await
}

/// Changes a task: only the fields given are changed.
#[ai::tool]
#[allow(clippy::too_many_arguments)]
pub async fn edit_task(
    agent: &PlannerAgent,
    /// The id from get_schedule or find_tasks.
    id: String,
    title: Option<String>,
    /// Day, `YYYY-MM-DD`.
    date: Option<String>,
    /// Start time, `HH:MM`.
    start: Option<String>,
    /// Length in minutes, 5 to 1440.
    minutes: Option<i16>,
    tag: Option<Tag>,
    /// Mark the task done or open again.
    done: Option<bool>,
    /// Fields to empty.
    clear: Option<Vec<Clearable>>,
) -> laravel::Result<Value> {
    let user = agent.person().await?;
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

    let input = EditTask {
        title: title.map_or(Sometimes::Missing, Sometimes::Present),
        status: done.map_or(Sometimes::Missing, |done| {
            Sometimes::Present(if done { TaskStatus::Done } else { TaskStatus::Todo })
        }),
        due_on: given_or_cleared(
            date.as_deref().map(day).transpose()?.map(Some),
            clear.contains(&Clearable::Date),
        ),
        start_minute: given_or_cleared(
            start.as_deref().map(minute_of_day).transpose()?.map(Some),
            clear.contains(&Clearable::Start),
        ),
        duration_minutes: minutes.map_or(Sometimes::Missing, |minutes| Sometimes::Present(Some(minutes))),
        tag: given_or_cleared(tag.map(Some), clear.contains(&Clearable::Tag)),
    };

    db::transaction(async |_| {
        let edited = tasks::edit(&user, &id, &input)
            .await
            .map_err(|error| refused(error, "task", &id))?;
        let (before, after) = (Item::Task(edited.before), Item::Task(edited.after));

        Ok(match changes::record_edit(&user, agent.turn_id, &before, &after).await? {
            Some(change) => json!({
                "id": after.id(),
                "result": format!("Task \"{}\" is now: {}. {}.", after.title(), changes::when(&user, &after), change.detail),
            }),
            None => json!({
                "id": after.id(),
                "changed": false,
                "result": format!(
                    "Nothing changed: task \"{}\" already was like that ({}).",
                    after.title(),
                    changes::when(&user, &after)
                ),
            }),
        })
    })
    .await
}

/// Adds an event. Every change can be undone by the person.
#[ai::tool]
pub async fn add_event(
    agent: &PlannerAgent,
    /// At most 200 characters.
    title: String,
    /// Day it starts, `YYYY-MM-DD`.
    date: String,
    /// Start time, `HH:MM`.
    start: String,
    /// Day it ends, `YYYY-MM-DD`; the start day when omitted.
    end_date: Option<String>,
    /// End time, `HH:MM`.
    end: String,
) -> laravel::Result<Value> {
    let user = agent.person().await?;
    let first_day = day(&date)?;
    let last_day = end_date.as_deref().map(day).transpose()?.unwrap_or(first_day);
    let input = NewEvent {
        key: uuid7(),
        title,
        starts_at: instant(&user, first_day, minute_of_day(&start)?)?,
        ends_at: instant(&user, last_day, minute_of_day(&end)?)?,
    };

    db::transaction(async |_| {
        let event = match events::create(&user, &input)
            .await
            .map_err(|error| refused(error, "event", ""))?
        {
            events::Creation::Created(event) | events::Creation::Repeated(event) => event,
        };
        let item = Item::Event(event);
        changes::record_add(&user, agent.turn_id, &item).await?;

        Ok(json!({
            "id": item.id(),
            "result": format!("Added event \"{}\": {}.", item.title(), changes::when(&user, &item)),
        }))
    })
    .await
}

/// Changes an event: only the fields given are changed. Giving only a day or a start time moves the whole event and
/// keeps its length. Events that came from Google Calendar cannot be changed.
#[ai::tool]
pub async fn edit_event(
    agent: &PlannerAgent,
    /// The id from get_schedule.
    id: String,
    title: Option<String>,
    /// Day it starts, `YYYY-MM-DD`.
    date: Option<String>,
    /// Start time, `HH:MM`.
    start: Option<String>,
    /// Day it ends, `YYYY-MM-DD`; with an end time and no end day, the day it starts.
    end_date: Option<String>,
    /// End time, `HH:MM`.
    end: Option<String>,
) -> laravel::Result<Value> {
    let user = agent.person().await?;
    let current = Event::find_live(&user, &id)
        .await
        .map_err(|error| refused(error, "event", &id))?;
    if current.source == EventSource::Google {
        return Err(laravel::abort_with(403, GOOGLE));
    }

    let (start_day, start_minute) = local(&user, current.starts_at);
    let (_, end_minute) = local(&user, current.ends_at);
    let moves = date.is_some() || start.is_some();
    let ends = end.is_some() || end_date.is_some();

    let new_start_day = date.as_deref().map(day).transpose()?.unwrap_or(start_day);
    let new_start = match (moves, start.as_deref()) {
        (false, _) => current.starts_at,
        (true, time) => instant(
            &user,
            new_start_day,
            time.map(minute_of_day).transpose()?.unwrap_or(start_minute),
        )?,
    };
    let new_end = if ends {
        let last_day = end_date.as_deref().map(day).transpose()?.unwrap_or(new_start_day);
        let end_time = end.as_deref().map(minute_of_day).transpose()?.unwrap_or(end_minute);

        instant(&user, last_day, end_time)?
    } else {
        new_start.checked_add(current.ends_at.duration_since(current.starts_at))?
    };

    let input = EditEvent {
        title: title.map_or(Sometimes::Missing, Sometimes::Present),
        starts_at: Sometimes::Present(new_start),
        ends_at: Sometimes::Present(new_end),
    };

    db::transaction(async |_| {
        let edited = events::edit(&user, &id, &input)
            .await
            .map_err(|error| refused(error, "event", &id))?;
        let (before, after) = (Item::Event(edited.before), Item::Event(edited.after));

        Ok(match changes::record_edit(&user, agent.turn_id, &before, &after).await? {
            Some(change) => json!({
                "id": after.id(),
                "result": format!("Event \"{}\" is now: {}. {}.", after.title(), changes::when(&user, &after), change.detail),
            }),
            None => json!({
                "id": after.id(),
                "changed": false,
                "result": format!(
                    "Nothing changed: event \"{}\" already was like that ({}).",
                    after.title(),
                    changes::when(&user, &after)
                ),
            }),
        })
    })
    .await
}

/// Asks the person whether to delete these items. Nothing is deleted by this call: the person decides.
#[ai::tool]
pub async fn ask_to_delete(
    agent: &PlannerAgent,
    /// At most 50 items.
    #[validate(max_items = 50)]
    items: Vec<ItemRef>,
) -> laravel::Result<Value> {
    if items.len() > 50 {
        return Err(refuse("Ask about at most 50 items at a time."));
    }
    let user = agent.person().await?;

    db::transaction(async |_| {
        let mut asked = Vec::new();

        for ItemRef { kind, id } in &items {
            let uuid = parse_id(id).map_err(|error| refused(error, "item", id))?;
            if asked.iter().any(|(seen, _): &(Uuid, String)| *seen == uuid) {
                continue;
            }

            let item = match kind {
                ItemKind::Task => Item::Task(Task::find_live(&user, id).await.map_err(|error| refused(error, "task", id))?),
                ItemKind::Event => {
                    let event = Event::find_live(&user, id).await.map_err(|error| refused(error, "event", id))?;
                    if event.source == EventSource::Google {
                        return Err(laravel::abort_with(403, GOOGLE));
                    }
                    Item::Event(event)
                }
            };

            changes::record_ask(&user, agent.turn_id, &item).await?;
            asked.push((item.id(), item.title().to_owned()));
        }

        Ok(json!({
            "asked": asked.iter().map(|(id, title)| json!({ "id": id, "title": title })).collect::<Vec<_>>(),
            "result": "The person has been asked. Nothing is deleted until they press Delete; do not call this again for the same items.",
        }))
    })
    .await
}
