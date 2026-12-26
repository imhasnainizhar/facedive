//! Keys, their check, the list of models and the provider object of a turn (BR-AGT-03, 04, 26 to 31).

// Remove when the bodies below are built: until then their arguments are unused.
#![allow(unused_variables)]

use laravel::ai::ProviderTarget;

use crate::agent::not_built;
use crate::http::payloads::{KeyChangedPayload, ModelPayload, ModelsPayload, ProviderStatePayload};
use crate::models::{Provider, User};

/// The provider a turn talks to, built for this person only: their own key for a hosted provider, or the
/// installation's local server for `Provider::Local`. 409 `no_key` when there is neither.
pub async fn provider_for(user: &User, provider: Provider) -> laravel::Result<ProviderTarget> {
    not_built("provider_for")
}

/// The models the person's keys and the local server offer, asked of the providers and cached for an hour. A provider
/// that cannot be asked is listed under `failed` and does not spoil the others.
pub async fn models(user: &User) -> laravel::Result<ModelsPayload> {
    not_built("models")
}

/// Every provider the person can connect, with whether a key is saved and its last four characters.
pub async fn states(user: &User) -> laravel::Result<Vec<ProviderStatePayload>> {
    not_built("states")
}

/// Checks the key with the provider and saves it only if it is accepted (BR-AGT-28). A first key chooses a default
/// model. 422 when refused or empty; 502 when the provider cannot be reached.
pub async fn save_key(user: &mut User, provider: Provider, key: &str) -> laravel::Result<KeyChangedPayload> {
    not_built("save_key")
}

/// Removes the key. When it served the default model, the default moves to another connected provider or to none.
pub async fn remove_key(user: &mut User, provider: Provider) -> laravel::Result<KeyChangedPayload> {
    not_built("remove_key")
}

/// Sets the person's default model. 422 when the provider is not connected.
pub async fn set_default(user: &mut User, provider: Provider, id: &str) -> laravel::Result<ModelPayload> {
    not_built("set_default")
}
