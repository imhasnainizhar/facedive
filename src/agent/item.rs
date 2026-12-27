//! A task or an event as one thing: its fields as a change records them, and the sentences about it.

use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Map, Value, json};

use crate::http::payloads::{ItemPayload, TaskPayload};
use crate::models::{AiChange, Event, EventSource, ItemKind, Tag, Task, TaskFile, TaskStatus, User};
use crate::planner::{self, files};

/// Fields of an item by the model's own names, as `ai_changes` stores them.
pub type Fields = Map<String, Value>;

#[derive(Clone, Debug)]
pub enum Item {
    Task(Task),
    Event(Event),
}

impl Item {
    pub fn kind(&self) -> ItemKind {
        match self {
            Item::Task(_) => ItemKind::Task,
            Item::Event(_) => ItemKind::Event,
        }
    }

    pub fn id(&self) -> Uuid {
        match self {
            Item::Task(task) => task.id,
            Item::Event(event) => event.id,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Item::Task(task) => &task.title,
            Item::Event(event) => &event.title,
        }
    }

    /// The item as it is now, or `None` when it is deleted or not the person's.
    pub async fn live(user: &User, kind: ItemKind, id: Uuid) -> laravel::Result<Option<Item>> {
        let id = id.to_string();

        none_if_missing(match kind {
            ItemKind::Task => Task::find_live(user, &id).await.map(Item::Task),
            ItemKind::Event => Event::find_live(user, &id).await.map(Item::Event),
        })
    }

    /// Like `live`, and held against other edits until the transaction ends.
    pub async fn lock_live(user: &User, kind: ItemKind, id: Uuid) -> laravel::Result<Option<Item>> {
        let id = id.to_string();

        none_if_missing(match kind {
            ItemKind::Task => Task::lock_live(user, &id).await.map(Item::Task),
            ItemKind::Event => Event::lock_live(user, &id).await.map(Item::Event),
        })
    }

    pub async fn payload(&self) -> laravel::Result<ItemPayload> {
        Ok(match self {
            Item::Task(task) => ItemPayload::Task(TaskPayload::of(task).await?),
            Item::Event(event) => ItemPayload::from(event),
        })
    }

    /// Every field an agent change can touch.
    pub fn fields(&self) -> Fields {
        object(match self {
            Item::Task(task) => json!({
                "title": task.title,
                "status": task.status,
                "due_on": task.due_on,
                "start_minute": task.start_minute,
                "duration_minutes": task.duration_minutes,
                "tag": task.tag,
            }),
            Item::Event(event) => json!({
                "title": event.title,
                "starts_at": event.starts_at,
                "ends_at": event.ends_at,
            }),
        })
    }

    /// The fields that say when the item is. They depend on each other, so they count as one (BH-AGT-12).
    fn slot(&self) -> &'static [&'static str] {
        match self {
            Item::Task(_) => &["due_on", "start_minute", "duration_minutes"],
            Item::Event(_) => &["starts_at", "ends_at"],
        }
    }

    /// Whether every field `recorded` names still has the value it names.
    pub fn equals(&self, recorded: &Fields) -> bool {
        let now = self.fields();

        recorded.iter().all(|(name, value)| now.get(name) == Some(value))
    }

    /// When the item is, as one phrase on the person's own clock: "Tue 29 Dec, 09:00 to 10:00".
    pub fn when(&self, user: &User) -> String {
        match self {
            Item::Task(task) => {
                let Some(day) = task.due_on else {
                    return "no date".to_owned();
                };
                let day = day.strftime("%a %-d %b");

                match (task.start_minute, task.end_minute()) {
                    (Some(start), Some(end)) => format!("{day}, {} to {}", clock(start), clock(end)),
                    _ => day.to_string(),
                }
            }
            Item::Event(event) => {
                let zone = planner::zone(user);
                let start = event.starts_at.to_zoned_datetime(zone.clone());
                let end = event.ends_at.to_zoned_datetime(zone);
                let end_format = if start.date() == end.date() {
                    "%H:%M"
                } else {
                    "%a %-d %b, %H:%M"
                };

                format!("{} to {}", start.format("%a %-d %b, %H:%M"), end.format(end_format))
            }
        }
    }
}

fn none_if_missing(item: laravel::Result<Item>) -> laravel::Result<Option<Item>> {
    match item {
        Err(error) if error.status() == StatusCode::NOT_FOUND => Ok(None),
        other => other.map(Some),
    }
}

pub fn object(value: Value) -> Fields {
    match value {
        Value::Object(fields) => fields,
        _ => Fields::new(),
    }
}

/// The fields an edit touched, as they were and as they are now. When one field of the slot moved, all of it is in
/// both, so an undo can tell whether any of it was changed again.
pub fn difference(before: &Item, after: &Item) -> (Fields, Fields) {
    let (was, now) = (before.fields(), after.fields());
    let differs = |name: &str| was.get(name) != now.get(name);
    let slot = before.slot();
    let slot_moved = slot.iter().any(|name| differs(name));
    let touched = |fields: &Fields| -> Fields {
        fields
            .iter()
            .filter(|(name, _)| differs(name) || (slot_moved && slot.contains(&name.as_str())))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    };
    let (mut was, now) = (touched(&was), touched(&now));

    // Undoing "marked open again" puts this moment back.
    if let Item::Task(Task {
        done_at: Some(done_at), ..
    }) = before
        && was.contains_key("status")
    {
        was.insert("done_at".to_owned(), json!(done_at));
    }

    (was, now)
}

/// One sentence of what an edit did, as the chat line shows it.
pub fn edit_detail(user: &User, before: &Item, after: &Item) -> String {
    let mut parts = Vec::new();

    if before.title() != after.title() {
        parts.push(format!("Renamed from \"{}\"", before.title()));
    }

    match (before, after) {
        (Item::Task(was), Item::Task(now)) => {
            if (was.due_on, was.start_minute) != (now.due_on, now.start_minute) {
                parts.push(if was.due_on.is_none() {
                    format!("Scheduled for {}", after.when(user))
                } else if now.due_on.is_none() {
                    format!("Date removed, was {}", before.when(user))
                } else if was.due_on == now.due_on {
                    retimed(was, now)
                } else {
                    moved(user, before, after)
                });
            } else if let (Some(was), Some(now)) = (was.duration_minutes, now.duration_minutes)
                && was != now
            {
                parts.push(format!("Length changed from {was} to {now} minutes"));
            }
            match now.tag {
                tag if tag == was.tag => {}
                Some(tag) => parts.push(format!("Tagged {}", tag_name(tag))),
                None => parts.push("Tag removed".to_owned()),
            }
            match (was.status, now.status) {
                (TaskStatus::Todo, TaskStatus::Done) => parts.push("Marked done".to_owned()),
                (TaskStatus::Done, TaskStatus::Todo) => parts.push("Marked open again".to_owned()),
                _ => {}
            }
        }
        (Item::Event(was), Item::Event(now)) => {
            if was.starts_at != now.starts_at {
                parts.push(moved(user, before, after));
            } else if was.ends_at != now.ends_at {
                parts.push(format!(
                    "Now ends {}",
                    after.when(user).rsplit(" to ").next().unwrap_or_default()
                ));
            }
        }
        _ => {}
    }

    parts.join("; ")
}

fn moved(user: &User, before: &Item, after: &Item) -> String {
    format!("Moved from {} to {}", before.when(user), after.when(user))
}

/// A move within one day names the day once, so that the times are what differs.
fn retimed(was: &Task, now: &Task) -> String {
    let day = now
        .due_on
        .map(|day| day.strftime("%a %-d %b").to_string())
        .unwrap_or_default();
    let times = |task: &Task| {
        Some(format!(
            "{} to {}",
            clock(task.start_minute?),
            clock(task.end_minute()?)
        ))
    };

    match (times(was), times(now)) {
        (Some(was), Some(now)) => format!("Time on {day} changed from {was} into {now}"),
        (Some(was), None) => format!("Time removed on {day}, was {was}"),
        (None, now) => format!("Set for {} on {day}", now.unwrap_or_default()),
    }
}

/// What the model reads after an add.
pub fn added(user: &User, item: &Item) -> Value {
    let (noun, _) = nouns(item);

    json!({
        "id": item.id(),
        "result": format!("Added {noun} \"{}\": {}.", item.title(), item.when(user)),
    })
}

/// What the model reads after an edit; `change` is `None` when the edit changed nothing.
pub fn edited(user: &User, after: &Item, change: Option<&AiChange>) -> Value {
    let (noun, first_word) = nouns(after);
    let (id, title, when) = (after.id(), after.title(), after.when(user));

    match change {
        Some(change) => json!({
            "id": id,
            "result": format!("{first_word} \"{title}\" is now: {when}. {}.", change.detail),
        }),
        None => json!({
            "id": id,
            "changed": false,
            "result": format!("Nothing changed: {noun} \"{title}\" already was like that ({when})."),
        }),
    }
}

/// The word for the item inside a sentence and at its start.
fn nouns(item: &Item) -> (&'static str, &'static str) {
    match item {
        Item::Task(_) => ("task", "Task"),
        Item::Event(_) => ("event", "Event"),
    }
}

/// The tasks as the lines of a list the model reads.
pub async fn task_lines(tasks: &[Task]) -> laravel::Result<Vec<String>> {
    let ids: Vec<Uuid> = tasks.iter().map(|task| task.id).collect();
    let attached = files::of(&ids).await?;

    Ok(tasks
        .iter()
        .map(|task| task_line(task, attached.get(&task.id).map_or(&[], Vec::as_slice)))
        .collect())
}

/// Of its files the model reads the names only (BR-DRV-02).
fn task_line(task: &Task, attached: &[TaskFile]) -> String {
    let slot = match (task.due_on, task.start_minute, task.end_minute()) {
        (Some(day), Some(start), Some(end)) => format!("{day} {}-{}", clock(start), clock(end)),
        (Some(day), ..) => day.to_string(),
        _ => "no date".to_owned(),
    };
    let state = if task.status == TaskStatus::Done {
        "done"
    } else {
        "open"
    };
    let tag = task.tag.map(|tag| format!(" | {}", tag_name(tag))).unwrap_or_default();

    let mut line = format!("{} | {slot} | {state}{tag} | {}", task.id, task.title);
    if !attached.is_empty() {
        let names: Vec<String> = attached.iter().map(|file| format!("{:?}", file.name)).collect();
        line = format!("{line} | files: {}", names.join(", "));
    }

    line
}

/// An event as one line of a list the model reads.
pub fn event_line(user: &User, event: &Event) -> String {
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
    let read_only = if event.source == EventSource::Google || !event.editable {
        " | from Google Calendar, cannot be changed"
    } else {
        ""
    };

    format!("{} | {slot}{read_only} | {}", event.id, event.title)
}

fn clock(minute: i16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

fn tag_name(tag: Tag) -> String {
    json!(tag).as_str().unwrap_or_default().to_owned()
}
