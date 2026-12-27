use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// A preference lasts; an episode is one dated moment (BR-MEM-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    Preference,
    Episode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum MemorySource {
    Chat,
    Person,
}

#[model]
pub struct Memory {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: MemoryKind,
    pub text: String,
    /// Set exactly for an episode.
    pub happened_on: Option<Date>,
    pub source: MemorySource,
    /// The turn it was learned from; `None` once that chat is deleted.
    pub turn_id: Option<Uuid>,
    /// The person wrote or edited it, so learning never changes it (BR-MEM-09).
    #[default]
    pub own: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
