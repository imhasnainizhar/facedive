//! Keys, their check, the list of models and the provider object of a turn (BR-AGT-03, 04, 26 to 31). In self-host the
//! keys are the person's own; on the platform they are Facedive's, and only models with a known price are offered
//! (BR-PLN-11).
//!
//! A key is read only here, to ask a provider or to build the provider object of one turn; it is never logged,
//! cached, put in a cache key or sent to the browser. The 120 seconds of silence the contract allows a stream are not
//! a field of the provider object; they belong to the HTTP client's timeout in `app.rs`.

mod catalog;

use laravel::ai::ProviderTarget;
use laravel::cache;
use laravel::config::ai::{Anthropic, Gemini, OpenAi, OpenAiCompatible};
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::agent::refusal;
use crate::billing::prices;
use crate::config::facedive::Facedive;
use crate::http::payloads::{
    FailedProviderPayload, KeyChangedPayload, ModelPayload, ModelsPayload, ProviderStatePayload,
};
use crate::models::{AiChat, AiKey, Provider, Run, User};
use crate::runs::power;
use catalog::{AskError, ProviderModel};

/// The key this person's AI work uses at `provider`: Facedive's on the platform, else the one they saved.
pub async fn key_for(user_id: Uuid, provider: Provider) -> laravel::Result<Option<String>> {
    let config = laravel::config();
    let facedive = config.section::<Facedive>();
    if facedive.pays_for_ai() {
        return Ok(facedive.ai_key(provider).map(str::to_owned));
    }

    Ok(AiKey::of(user_id, provider)
        .await?
        .map(|key| key.secret.as_str().to_owned()))
}

/// Whether this installation lets people use the model. The platform needs a key of its own and a known price; in
/// self-host any name may be tried (BR-AGT-26).
pub fn offers(provider: Provider, model: &str) -> bool {
    let config = laravel::config();
    let facedive = config.section::<Facedive>();

    !facedive.pays_for_ai() || (facedive.ai_key(provider).is_some() && prices::has_price(provider, model))
}

/// The model the agent uses for a person who picked none: their own default, or on the platform, when they have none
/// that is offered, the best one Facedive offers.
pub fn default_model(user: &User) -> Option<ModelPayload> {
    let own = ModelPayload::default_of(user);
    if !pays_for_ai() {
        return own;
    }

    own.filter(|model| offers(model.provider, &model.id)).or_else(|| {
        offered()
            .into_iter()
            .flat_map(|provider| catalog::preferred(provider).map(move |model| (provider, model)))
            .find(|(provider, (id, _))| offers(*provider, id))
            .map(|(provider, (id, name))| ModelPayload {
                provider,
                id: id.to_owned(),
                name: name.to_owned(),
            })
    })
}

/// The model of the person's next work in `chat`: the chat's own while it is offered, else their default.
pub fn model_in(user: &User, chat: Option<&AiChat>) -> Option<ModelPayload> {
    chat.map(ModelPayload::from)
        .filter(|model| offers(model.provider, &model.id))
        .or_else(|| default_model(user))
}

/// The provider a turn talks to, built for this person only: the key their work uses for a hosted provider, or the
/// installation's local server for `Provider::Local`. 409 `no_key` when there is neither.
pub async fn provider_for(user: &User, provider: Provider) -> laravel::Result<ProviderTarget> {
    if provider == Provider::Local {
        return local_url()
            .map(|url| OpenAiCompatible::new(url).into())
            .ok_or_else(no_key);
    }

    let key = key_for(user.id, provider).await?.ok_or_else(no_key)?;
    let secret = key.as_str();

    Ok(match provider {
        Provider::Anthropic => Anthropic::with_api_key(secret).into(),
        Provider::Google => Gemini::with_api_key(secret).into(),
        _ => OpenAi::with_api_key(secret).into(),
    })
}

/// The models the keys and the local server offer, asked of the providers and cached for an hour. A provider
/// that cannot be asked is listed under `failed` and does not spoil the others.
pub async fn models(user: &User) -> laravel::Result<ModelsPayload> {
    let mut models = Vec::new();
    let mut failed = Vec::new();

    for provider in connected(user).await? {
        match listed(user, provider).await? {
            Ok(list) => models.extend(
                list.into_iter()
                    .filter(|model| offers(provider, &model.id))
                    .map(|model| ModelPayload {
                        provider,
                        id: model.id,
                        name: model.name,
                    }),
            ),
            Err(error) => failed.push(FailedProviderPayload {
                provider,
                message: failure_message(provider, error),
            }),
        }
    }

    Ok(ModelsPayload { models, failed })
}

/// Every provider the person can connect, with whether a key is saved and its last four characters. On the platform the
/// ones it offers: nothing of Facedive's own keys is shown.
pub async fn states(user: &User) -> laravel::Result<Vec<ProviderStatePayload>> {
    if pays_for_ai() {
        return Ok(offered()
            .into_iter()
            .map(|id| ProviderStatePayload {
                id,
                connected: true,
                last_four: None,
            })
            .collect());
    }

    let keys = AiKey::query().filter(AiKey::user_id.eq(user.id)).get().await?;

    Ok(Provider::WITH_KEYS
        .into_iter()
        .map(|provider| state_of(provider, keys.iter().find(|key| key.provider == provider)))
        .collect())
}

/// Checks the key with the provider and saves it only if it is accepted (BR-AGT-28). A first key chooses a default
/// model. 422 when refused or empty; 502 when the provider cannot be reached; 409 `key_in_use` when a working run needs
/// the old key, because the new one cannot see its session (BR-RUN-32).
pub async fn save_key(user: &mut User, provider: Provider, key: &str) -> laravel::Result<KeyChangedPayload> {
    let key = key.trim();
    if key.is_empty() {
        invalid!(key => "Enter a key.");
    }

    let list = match catalog::ask_hosted(provider, key).await {
        Ok(list) => list,
        Err(AskError::Refused) => invalid!(key => format!("{} did not accept this key.", provider.label())),
        Err(AskError::Unreachable) => return Err(not_reached(provider)),
    };
    for run in Run::live_with_key(user, provider).await? {
        // Without a session nothing was sent yet: the next step makes one with whatever key is saved.
        if run.session_id.is_none() {
            continue;
        }
        match power::sees_session(&run, key).await {
            Ok(true) => {}
            Ok(false) => {
                return Err(refusal::conflict(
                    "key_in_use",
                    format!(
                        "The run \"{}\" is using the key you have now, and the new key cannot see that run. Stop it or wait until it has ended, then replace the key.",
                        run.title
                    ),
                ));
            }
            Err(_) => return Err(not_reached(provider)),
        }
    }

    let last_four: String = key.chars().skip(key.chars().count().saturating_sub(4)).collect();
    let saved = AiKey::update_or_create(
        AiKey::user_id.eq(user.id) & AiKey::provider.eq(provider),
        create!(AiKey {
            secret: key.to_owned(),
            last_four,
            ..
        }),
    )
    .await?;

    // The list was asked with the new key, so it replaces whatever the old key had cached.
    cache::forget(&cache_key(user.id, provider)).await?;
    cache::put(&cache_key(user.id, provider), &list, 1.hour()).await?;

    if user.ai_model.is_none()
        && let Some(model) = catalog::default_of(provider, &list)
    {
        store_default(user, Some((provider, &model.id, &model.name))).await?;
    }

    Ok(KeyChangedPayload {
        provider: state_of(provider, Some(&saved)),
        model: ModelPayload::default_of(user),
    })
}

/// Removes the key. When it served the default model, the default moves to another connected provider or to none. 409
/// `key_in_use` while a run needs the key: without it nobody could follow that run or stop it (BR-RUN-32).
pub async fn remove_key(user: &mut User, provider: Provider) -> laravel::Result<KeyChangedPayload> {
    let default_goes = user.ai_provider == Some(provider);
    let next = if default_goes {
        default_elsewhere(user, provider).await?
    } else {
        None
    };

    db::transaction(async |_| {
        // Looked up as late as possible: a run can start while the other providers are asked for a default model.
        if let Some(run) = Run::live_with_key(user, provider).await?.first() {
            return Err(refusal::conflict(
                "key_in_use",
                format!(
                    "The run \"{}\" is using this key. Stop it or wait until it has ended, then remove the key.",
                    run.title
                ),
            ));
        }
        AiKey::query()
            .filter(AiKey::user_id.eq(user.id) & AiKey::provider.eq(provider))
            .delete()
            .await?;
        if default_goes {
            store_default(
                user,
                next.as_ref()
                    .map(|(provider, model)| (*provider, model.id.as_str(), model.name.as_str())),
            )
            .await?;
        }
        Ok(())
    })
    .await?;
    cache::forget(&cache_key(user.id, provider)).await?;

    Ok(KeyChangedPayload {
        provider: state_of(provider, None),
        model: ModelPayload::default_of(user),
    })
}

/// Sets the person's default model. 422 when the provider is not connected, or on the platform the model not offered.
pub async fn set_default(user: &mut User, provider: Provider, id: &str) -> laravel::Result<ModelPayload> {
    let id = id.trim();
    if id.is_empty() || id.chars().count() > 120 {
        invalid!(id => "Use between 1 and 120 characters.");
    }
    if !offers(provider, id) {
        invalid!(id => "Choose one of the models on the list.");
    }
    if !connected(user).await?.contains(&provider) {
        invalid!(provider => "Save a key for this provider first.");
    }

    // A name the provider does not list is allowed (BR-AGT-26); it is shown as typed.
    let name = match listed(user, provider).await? {
        Ok(list) => list.into_iter().find(|model| model.id == id).map(|model| model.name),
        Err(_) => None,
    }
    .unwrap_or_else(|| id.to_owned());
    store_default(user, Some((provider, id, &name))).await?;

    Ok(ModelPayload {
        provider,
        id: id.to_owned(),
        name,
    })
}

fn not_reached(provider: Provider) -> laravel::Error {
    laravel::abort_with(
        502,
        format!("{} could not be reached. Your key was not changed.", provider.label()),
    )
}

fn no_key() -> laravel::Error {
    refusal::conflict("no_key", "The agent needs an AI key. Add one in Settings > AI models.")
}

fn pays_for_ai() -> bool {
    laravel::config().section::<Facedive>().pays_for_ai()
}

/// The providers the platform offers: it has a key for each, and knows what its preferred models cost.
fn offered() -> Vec<Provider> {
    Provider::WITH_KEYS
        .into_iter()
        .filter(|provider| catalog::preferred(*provider).any(|(id, _)| offers(*provider, id)))
        .collect()
}

fn local_url() -> Option<String> {
    laravel::config().section::<Facedive>().local_url().map(str::to_owned)
}

/// The cache key is whose key it is and the provider, never the key.
fn cache_key(user_id: Uuid, provider: Provider) -> String {
    if pays_for_ai() {
        return format!("ai-models:facedive:{}", provider.as_str());
    }

    format!("ai-models:{user_id}:{}", provider.as_str())
}

fn state_of(provider: Provider, key: Option<&AiKey>) -> ProviderStatePayload {
    ProviderStatePayload {
        id: provider,
        connected: key.is_some(),
        last_four: key.map(|key| key.last_four.clone()),
    }
}

fn failure_message(provider: Provider, error: AskError) -> String {
    match (provider, error) {
        (Provider::Local, _) => "The local server did not answer.".to_owned(),
        (_, AskError::Refused) if !pays_for_ai() => format!(
            "{} refused your key. Replace it in Settings > AI models.",
            provider.label()
        ),
        _ => format!("{} did not answer. Try again in a moment.", provider.label()),
    }
}

/// The providers the person can use now: those with a saved key, then the local server. On the platform, the ones it
/// offers.
pub async fn connected(user: &User) -> laravel::Result<Vec<Provider>> {
    if pays_for_ai() {
        return Ok(offered());
    }

    let keys = AiKey::query().filter(AiKey::user_id.eq(user.id)).get().await?;
    let mut connected: Vec<Provider> = Provider::WITH_KEYS
        .into_iter()
        .filter(|provider| keys.iter().any(|key| key.provider == *provider))
        .collect();
    if local_url().is_some() {
        connected.push(Provider::Local);
    }

    Ok(connected)
}

/// The models of one provider, newest first, from the cache or from the provider.
async fn listed(user: &User, provider: Provider) -> laravel::Result<Result<Vec<ProviderModel>, AskError>> {
    let cache_key = cache_key(user.id, provider);
    if let Ok(Some(list)) = cache::get::<Vec<ProviderModel>>(&cache_key).await {
        return Ok(Ok(list));
    }

    let asked = if provider == Provider::Local {
        match local_url() {
            Some(url) => catalog::ask_local(&url).await,
            None => Err(AskError::Unreachable),
        }
    } else {
        match key_for(user.id, provider).await? {
            Some(key) => catalog::ask_hosted(provider, &key).await,
            None => Err(AskError::Unreachable),
        }
    };
    match &asked {
        Ok(list) => cache::put(&cache_key, list, 1.hour()).await?,
        Err(AskError::Refused) if pays_for_ai() => report_own_key(provider, "was refused"),
        Err(_) => {}
    }

    Ok(asked)
}

/// Tells whoever runs the platform about a key of Facedive's own that no longer works: the person can do nothing about it.
pub fn report_own_key(provider: Provider, problem: &str) {
    laravel::report(laravel::abort_with(
        500,
        format!("Facedive's own key for {} {problem}.", provider.label()),
    ));
}

/// The default model on another connected provider, or none: the first provider that can be asked and has a model.
async fn default_elsewhere(user: &User, leaving: Provider) -> laravel::Result<Option<(Provider, ProviderModel)>> {
    for provider in connected(user)
        .await?
        .into_iter()
        .filter(|provider| *provider != leaving)
    {
        if let Ok(list) = listed(user, provider).await?
            && let Some(model) = catalog::default_of(provider, &list)
        {
            return Ok(Some((provider, model.clone())));
        }
    }

    Ok(None)
}

/// Sets or clears the three columns of the default model together (the database refuses a partial one).
async fn store_default(user: &mut User, model: Option<(Provider, &str, &str)>) -> laravel::Result<()> {
    match model {
        Some((provider, id, name)) => {
            update!(user {
                ai_provider: Some(provider),
                ai_model: Some(id.to_owned()),
                ai_model_name: Some(name.to_owned()),
            })
            .await?;
        }
        None => {
            update!(user {
                ai_provider: None::<Provider>,
                ai_model: None::<String>,
                ai_model_name: None::<String>,
            })
            .await?;
        }
    }

    Ok(())
}
