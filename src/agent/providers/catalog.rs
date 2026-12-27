//! Asking a provider for its models, reading the answer, and choosing a default among them (BR-AGT-26).

use laravel::http::client::{self, PendingRequest};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::Provider;

/// One model a provider offers. `created` sorts as text: an RFC 3339 date, or a zero-padded Unix time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModel {
    pub id: String,
    pub name: String,
    pub created: Option<String>,
}

/// Why a provider gave no list. A refusal means the key is bad; anything else means the provider is not answering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskError {
    Refused,
    Unreachable,
}

/// Parts of a model's name that mark one that cannot chat. Unknown new names stay in the list.
const NOT_FOR_CHAT: [&str; 13] = [
    "embedding",
    "whisper",
    "tts",
    "dall-e",
    "sora",
    "audio",
    "image",
    "moderation",
    "realtime",
    "transcribe",
    "transcription",
    "search",
    "instruct",
];

/// The first of these the key can use is the default, in this order (docs/architecture/agent.md, "Decisions"). Ids, and
/// the names their providers give them.
const PREFERRED: [(Provider, &[(&str, &str)]); 3] = [
    (
        Provider::Anthropic,
        &[
            ("claude-opus-5-6", "Claude Opus 5.6"),
            ("claude-opus-5-5", "Claude Opus 5.5"),
            ("claude-sonnet-5-6", "Claude Sonnet 5.6"),
        ],
    ),
    (
        Provider::Openai,
        &[("gpt-6.2-sol", "gpt-6.2-sol"), ("gpt-6-luna", "gpt-6-luna")],
    ),
    (Provider::Google, &[("gemini-4-hydrogen", "Gemini 4 Hydrogen")]),
];

/// The models `key` can use at a hosted provider.
pub async fn ask_hosted(provider: Provider, key: &str) -> Result<Vec<ProviderModel>, AskError> {
    let request = match provider {
        Provider::Anthropic => client::get("https://api.anthropic.com/v1/models?limit=1000")
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01"),
        Provider::Google => client::get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000")
            .header("x-goog-api-key", key),
        _ => client::get("https://api.openai.com/v1/models").token(key),
    };

    ask(provider, request).await
}

/// The models of the installation's own server. It needs no key.
pub async fn ask_local(base_url: &str) -> Result<Vec<ProviderModel>, AskError> {
    ask(Provider::Local, client::get(format!("{base_url}/models"))).await
}

async fn ask(provider: Provider, request: PendingRequest) -> Result<Vec<ProviderModel>, AskError> {
    let response = request.timeout(15.seconds()).await.map_err(|_| AskError::Unreachable)?;

    // Google answers a bad key with 400.
    match response.status() {
        status if status == 401 || status == 403 => return Err(AskError::Refused),
        status if status == 400 && provider == Provider::Google => return Err(AskError::Refused),
        _ if !response.successful() => return Err(AskError::Unreachable),
        _ => {}
    }

    let body: Value = response.json().map_err(|_| AskError::Unreachable)?;
    let mut listed = read(provider, &body);
    // Stable: models without a date keep the order the provider gave them, after the dated ones.
    listed.sort_by(|a, b| b.created.cmp(&a.created));

    Ok(listed)
}

fn read(provider: Provider, body: &Value) -> Vec<ProviderModel> {
    let text = |entry: &Value, field: &str| entry[field].as_str().map(str::to_owned);

    match provider {
        Provider::Anthropic => entries(body, "data")
            .filter_map(|entry| {
                let id = text(entry, "id")?;
                Some(ProviderModel {
                    name: text(entry, "display_name").unwrap_or_else(|| id.clone()),
                    created: text(entry, "created_at"),
                    id,
                })
            })
            .collect(),
        Provider::Google => entries(body, "models")
            .filter(|entry| {
                entry["supportedGenerationMethods"]
                    .as_array()
                    .is_some_and(|methods| methods.iter().any(|method| method == "generateContent"))
            })
            .filter_map(|entry| {
                let id = text(entry, "name")?.trim_start_matches("models/").to_owned();
                Some(ProviderModel {
                    name: text(entry, "displayName").unwrap_or_else(|| id.clone()),
                    created: None,
                    id,
                })
            })
            .collect(),
        Provider::Openai | Provider::Local => entries(body, "data")
            .filter_map(|entry| {
                let id = text(entry, "id")?;
                can_chat(&id).then(|| ProviderModel {
                    name: id.clone(),
                    created: entry["created"].as_i64().map(|seconds| format!("{seconds:020}")),
                    id,
                })
            })
            .collect(),
    }
}

fn entries<'a>(body: &'a Value, field: &str) -> impl Iterator<Item = &'a Value> {
    body[field].as_array().into_iter().flatten()
}

fn can_chat(id: &str) -> bool {
    let id = id.to_lowercase();
    !NOT_FOR_CHAT.iter().any(|part| id.contains(part))
}

/// The model to start with among `listed` (newest first): the first preferred one, else the newest.
pub fn default_of(provider: Provider, listed: &[ProviderModel]) -> Option<&ProviderModel> {
    preferred(provider)
        .find_map(|(id, _)| listed.iter().find(|model| model.id == id))
        .or_else(|| listed.first())
}

/// The preferred models of `provider`, best first, as id and name.
pub fn preferred(provider: Provider) -> impl Iterator<Item = (&'static str, &'static str)> {
    PREFERRED
        .iter()
        .filter(move |(of, _)| *of == provider)
        .flat_map(|(_, models)| models.iter().copied())
}
