use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::User;
use crate::planner::parse_id;

/// A routine the person made in their own Claude app, and the token that fires it. The token is stored encrypted and
/// never serialised (BR-RUN-24); the browser sees `last_four` only.
#[model]
pub struct ClaudeRoutine {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub routine_id: String,
    #[serde(skip)]
    pub token: Encrypted<String>,
    pub last_four: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl ClaudeRoutine {
    /// The person's routines, by name.
    pub async fn of(user: &User) -> laravel::Result<Vec<ClaudeRoutine>> {
        ClaudeRoutine::query()
            .filter(ClaudeRoutine::user_id.eq(user.id))
            .order_by(ClaudeRoutine::name)
            .get()
            .await
    }

    /// The routine, only when it is the person's own: another person's id is as good as none.
    pub async fn owned(user_id: Uuid, id: Uuid) -> laravel::Result<Option<ClaudeRoutine>> {
        ClaudeRoutine::query()
            .filter(ClaudeRoutine::user_id.eq(user_id) & ClaudeRoutine::id.eq(id))
            .first()
            .await
    }

    /// Another person's routine and a malformed id answer the same 404 (BR-ACC-08).
    pub async fn find_own(user: &User, id: &str) -> laravel::Result<ClaudeRoutine> {
        ClaudeRoutine::owned(user.id, parse_id(id)?).await?.or_abort(404)
    }
}
