//! `ai_changes`: what the agent did to which item, how to take it back, and the question before a delete.
//!
//! Ids that come from a URL are `&str`, so a malformed one answers the same 404 as an unknown one; ids the server
//! holds are `Uuid`. Every function that changes an item goes through `planner::{tasks, events}` and joins the caller's
//! transaction (`db::transaction` is ambient), so an item change and its `ai_changes` row commit together.

use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::agent::refusal::conflict;
use crate::http::payloads::{ChangePayload, ItemPayload, UndoAllPayload};
use crate::models::{AiChange, AiTurn, ChangeAction, ChangeState, Event, ItemKind, Task, TaskStatus, User};
use crate::planner::events::{self, EditEvent};
use crate::planner::tasks::{self, EditTask};
use crate::planner::{self, trash_cutoff};

/// What people read when an undo finds the item changed again (BH-AGT-12).
pub const CHANGED_SINCE: &str = "This was changed again since, so it was left as it is";

const TOO_OLD: &str = "This is more than 30 days old, so it can no longer be undone";
const ALREADY_ANSWERED: &str = "You already answered this question the other way";

/// A task or an event, before or after a change.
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

    /// Every field an agent change can touch, as JSON: what `before` and `after` are cut from.
    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        let mut put = |name: &str, value: Result<Value, serde_json::Error>| {
            fields.insert(name.to_owned(), value.unwrap_or(Value::Null));
        };

        match self {
            Item::Task(task) => {
                put("title", serde_json::to_value(&task.title));
                put("status", serde_json::to_value(task.status));
                put("due_on", serde_json::to_value(task.due_on));
                put("start_minute", serde_json::to_value(task.start_minute));
                put("duration_minutes", serde_json::to_value(task.duration_minutes));
                put("tag", serde_json::to_value(task.tag));
            }
            Item::Event(event) => {
                put("title", serde_json::to_value(&event.title));
                put("starts_at", serde_json::to_value(event.starts_at));
                put("ends_at", serde_json::to_value(event.ends_at));
            }
        }

        fields
    }

    /// Whether the item is as it was when `after` was recorded: every field `after` names is unchanged.
    fn equals(&self, after: &Map<String, Value>) -> bool {
        let now = self.fields();

        after.iter().all(|(name, value)| now.get(name) == Some(value))
    }

    /// The item as it is now, or `None` when it is deleted or not the person's.
    async fn live(user: &User, kind: ItemKind, id: Uuid) -> laravel::Result<Option<Item>> {
        Ok(match kind {
            ItemKind::Task => Task::query()
                .filter(Task::user_id.eq(user.id) & Task::id.eq(id) & Task::deleted_at.is_null())
                .first()
                .await?
                .map(Item::Task),
            ItemKind::Event => Event::query()
                .filter(Event::user_id.eq(user.id) & Event::id.eq(id) & Event::deleted_at.is_null())
                .first()
                .await?
                .map(Item::Event),
        })
    }

    fn payload(&self) -> ItemPayload {
        match self {
            Item::Task(task) => ItemPayload::from(task),
            Item::Event(event) => ItemPayload::from(event),
        }
    }
}

/// When a task or an event is, as one phrase on the person's own clock: "Tue 29 Dec, 09:00 to 10:00".
pub fn when(user: &User, item: &Item) -> String {
    match item {
        Item::Task(task) => {
            let Some(day) = task.due_on else {
                return "no date".to_owned();
            };
            let day = day.strftime("%a %-d %b");

            match task.start_minute {
                Some(start) => {
                    let end = start + task.duration_minutes.unwrap_or(60);
                    format!("{day}, {} to {}", clock(start), clock(end))
                }
                None => day.to_string(),
            }
        }
        Item::Event(event) => {
            let zone = planner::zone(user);
            let start = event.starts_at.to_zoned_datetime(zone.clone());
            let end = event.ends_at.to_zoned_datetime(zone);

            if start.date() == end.date() {
                format!("{} to {}", start.format("%a %-d %b, %H:%M"), end.format("%H:%M"))
            } else {
                format!(
                    "{} to {}",
                    start.format("%a %-d %b, %H:%M"),
                    end.format("%a %-d %b, %H:%M")
                )
            }
        }
    }
}

pub fn clock(minute: i16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// One sentence of what an edit did, as the chat line shows it.
fn edit_detail(user: &User, before: &Item, after: &Item) -> String {
    let mut parts = Vec::new();

    if before.title() != after.title() {
        parts.push(format!("Renamed from \"{}\"", before.title()));
    }

    match (before, after) {
        (Item::Task(was), Item::Task(now)) => {
            if (was.due_on, was.start_minute) != (now.due_on, now.start_minute) {
                parts.push(moved(user, before, after, now.due_on.is_none(), was.due_on.is_none()));
            } else if was.duration_minutes != now.duration_minutes {
                let minutes = |task: &Task| task.duration_minutes.unwrap_or(60);
                parts.push(format!(
                    "Length changed from {} to {} minutes",
                    minutes(was),
                    minutes(now)
                ));
            }
            match (was.tag, now.tag) {
                (was, now) if was == now => {}
                (_, Some(tag)) => parts.push(format!("Tagged {}", tag_name(tag))),
                (_, None) => parts.push("Tag removed".to_owned()),
            }
            match (was.status, now.status) {
                (TaskStatus::Todo, TaskStatus::Done) => parts.push("Marked done".to_owned()),
                (TaskStatus::Done, TaskStatus::Todo) => parts.push("Marked open again".to_owned()),
                _ => {}
            }
        }
        (Item::Event(was), Item::Event(now)) => {
            if was.starts_at != now.starts_at {
                parts.push(moved(user, before, after, false, false));
            } else if was.ends_at != now.ends_at {
                parts.push(format!(
                    "Now ends {}",
                    when(user, after).rsplit(" to ").next().unwrap_or_default()
                ));
            }
        }
        _ => {}
    }

    parts.join("; ")
}

fn moved(user: &User, before: &Item, after: &Item, now_undated: bool, was_undated: bool) -> String {
    if was_undated {
        format!("Scheduled for {}", when(user, after))
    } else if now_undated {
        format!("Date removed, was {}", when(user, before))
    } else {
        format!("Moved from {} to {}", when(user, before), when(user, after))
    }
}

pub fn tag_name(tag: crate::models::Tag) -> String {
    serde_json::to_value(tag)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The agent added `item`. `before` is empty, `after` holds every field.
pub async fn record_add(user: &User, turn_id: Uuid, item: &Item) -> laravel::Result<AiChange> {
    record(
        user,
        turn_id,
        ChangeAction::Add,
        item,
        when(user, item),
        None,
        Some(item.fields()),
        ChangeState::Applied,
    )
    .await
}

/// The agent changed `before` into `after`; both hold only the fields that differ. The next free `position` of the
/// turn is taken under a lock, because tools may run at the same time. `None`, with nothing recorded, when the edit
/// changed nothing.
pub async fn record_edit(user: &User, turn_id: Uuid, before: &Item, after: &Item) -> laravel::Result<Option<AiChange>> {
    let (was, now) = (before.fields(), after.fields());
    let touched = |from: &Map<String, Value>, to: &Map<String, Value>| {
        from.iter()
            .filter(|(name, value)| to.get(*name) != Some(*value))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect::<Map<_, _>>()
    };
    let (before_fields, after_fields) = (touched(&was, &now), touched(&now, &was));

    if after_fields.is_empty() {
        return Ok(None);
    }

    let change = record(
        user,
        turn_id,
        ChangeAction::Edit,
        after,
        edit_detail(user, before, after),
        Some(before_fields),
        Some(after_fields),
        ChangeState::Applied,
    )
    .await?;

    Ok(Some(change))
}

/// The agent asks to delete `item`: state `asked`, nothing is deleted (BR-AGT-02, 08).
pub async fn record_ask(user: &User, turn_id: Uuid, item: &Item) -> laravel::Result<AiChange> {
    record(
        user,
        turn_id,
        ChangeAction::Delete,
        item,
        when(user, item),
        Some(item.fields()),
        None,
        ChangeState::Asked,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn record(
    user: &User,
    turn_id: Uuid,
    action: ChangeAction,
    item: &Item,
    detail: String,
    before: Option<Map<String, Value>>,
    after: Option<Map<String, Value>>,
    state: ChangeState,
) -> laravel::Result<AiChange> {
    db::transaction(async |_| {
        // Tools of one step may run at once: whoever holds the turn takes the next place.
        AiTurn::query()
            .filter(AiTurn::id.eq(turn_id))
            .lock_for_update()
            .value(AiTurn::id)
            .await?;
        let last: Option<i32> = AiChange::query()
            .filter(AiChange::turn_id.eq(turn_id))
            .max(AiChange::position)
            .await?;

        create!(AiChange {
            user_id: user.id,
            turn_id,
            position: last.unwrap_or(0) + 1,
            action,
            item_kind: item.kind(),
            item_id: item.id(),
            title: item.title(),
            detail,
            before: before.map(Value::Object),
            after: after.map(Value::Object),
            state,
        })
        .await
    })
    .await
}

/// Puts back the fields the agent changed. 404; 409 `changed_since` when the item no longer equals `after`
/// (BH-AGT-12). Undoing a change that is already undone answers it unchanged.
pub async fn undo(user: &User, change_id: &str) -> laravel::Result<ChangePayload> {
    let change = db::transaction(async |_| {
        let change = locked(user, change_id).await?;

        undo_one(user, change).await
    })
    .await?;

    payload(user, &change).await
}

/// Undoes every change of the turn that still can be, and counts the ones left (BH-AGT-14).
pub async fn undo_all(user: &User, turn_id: &str) -> laravel::Result<UndoAllPayload> {
    let turn = AiTurn::query()
        .filter(AiTurn::user_id.eq(user.id) & AiTurn::id.eq(planner::parse_id(turn_id)?))
        .first()
        .await?
        .or_abort(404)?;
    let changes = AiChange::query()
        .filter(AiChange::turn_id.eq(turn.id))
        .order_by(AiChange::position.desc())
        .get()
        .await?;

    let (mut undone, mut left) = (Vec::new(), 0);
    for change in changes {
        // A question the person has not answered yes to changed nothing, so there is nothing to leave.
        if matches!(change.state, ChangeState::Asked | ChangeState::Kept) {
            continue;
        }
        // Each in its own savepoint: one that cannot be undone leaves the others alone.
        let attempt = db::transaction(async |_| {
            let change = AiChange::query()
                .filter(AiChange::id.eq(change.id))
                .lock_for_update()
                .first()
                .await?
                .or_abort(404)?;

            if change.state != ChangeState::Applied {
                return Ok(None);
            }

            undo_one(user, change).await.map(Some)
        })
        .await;

        match attempt {
            Ok(Some(change)) => undone.push(payload(user, &change).await?),
            // Already undone: nothing to leave.
            Ok(None) => {}
            Err(error) if error.status() == StatusCode::CONFLICT => left += 1,
            Err(error) => return Err(error),
        }
    }

    Ok(UndoAllPayload { changes: undone, left })
}

/// The person's answer to a delete question: `true` deletes through the planner, `false` keeps. The same answer again
/// changes nothing; the opposite answer is 409 `answered` (BH-AGT-15).
pub async fn answer(user: &User, change_id: &str, delete: bool) -> laravel::Result<ChangePayload> {
    let change = db::transaction(async |_| {
        let mut change = locked(user, change_id).await?;
        if change.action != ChangeAction::Delete {
            return Err(laravel::abort(404));
        }

        match (change.state, delete) {
            (ChangeState::Asked, true) => {
                // An item that is already gone counts as deleted.
                match delete_item(user, change.item_kind, change.item_id).await {
                    Err(error) if error.status() == StatusCode::NOT_FOUND => {}
                    other => other?,
                }
                update!(change {
                    state: ChangeState::Applied
                })
                .await?;
            }
            (ChangeState::Asked, false) => {
                update!(change {
                    state: ChangeState::Kept
                })
                .await?;
            }
            (ChangeState::Applied | ChangeState::Undone, true) | (ChangeState::Kept, false) => {}
            _ => return Err(conflict("answered", ALREADY_ANSWERED)),
        }

        Ok(change)
    })
    .await?;

    payload(user, &change).await
}

/// The changes of a turn in the order they were made, each with its item as it is now.
pub async fn for_turn(turn_id: Uuid) -> laravel::Result<Vec<ChangePayload>> {
    let changes = AiChange::query()
        .filter(AiChange::turn_id.eq(turn_id))
        .order_by(AiChange::position.asc())
        .get()
        .await?;

    let ids = |kind| {
        changes
            .iter()
            .filter(move |change| change.item_kind == kind)
            .map(|change| change.item_id)
    };
    let tasks: HashMap<Uuid, Task> = Task::query()
        .filter(Task::id.is_in(ids(ItemKind::Task).collect::<Vec<_>>()) & Task::deleted_at.is_null())
        .get()
        .await?
        .into_iter()
        .map(|task| (task.id, task))
        .collect();
    let events: HashMap<Uuid, Event> = Event::query()
        .filter(Event::id.is_in(ids(ItemKind::Event).collect::<Vec<_>>()) & Event::deleted_at.is_null())
        .get()
        .await?
        .into_iter()
        .map(|event| (event.id, event))
        .collect();

    Ok(changes
        .iter()
        .map(|change| {
            let item = match change.item_kind {
                ItemKind::Task => tasks.get(&change.item_id).map(ItemPayload::from),
                ItemKind::Event => events.get(&change.item_id).map(ItemPayload::from),
            };

            ChangePayload::new(change, item)
        })
        .collect())
}

/// The person's own change, held against other answers and undos until the transaction ends.
async fn locked(user: &User, change_id: &str) -> laravel::Result<AiChange> {
    AiChange::query()
        .filter(AiChange::user_id.eq(user.id) & AiChange::id.eq(planner::parse_id(change_id)?))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)
}

async fn payload(user: &User, change: &AiChange) -> laravel::Result<ChangePayload> {
    let item = Item::live(user, change.item_kind, change.item_id).await?;

    Ok(ChangePayload::new(change, item.as_ref().map(Item::payload)))
}

async fn delete_item(user: &User, kind: ItemKind, id: Uuid) -> laravel::Result<()> {
    let id = id.to_string();

    match kind {
        ItemKind::Task => tasks::delete(user, &id).await.map(drop),
        ItemKind::Event => events::delete(user, &id).await.map(drop),
    }
}

/// Undoes one locked change. Already undone answers it unchanged; a delete question that was not answered yes has
/// nothing to undo.
async fn undo_one(user: &User, mut change: AiChange) -> laravel::Result<AiChange> {
    if change.state != ChangeState::Applied {
        return Ok(change);
    }
    if change.created_at < trash_cutoff() {
        return Err(conflict("too_old", TOO_OLD));
    }

    let changed_since = || conflict("changed_since", CHANGED_SINCE);
    let id = change.item_id.to_string();
    let before = fields_of(&change.before);
    let after = fields_of(&change.after);

    match change.action {
        ChangeAction::Add => {
            // An item that is already deleted is what undoing an add wants.
            if let Some(item) = Item::live(user, change.item_kind, change.item_id).await? {
                if !item.equals(&after) {
                    return Err(changed_since());
                }
                delete_item(user, change.item_kind, change.item_id).await?;
            }
        }
        ChangeAction::Edit => {
            let item = Item::live(user, change.item_kind, change.item_id)
                .await?
                .ok_or_else(changed_since)?;
            if !item.equals(&after) {
                return Err(changed_since());
            }

            match change.item_kind {
                ItemKind::Task => {
                    let input = EditTask {
                        title: present(&before, "title")?,
                        status: present(&before, "status")?,
                        due_on: present(&before, "due_on")?,
                        start_minute: present(&before, "start_minute")?,
                        duration_minutes: present(&before, "duration_minutes")?,
                        tag: present(&before, "tag")?,
                    };
                    tasks::edit(user, &id, &input).await?;
                }
                ItemKind::Event => {
                    let input = EditEvent {
                        title: present(&before, "title")?,
                        starts_at: present::<Timestamp>(&before, "starts_at")?,
                        ends_at: present::<Timestamp>(&before, "ends_at")?,
                    };
                    events::edit(user, &id, &input).await?;
                }
            }
        }
        ChangeAction::Delete => {
            let restored = match change.item_kind {
                ItemKind::Task => tasks::restore(user, &id).await.map(drop),
                ItemKind::Event => events::restore(user, &id).await.map(drop),
            };
            match restored {
                Err(error) if error.status() == StatusCode::NOT_FOUND => return Err(conflict("too_old", TOO_OLD)),
                other => other?,
            }
        }
    }

    update!(change {
        state: ChangeState::Undone
    })
    .await?;

    Ok(change)
}

fn fields_of(value: &Option<Value>) -> Map<String, Value> {
    match value {
        Some(Value::Object(fields)) => fields.clone(),
        _ => Map::new(),
    }
}

/// `Present` when the change recorded the field, else `Missing`: the planner leaves a missing field as it is.
fn present<T: DeserializeOwned>(fields: &Map<String, Value>, name: &str) -> laravel::Result<Sometimes<T>> {
    match fields.get(name) {
        Some(value) => Ok(Sometimes::Present(serde_json::from_value(value.clone())?)),
        None => Ok(Sometimes::Missing),
    }
}
