//! Connecting a Slack workspace and person, and giving access back.

use laravel::prelude::*;
use laravel::str::{Uuid, random};
use serde::{Deserialize, Serialize};

use super::{CLIENT, Trouble, address, call};
use crate::config::integrations::SlackApp;
use crate::models::User;
use crate::runs::powers::http::encode;

const PENDING: &str = "slack.connect";

/// A connection that was started and not finished, kept in the session of the person who started it.
#[derive(Serialize, Deserialize)]
struct Pending {
    user_id: Uuid,
    state: String,
    callback: String,
}

/// What Slack sends back to `/slack/callback`.
#[laravel::query]
pub struct Answer {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// A workspace's bot token, and the Slack person that Slack itself names.
pub struct Grant {
    pub team_id: String,
    pub team_name: String,
    pub bot_user_id: String,
    pub token: String,
    pub slack_user_id: String,
    /// The token would expire: the Slack app has token rotation on.
    pub rotates: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Cancelled,
    /// Opened twice, by someone else, or not started here.
    Stale,
    Failed,
}

/// Slack's address to send the person to.
pub fn start(session: &Session, app: SlackApp<'_>, user: &User, callback: String) -> String {
    let pending = Pending {
        user_id: user.id,
        state: random(40),
        callback,
    };
    let query = [
        ("client_id", app.client_id),
        ("scope", "commands,chat:write"),
        ("redirect_uri", &pending.callback),
        ("state", &pending.state),
    ]
    .map(|(name, value)| format!("{name}={}", encode(value)))
    .join("&");

    session.put(PENDING, &pending);

    format!("{}?{query}", address("/oauth/v2/authorize"))
}

/// Turns what Slack sent back into access, once: the pending connection is gone afterwards, whatever the outcome.
pub async fn finish(session: &Session, app: SlackApp<'_>, user: &User, answer: Answer) -> Result<Grant, Refusal> {
    let pending: Pending = session.pull(PENDING).ok_or(Refusal::Stale)?;
    if pending.user_id != user.id || answer.state.as_deref() != Some(&pending.state) {
        return Err(Refusal::Stale);
    }
    if answer.error.as_deref() == Some("access_denied") {
        return Err(Refusal::Cancelled);
    }
    let code = answer.code.ok_or(Refusal::Failed)?;

    let body = call(CLIENT.post(address("/api/oauth.v2.access")).form([
        ("client_id", app.client_id),
        ("client_secret", app.client_secret.expose()),
        ("code", &code),
        ("redirect_uri", &pending.callback),
    ]))
    .await
    .map_err(|_| Refusal::Failed)?;

    let text = |pointer: &str| {
        body.pointer(pointer)
            .and_then(|value| value.as_str())
            .map(str::to_owned)
            .ok_or(Refusal::Failed)
    };
    Ok(Grant {
        team_id: text("/team/id")?,
        team_name: text("/team/name")?,
        bot_user_id: text("/bot_user_id")?,
        token: text("/access_token")?,
        slack_user_id: text("/authed_user/id")?,
        rotates: !body["refresh_token"].is_null() || !body["expires_in"].is_null(),
    })
}

/// Gives a workspace's token back to Slack. Without an answer, only the workspace can still remove the app.
pub async fn revoke(token: &str) {
    match call(CLIENT.get(address("/api/auth.revoke")).token(token)).await {
        // A token that is already dead is what we want.
        Ok(_) | Err(Trouble::TokenLost) => {}
        Err(_) => tracing::warn!("Slack did not confirm that access was given back"),
    }
}
