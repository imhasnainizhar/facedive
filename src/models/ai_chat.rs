use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{Provider, User};

/// A conversation. Its model is the one chosen for it and holds for this chat only (BR-AGT-25).
#[model]
pub struct AiChat {
    pub id: Uuid,
    pub user_id: Uuid,
    pub title: String,
    pub provider: Provider,
    pub model: String,
    pub model_name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
