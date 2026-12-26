use laravel::ai::Schema;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{AiTurn, User};
use crate::planner::trash_cutoff;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ChangeAction {
    Add,
    Edit,
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, Schema)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    Task,
    Event,
}

/// `Asked` and `Kept` exist only for a delete: the person has not answered, or answered no.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ChangeState {
    Asked,
    Applied,
    Undone,
    Kept,
}

/// One thing the agent did to one task or event, in the order it did it. `before` and `after` hold only the fields
/// the change touched, where the fields that say when the item is count as one. `item_id` has no foreign key: the item
/// may be purged while the line stays in the chat.
#[model]
pub struct AiChange {
    pub id: Uuid,
    pub user_id: Uuid,
    pub turn_id: Uuid,
    pub position: i32,
    pub action: ChangeAction,
    pub item_kind: ItemKind,
    pub item_id: Uuid,
    pub title: String,
    pub detail: String,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub state: ChangeState,
    /// When the person answered a delete question; set exactly when they have.
    pub answered_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub turn: BelongsTo<AiTurn>,
}

impl AiChange {
    /// The days to undo it are over. For a delete they start when the person pressed Delete (BH-AGT-13).
    pub fn undo_expired(&self) -> bool {
        self.answered_at.unwrap_or(self.created_at) < trash_cutoff()
    }
}
