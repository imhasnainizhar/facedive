use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// Where a model comes from. `Local` is the installation's own server (BR-AGT-31): it has no key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Anthropic,
    Openai,
    Google,
    Local,
}

impl Provider {
    /// The providers a person can save a key for.
    pub const WITH_KEYS: [Provider; 3] = [Provider::Anthropic, Provider::Openai, Provider::Google];

    /// The name in URLs and cache keys, and in JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::Openai => "openai",
            Provider::Google => "google",
            Provider::Local => "local",
        }
    }

    /// The name a person reads.
    pub fn label(self) -> &'static str {
        match self {
            Provider::Anthropic => "Anthropic",
            Provider::Openai => "OpenAI",
            Provider::Google => "Google",
            Provider::Local => "The local server",
        }
    }
}

/// A person's own key for one provider. The secret is stored encrypted with the app key and never serialised
/// (BR-AGT-29); the browser sees `last_four` only (BR-AGT-04).
#[model]
pub struct AiKey {
    pub id: Uuid,
    pub user_id: Uuid,
    pub provider: Provider,
    #[serde(skip)]
    pub secret: Encrypted<String>,
    pub last_four: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl AiKey {
    /// The key `user_id` saved for `provider`, if any.
    pub async fn of(user_id: Uuid, provider: Provider) -> laravel::Result<Option<AiKey>> {
        AiKey::query()
            .filter(AiKey::user_id.eq(user_id) & AiKey::provider.eq(provider))
            .first()
            .await
    }
}
