use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::{Tag, User};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionState {
    #[default]
    Open,
    Accepted,
    Dismissed,
}

/// One block of a drafted week, not on the calendar until the person accepts it.
#[model]
pub struct Suggestion {
    pub id: Uuid,
    pub user_id: Uuid,
    /// The draft that made it; accepting records its change there.
    pub turn_id: Uuid,
    /// The task it places; `None` proposes a new block (BR-MEM-17).
    pub task_id: Option<Uuid>,
    pub title: String,
    pub due_on: Date,
    pub start_minute: i16,
    pub duration_minutes: i16,
    pub tag: Option<Tag>,
    pub why: String,
    #[default]
    pub state: SuggestionState,
    /// The change that accepting it made, for undo.
    pub change_id: Option<Uuid>,
    pub created_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
