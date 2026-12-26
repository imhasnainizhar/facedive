//! The agent's HTTP routes (docs/architecture/agent.md, "Routes"). Handlers that answer 501 are not built yet.

use laravel::prelude::*;
use laravel::str::Uuid;

use crate::agent::not_built;
use crate::models::{Provider, User};

/// A model picked for one chat. It must be one the provider offers, or typed by name (BH-AGT-26).
#[laravel::input]
#[validate(authenticated)]
pub struct ModelChoice {
    pub provider: Provider,
    #[validate(required)]
    pub id: String,
}

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewTurn {
    #[validate(required)]
    pub key: Uuid,
    pub chat_id: Option<Uuid>,
    #[validate(required, max_length(4000))]
    pub message: String,
    pub model: Option<ModelChoice>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteAnswer {
    #[validate(required)]
    pub delete: bool,
}

/// POST /agent/turns
pub async fn store_turn(
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<NewTurn>,
) -> laravel::Result<Response> {
    not_built("store_turn")
}

/// GET /agent/turns/{id}/events
pub async fn watch_turn(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    not_built("watch_turn")
}

/// POST /agent/turns/{id}/stop
pub async fn stop_turn(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    not_built("stop_turn")
}

/// POST /agent/turns/{id}/undo
pub async fn undo_turn(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    not_built("undo_turn")
}

/// POST /agent/changes/{id}/undo
pub async fn undo_change(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    not_built("undo_change")
}

/// POST /agent/changes/{id}/answer
pub async fn answer_change(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<DeleteAnswer>,
) -> laravel::Result<Response> {
    not_built("answer_change")
}

/// GET /agent/chats
pub async fn index_chats(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    not_built("index_chats")
}

/// GET /agent/chats/{id}
pub async fn show_chat(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    not_built("show_chat")
}

/// DELETE /agent/chats/{id}
pub async fn destroy_chat(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    not_built("destroy_chat")
}

/// GET /agent/models
pub async fn index_models(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    not_built("index_models")
}
