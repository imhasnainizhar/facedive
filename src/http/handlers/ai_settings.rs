//! Settings > AI models (docs/architecture/agent.md, "Routes").

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::agent::providers;
use crate::config::facedive::Facedive;
use crate::http::payloads::{AiSettingsPayload, DefaultModelPayload, KeyChangedPayload};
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
pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let ai = AiSettingsPayload {
        providers: providers::states(&user).await?,
        local_server: laravel::config().section::<Facedive>().local_ai_url.is_some(),
    };

    Ok(inertia::render("Settings", props! { ai }))
}

/// PUT /settings/ai/keys/{provider}
pub async fn save_key(
    Params(provider): Params<String>,
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<SaveKey>,
) -> laravel::Result<Json<KeyChangedPayload>> {
    let provider = provider_with_key(&provider)?;

    Ok(Json(providers::save_key(&mut user, provider, &input.key).await?))
}

/// DELETE /settings/ai/keys/{provider}
pub async fn remove_key(
    Params(provider): Params<String>,
    Authenticated(mut user): Authenticated<User>,
) -> laravel::Result<Json<KeyChangedPayload>> {
    let provider = provider_with_key(&provider)?;

    Ok(Json(providers::remove_key(&mut user, provider).await?))
}

/// PATCH /settings/ai
pub async fn choose_model(
    Authenticated(mut user): Authenticated<User>,
    Valid(input): Valid<ChooseModel>,
) -> laravel::Result<Json<DefaultModelPayload>> {
    let model = providers::set_default(&mut user, input.provider, &input.id).await?;

    Ok(Json(DefaultModelPayload { model }))
}

/// The three providers a key can be saved for; the local server has none, and any other name is a 404.
fn provider_with_key(name: &str) -> laravel::Result<Provider> {
    Provider::WITH_KEYS
        .into_iter()
        .find(|provider| provider.as_str() == name)
        .ok_or_else(|| laravel::abort(404))
}
