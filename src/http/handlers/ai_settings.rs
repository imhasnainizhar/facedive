//! Settings > AI models (docs/architecture/agent.md, "Routes"). Handlers that answer 501 are not built yet.

use laravel::prelude::*;

use crate::agent::not_built;
use crate::models::{Provider, User};

#[laravel::input]
#[validate(authenticated)]
pub struct SaveKey {
    #[validate(required)]
    pub key: String,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ChooseModel {
    pub provider: Provider,
    #[validate(required)]
    pub id: String,
}

/// GET /settings/ai: the Settings page, section `ai`, with props `ai`.
pub async fn show(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    not_built("settings ai")
}

/// PUT /settings/ai/keys/{provider}
pub async fn save_key(
    Params(_provider): Params<String>,
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<SaveKey>,
) -> laravel::Result<Response> {
    not_built("save_key")
}

/// DELETE /settings/ai/keys/{provider}
pub async fn remove_key(
    Params(_provider): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    not_built("remove_key")
}

/// PATCH /settings/ai
pub async fn choose_model(
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<ChooseModel>,
) -> laravel::Result<Response> {
    not_built("choose_model")
}
