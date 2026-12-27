use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::User;

/// The Claude agent and environment made once for a person and a model, and reused by every run.
#[model]
pub struct RunAgent {
    pub id: Uuid,
    pub user_id: Uuid,
    pub model: String,
    pub revision: i32,
    pub agent_id: String,
    pub environment_id: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
