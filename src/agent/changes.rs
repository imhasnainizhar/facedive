//! `ai_changes`: what the agent or a connected app did to which item, how to take it back, and the question before a
//! delete. A change belongs to a `Source`; undo and answer look only at the person who owns it, so they serve both.
//!
//! Ids that come from a URL are `&str`, so a malformed one answers the same 404 as an unknown one; ids the server
//! holds are `Uuid`. Every function that changes an item goes through `planner::{tasks, events}` and joins the caller's
//! transaction (`db::transaction` is ambient), so an item change and its `ai_changes` row commit together.

use std::collections::{HashMap, HashSet};

use laravel::db::{self, Builder};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::Sometimes;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::agent::item::{self, Fields, Item, object};
use crate::agent::refusal::conflict;
use crate::http::payloads::{ChangePayload, ItemPayload, TaskPayload, UndoAllPayload};
use crate::models::{AiChange, AiTurn, ChangeAction, ChangeState, Connection, Event, ItemKind, Task, User};
use crate::planner::events::{self, EditEvent};
use crate::planner::files::{self, FilesByTask};
use crate::planner::tasks::{self, EditTask};
use crate::planner::{self, TRASH_DAYS};

/// What people read when an undo finds the item changed again (BH-AGT-12).
pub const CHANGED_SINCE: &str = "This was changed again since, so it was left as it is";

const ASKED_BEFORE_CHANGE: &str =
    "This was changed after the question was asked, so it was not deleted. Keep it, or ask for the deletion again";
const READ_ONLY: &str = "This event can only be changed in Google Calendar now, so it was left as it is";
const ALREADY_ANSWERED: &str = "This question is closed: you answered it the other way, or were asked again since";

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

fn too_old() -> laravel::Error {
    conflict(
        "too_old",
        format!("This is more than {TRASH_DAYS} days old, so it can no longer be undone"),
    )
}

/// `source` added `item`. `before` is empty, `after` holds every field.
pub async fn record_add(user: &User, source: Source, item: &Item) -> laravel::Result<AiChange> {
    let change = NewChange {
        action: ChangeAction::Add,
        detail: item.when(user),
        before: None,
        after: Some(item.fields()),
    };

    record(user, source, item, change).await
}

/// `source` changed `before` into `after`; both hold only the fields it touched. `None`, with nothing recorded, when
/// the edit changed nothing.
pub async fn record_edit(
    user: &User,
    source: Source,
    before: &Item,
    after: &Item,
) -> laravel::Result<Option<AiChange>> {
    let (was, now) = item::difference(before, after);
    if now.is_empty() {
        return Ok(None);
    }

    let change = NewChange {
        action: ChangeAction::Edit,
        detail: item::edit_detail(user, before, after),
        before: Some(was),
        after: Some(now),
    };

    record(user, source, after, change).await.map(Some)
}

/// `source` asks to delete `item`: state `asked`, nothing is deleted (BR-AGT-02, 08, BR-CON-13).
pub async fn record_ask(user: &User, source: Source, item: &Item) -> laravel::Result<AiChange> {
    let change = NewChange {
        action: ChangeAction::Delete,
        detail: item.when(user),
        before: Some(item.fields()),
        after: None,
    };

    record(user, source, item, change).await
}

/// The delete questions about these items that nobody answered yet, held against an answer until the transaction ends.
pub async fn questions_about(user: &User, items: &[Uuid]) -> laravel::Result<Vec<AiChange>> {
    AiChange::query()
        .filter(
            AiChange::user_id.eq(user.id)
                & AiChange::item_id.is_in(items.to_vec())
                & AiChange::state.eq(ChangeState::Asked),
        )
        .order_by(AiChange::id)
        .lock_for_update()
        .get()
        .await
}

/// Whether the person can still answer `question` with Delete. One about the item as it no longer is could only be
/// refused, so it is closed as kept and makes room for a new one.
pub async fn still_waits(question: &mut AiChange, item: &Item) -> laravel::Result<bool> {
    if describes(question, item) {
        return Ok(true);
    }

    update!(question {
        state: ChangeState::Kept,
        answered_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(false)
}

fn describes(question: &AiChange, item: &Item) -> bool {
    item.equals(&object(question.before.clone().unwrap_or_default()))
}

struct NewChange {
    action: ChangeAction,
    detail: String,
    before: Option<Fields>,
    after: Option<Fields>,
}

async fn record(user: &User, source: Source, item: &Item, change: NewChange) -> laravel::Result<AiChange> {
    let state = match change.action {
        ChangeAction::Delete => ChangeState::Asked,
        ChangeAction::Add | ChangeAction::Edit => ChangeState::Applied,
    };

    db::transaction(async |_| {
        // Whoever holds the turn or the connection takes the next place.
        let last: Option<i32> = match source {
            Source::Turn(turn_id) => {
                AiTurn::query()
                    .filter(AiTurn::id.eq(turn_id))
                    .lock_for_update()
                    .value(AiTurn::id)
                    .await?;

                AiChange::query()
                    .filter(AiChange::turn_id.eq(turn_id))
                    .max(AiChange::position)
                    .await?
            }
            Source::Connection(connection_id) => {
                Connection::query()
                    .filter(Connection::id.eq(connection_id) & Connection::user_id.eq(user.id))
                    .lock_for_update()
                    .value(Connection::id)
                    .await?;

                AiChange::query()
                    .filter(AiChange::connection_id.eq(connection_id))
                    .max(AiChange::position)
                    .await?
            }
        };

        create!(AiChange {
            user_id: user.id,
            turn_id: source.turn_id(),
            connection_id: source.connection_id(),
            position: last.unwrap_or(0) + 1,
            action: change.action,
            item_kind: item.kind(),
            item_id: item.id(),
            title: item.title(),
            detail: change.detail,
            before: change.before.map(Value::Object),
            after: change.after.map(Value::Object),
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
    let (mut left_items, mut left_titles) = (HashSet::new(), Vec::new());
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
            Err(error) if error.status() == StatusCode::CONFLICT => {
                left += 1;
                if left_items.insert(change.item_id) {
                    left_titles.push(change.title);
                }
            }
            Err(error) => return Err(error),
        }
    }

    Ok(UndoAllPayload {
        changes: undone,
        left,
        left_titles,
    })
}

/// The person's answer to a delete question: `true` deletes through the planner, `false` keeps. The same answer again
/// changes nothing; the opposite answer is 409 `answered` (BH-AGT-15). Yes is 409 `changed_since` when the item is no
/// longer as the question describes it, and the question still waits.
pub async fn answer(user: &User, change_id: &str, delete: bool) -> laravel::Result<ChangePayload> {
    let change = db::transaction(async |_| {
        let mut change = locked(user, change_id).await?;
        if change.action != ChangeAction::Delete {
            return Err(laravel::abort(404));
        }

        match (change.state, delete) {
            (ChangeState::Asked, true) => {
                // An item that is already gone counts as deleted.
                if let Some(item) = Item::lock_live(user, change.item_kind, change.item_id).await? {
                    if !describes(&change, &item) {
                        return Err(conflict("changed_since", ASKED_BEFORE_CHANGE));
                    }
                    delete_item(user, change.item_kind, change.item_id).await?;
                }
                update!(change {
                    state: ChangeState::Applied,
                    answered_at: Some(laravel::now().timestamp()),
                })
                .await?;
            }
            (ChangeState::Asked, false) => {
                update!(change {
                    state: ChangeState::Kept,
                    answered_at: Some(laravel::now().timestamp()),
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
    Ok(of_turns(&[turn_id]).await?.remove(&turn_id).unwrap_or_default())
}

/// The changes of these turns in the order they were made, each with its item as it is now: a fixed number of queries,
/// however many turns there are.
pub async fn of_turns(turns: &[Uuid]) -> laravel::Result<HashMap<Uuid, Vec<ChangePayload>>> {
    let made: Vec<AiChange> = AiChange::query()
        .filter(AiChange::turn_id.is_in(turns.to_vec()))
        .order_by(AiChange::position.asc())
        .get()
        .await?;

    let items = Items::load(&made.iter().collect::<Vec<_>>()).await?;

    let mut by_turn: HashMap<Uuid, Vec<ChangePayload>> = HashMap::new();
    for change in &made {
        let Some(turn_id) = change.turn_id else { continue };
        by_turn
            .entry(turn_id)
            .or_default()
            .push(ChangePayload::new(change, items.for_change(change)));
    }

    Ok(by_turn)
}

/// The tasks and events that changes are about, as they are now.
pub struct Items {
    tasks: HashMap<Uuid, Task>,
    events: HashMap<Uuid, Event>,
    attached: FilesByTask,
}

impl Items {
    pub async fn load(changes: &[&AiChange]) -> laravel::Result<Self> {
        let ids = |kind| {
            changes
                .iter()
                .filter(move |change| change.item_kind == kind)
                .map(|change| change.item_id)
                .collect::<Vec<_>>()
        };

        let tasks: HashMap<Uuid, Task> = Task::query()
            .filter(Task::id.is_in(ids(ItemKind::Task)) & Task::deleted_at.is_null())
            .get()
            .await?
            .into_iter()
            .map(|task| (task.id, task))
            .collect();
        let attached = files::of(&tasks.keys().copied().collect::<Vec<_>>()).await?;

        Ok(Self {
            tasks,
            attached,
            events: Event::query()
                .filter(Event::id.is_in(ids(ItemKind::Event)) & Event::deleted_at.is_null())
                .get()
                .await?
                .into_iter()
                .map(|event| (event.id, event))
                .collect(),
        })
    }

    /// `None` when the item is deleted.
    pub fn for_change(&self, change: &AiChange) -> Option<ItemPayload> {
        match change.item_kind {
            ItemKind::Task => self
                .tasks
                .get(&change.item_id)
                .map(|task| ItemPayload::Task(TaskPayload::new(task, self.attached.for_task(task.id)))),
            ItemKind::Event => self.events.get(&change.item_id).map(ItemPayload::from),
        }
    }
}

/// What connected apps did or asked, whichever of them it was, ended ones included.
pub fn by_apps(user: &User) -> Builder<AiChange> {
    AiChange::query().filter(AiChange::user_id.eq(user.id) & AiChange::connection_id.is_not_null())
}

/// The delete questions of connected apps that the person has not answered.
pub fn asked_by_apps(user: &User) -> Builder<AiChange> {
    by_apps(user).filter(AiChange::state.eq(ChangeState::Asked))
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

    let item = match item {
        Some(item) => Some(item.payload().await?),
        None => None,
    };

    Ok(ChangePayload::new(change, item))
}

async fn delete_item(user: &User, kind: ItemKind, id: Uuid) -> laravel::Result<()> {
    let id = id.to_string();

    match kind {
        ItemKind::Task => tasks::delete(user, &id).await.map(drop),
        ItemKind::Event => events::delete(user, &id).await.map(drop).map_err(read_only),
    }
}

/// An event that Google has made read-only since is left, like one that was changed since, so that the others can still
/// be undone (BH-AGT-14).
fn read_only(error: laravel::Error) -> laravel::Error {
    match error.status() {
        StatusCode::FORBIDDEN => conflict("read_only", READ_ONLY),
        _ => error,
    }
}

/// Undoes one locked change, holding its item from the compare to the write. Already undone answers it unchanged; a
/// delete question that was not answered yes has nothing to undo.
async fn undo_one(user: &User, mut change: AiChange) -> laravel::Result<AiChange> {
    if change.state != ChangeState::Applied {
        return Ok(change);
    }
    if change.undo_expired() {
        return Err(too_old());
    }

    let changed_since = || conflict("changed_since", CHANGED_SINCE);
    let id = change.item_id.to_string();
    let after = object(change.after.clone().unwrap_or_default());

    match change.action {
        ChangeAction::Add => {
            // An item that is already deleted is what undoing an add wants.
            if let Some(item) = Item::lock_live(user, change.item_kind, change.item_id).await? {
                if !item.equals(&after) {
                    return Err(changed_since());
                }
                delete_item(user, change.item_kind, change.item_id).await?;
            }
        }
        ChangeAction::Edit => {
            let item = Item::lock_live(user, change.item_kind, change.item_id)
                .await?
                .ok_or_else(changed_since)?;
            if !item.equals(&after) {
                return Err(changed_since());
            }

            match put_back(user, &change).await {
                // The planner checks the whole item, with what the person made of it since.
                Err(error) if error.status() == StatusCode::UNPROCESSABLE_ENTITY => return Err(changed_since()),
                other => other?,
            }
        }
        ChangeAction::Delete => {
            let restored = match change.item_kind {
                ItemKind::Task => tasks::restore(user, &id).await.map(drop),
                ItemKind::Event => events::restore(user, &id).await.map(drop).map_err(read_only),
            };
            match restored {
                Err(error) if error.status() == StatusCode::NOT_FOUND => return Err(too_old()),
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

async fn put_back(user: &User, change: &AiChange) -> laravel::Result<()> {
    let id = change.item_id.to_string();
    let before = object(change.before.clone().unwrap_or_default());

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
            let finished_at = present(&before, "done_at")?.present().copied();

            tasks::put_back(user, &id, &input, finished_at).await
        }
        ItemKind::Event => {
            let input = EditEvent {
                title: present(&before, "title")?,
                starts_at: present(&before, "starts_at")?,
                ends_at: present(&before, "ends_at")?,
            };

            events::edit(user, &id, &input).await.map(drop).map_err(read_only)
        }
    }
}

/// `Present` when the change recorded the field, else `Missing`: the planner leaves a missing field as it is.
fn present<T: DeserializeOwned>(fields: &Fields, name: &str) -> laravel::Result<Sometimes<T>> {
    match fields.get(name) {
        Some(value) => Ok(Sometimes::Present(serde_json::from_value(value.clone())?)),
        None => Ok(Sometimes::Missing),
    }
}
