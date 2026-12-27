use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{ItemKind, User};
use crate::planner::parse_id;

/// What a person allowed: one app reaching their tasks and events. Ending a connection sets `ended_at` and keeps the
/// row, so what the app changed stays listed and undoable.
#[model]
pub struct Connection {
    pub id: Uuid,
    pub user_id: Uuid,
    pub client_id: String,
    pub name: String,
    /// The site the app's answers go to, which the person saw before pressing Allow (BH-CON-07).
    pub redirect_host: String,
    pub scope: String,
    pub last_used_at: Option<Timestamp>,
    pub ended_at: Option<Timestamp>,
    pub created_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Connection {
    /// Another person's connection, an ended one and a malformed id all answer the same 404 (BR-ACC-08).
    pub async fn find_live(user: &User, id: &str) -> laravel::Result<Connection> {
        Connection::query()
            .filter(Connection::user_id.eq(user.id) & Connection::id.eq(parse_id(id)?) & Connection::ended_at.is_null())
            .first()
            .await?
            .or_abort(404)
    }

    /// The person's connections that have not ended, newest first.
    pub async fn live_of(user: &User) -> laravel::Result<Vec<Connection>> {
        Connection::query()
            .filter(Connection::user_id.eq(user.id) & Connection::ended_at.is_null())
            .order_by(Connection::created_at.desc())
            .order_by(Connection::id.desc())
            .get()
            .await
    }
}

/// The item a connection's call made, kept for ten minutes so the same call returns it again (BR-CON-15). The key is
/// (`connection_id`, `fingerprint`); the model's key only lets `create!` run, so never `find` or `update` one.
#[model]
pub struct ConnectCall {
    pub connection_id: Uuid,
    #[key]
    pub fingerprint: String,
    pub item_kind: ItemKind,
    pub item_id: Uuid,
    pub created_at: Timestamp,
}

/// The two kinds of token a connection holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TokenKind {
    Access,
    Refresh,
}

/// An access or refresh token, stored only as SHA-256.
#[model]
pub struct ConnectToken {
    pub id: Uuid,
    pub connection_id: Uuid,
    pub kind: TokenKind,
    pub token_hash: String,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
    pub created_at: Timestamp,
}

/// A code the app gets after Allow, stored only as SHA-256. `connection_id` is set once it is exchanged.
#[model]
pub struct ConnectCode {
    #[key]
    pub code_hash: String,
    pub user_id: Uuid,
    pub client_id: String,
    pub redirect_uri: String,
    pub challenge: String,
    pub resource: String,
    pub scope: String,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
    pub connection_id: Option<Uuid>,
}
