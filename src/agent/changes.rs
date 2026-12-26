//! `ai_changes`: what the agent did to which item, how to take it back, and the question before a delete.
//!
//! Ids that come from a URL are `&str`, so a malformed one answers the same 404 as an unknown one; ids the server
//! holds are `Uuid`. Every function that changes an item goes through `planner::{tasks, events}` and joins the caller's
//! transaction (`db::transaction` is ambient), so an item change and its `ai_changes` row commit together.

// Remove when the bodies below are built: until then their arguments are unused.
#![allow(unused_variables)]

use laravel::str::Uuid;

use crate::agent::not_built;
use crate::http::payloads::{ChangePayload, UndoAllPayload};
use crate::models::{AiChange, Event, Task, User};

/// A task or an event, before or after a change.
#[derive(Clone, Debug)]
pub enum Item {
    Task(Task),
    Event(Event),
}

/// The agent added `item`. `before` is empty, `after` holds every field.
pub async fn record_add(user_id: Uuid, turn_id: Uuid, item: &Item) -> laravel::Result<AiChange> {
    not_built("record_add")
}

/// The agent changed `before` into `after`; both hold only the fields that differ. The next free `position` of the
/// turn is taken under a lock, because tools may run at the same time.
pub async fn record_edit(user_id: Uuid, turn_id: Uuid, before: &Item, after: &Item) -> laravel::Result<AiChange> {
    not_built("record_edit")
}

/// The agent asks to delete `item`: state `asked`, nothing is deleted (BR-AGT-02, 08).
pub async fn record_ask(user_id: Uuid, turn_id: Uuid, item: &Item) -> laravel::Result<AiChange> {
    not_built("record_ask")
}

/// Puts back the fields the agent changed. 404; 409 `changed_since` when the item no longer equals `after`
/// (BH-AGT-12). Undoing a change that is already undone answers it unchanged.
pub async fn undo(user: &User, change_id: &str) -> laravel::Result<ChangePayload> {
    not_built("undo")
}

/// Undoes every change of the turn that still can be, and counts the ones left (BH-AGT-14).
pub async fn undo_all(user: &User, turn_id: &str) -> laravel::Result<UndoAllPayload> {
    not_built("undo_all")
}

/// The person's answer to a delete question: `true` deletes through the planner, `false` keeps. The same answer again
/// changes nothing; the opposite answer is 409 `answered` (BH-AGT-15).
pub async fn answer(user: &User, change_id: &str, delete: bool) -> laravel::Result<ChangePayload> {
    not_built("answer")
}

/// The changes of a turn in the order they were made, each with its item as it is now.
pub async fn for_turn(turn_id: Uuid) -> laravel::Result<Vec<ChangePayload>> {
    not_built("for_turn")
}
