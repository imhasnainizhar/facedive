//! The round trip that connects a person to another company: send them there with a `state`, and take what comes back
//! once, only for the person who started it. Each company exchanges the code itself.

use laravel::prelude::*;
use laravel::str::{Uuid, random};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::models::User;
use crate::outbound::encode;

/// A connection that was started and not finished, kept in the session of the person who started it.
#[derive(Serialize, Deserialize)]
struct Pending<T> {
    user_id: Uuid,
    state: String,
    kept: T,
}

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
pub fn start(
    session: &Session,
    key: &str,
    user: &User,
    base: &str,
    params: &[(&str, &str)],
    kept: impl Serialize,
) -> String {
    let pending = Pending {
        user_id: user.id,
        state: random(40),
        kept,
    };
    let query = params
        .iter()
        .copied()
        .chain([("state", pending.state.as_str())])
        .map(|(name, value)| format!("{name}={}", encode(value)))
        .collect::<Vec<_>>()
        .join("&");

    session.put(key, &pending);

    format!("{base}?{query}")
}

/// The code that came back, once: the pending connection is gone afterwards, whatever the outcome.
pub fn take<T: DeserializeOwned>(
    session: &Session,
    key: &str,
    user: &User,
    answer: Answer,
) -> Result<(String, T), Refusal> {
    let pending: Pending<T> = session.pull(key).ok_or(Refusal::Stale)?;
    if pending.user_id != user.id || answer.state.as_deref() != Some(&pending.state) {
        return Err(Refusal::Stale);
    }
    if answer.error.as_deref() == Some("access_denied") {
        return Err(Refusal::Cancelled);
    }
    let code = answer.code.ok_or(Refusal::Failed)?;

    Ok((code, pending.kept))
}
