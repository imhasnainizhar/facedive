//! The round trip that connects a person to another company: send them there with a `state`, and take what comes back
//! once, only for the person who started it. Each company exchanges the code itself.

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use laravel::cache;
use laravel::prelude::*;
use laravel::str::random;
use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::models::User;
use crate::outbound::encode;

/// What the company sends back to our callback.
#[laravel::query]
pub struct Answer {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Cancelled,
    /// Opened twice, by someone else, or not started here.
    Stale,
    Failed,
}

/// The address to send the person to: `base` with `params` and a new `state`. `take` answers with `kept`.
///
/// What is kept waits in the cache, not in the session: a request running beside this one saves the session too.
pub async fn start(
    company: &str,
    user: &User,
    base: &str,
    params: &[(&str, &str)],
    kept: impl Serialize,
) -> laravel::Result<String> {
    let state = random(40);
    let query = params
        .iter()
        .copied()
        .chain([("state", state.as_str())])
        .map(|(name, value)| format!("{name}={}", encode(value)))
        .collect::<Vec<_>>()
        .join("&");

    cache::put(&waiting(company, user, &state), &kept, 10.minutes()).await?;

    Ok(format!("{base}?{query}"))
}

/// The code that came back, once: the pending connection is gone afterwards, whatever the outcome.
pub async fn take<T: DeserializeOwned>(company: &str, user: &User, answer: Answer) -> Result<(String, T), Refusal> {
    let state = answer.state.ok_or(Refusal::Stale)?;
    let kept: T = pull(&waiting(company, user, &state))
        .await
        .map_err(|error| {
            tracing::error!(%error, "A started connection could not be read from the cache");
            Refusal::Failed
        })?
        .ok_or(Refusal::Stale)?;
    if answer.error.as_deref() == Some("access_denied") {
        return Err(Refusal::Cancelled);
    }
    let code = answer.code.ok_or(Refusal::Failed)?;

    Ok((code, kept))
}

/// Unlike `cache::pull`, gives the value to only one of two requests at once: the one that removed it.
async fn pull<T: DeserializeOwned>(key: &str) -> laravel::Result<Option<T>> {
    let value = cache::get(key).await?;

    Ok(if cache::forget(key).await? { value } else { None })
}

/// The `state` is hashed, so the cache's keys and logs never hold one.
fn waiting(company: &str, user: &User, state: &str) -> String {
    let state = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(state.as_bytes()));

    format!("{company}:{}:{state}", user.id)
}
