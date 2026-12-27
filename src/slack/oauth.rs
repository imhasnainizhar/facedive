use laravel::prelude::*;

use super::{Trouble, address, call};
use crate::config::integrations::SlackApp;
use crate::connect_flow;
use crate::models::User;
use crate::outbound::client;

const PENDING: &str = "slack.connect";

pub use crate::connect_flow::{Answer, Refusal};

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

pub fn start(session: &Session, app: SlackApp<'_>, user: &User, callback: String) -> String {
    let params = [
        ("client_id", app.client_id),
        ("scope", "commands,chat:write"),
        ("redirect_uri", &callback),
    ];

    connect_flow::start(
        session,
        PENDING,
        user,
        &address("/oauth/v2/authorize"),
        &params,
        &callback,
    )
}

/// Turns what Slack sent back into access, once: the pending connection is gone afterwards, whatever the outcome.
pub async fn finish(session: &Session, app: SlackApp<'_>, user: &User, answer: Answer) -> Result<Grant, Refusal> {
    let (code, callback): (String, String) = connect_flow::take(session, PENDING, user, answer)?;

    let body = call(client().post(address("/api/oauth.v2.access")).form([
        ("client_id", app.client_id),
        ("client_secret", app.client_secret.expose()),
        ("code", &code),
        ("redirect_uri", &callback),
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

/// Whether Slack says that the token works no more. No answer says nothing.
pub async fn is_lost(token: &str) -> bool {
    let asked = call(client().post(address("/api/auth.test")).token(token)).await;

    matches!(asked, Err(Trouble::TokenLost))
}

/// Gives a workspace's token back to Slack. Without an answer, only the workspace can still remove the app.
pub async fn revoke(token: &str) {
    match call(client().get(address("/api/auth.revoke")).token(token)).await {
        // A token that is already dead is what we want.
        Ok(_) | Err(Trouble::TokenLost) => {}
        Err(_) => tracing::warn!("Slack did not confirm that access was given back"),
    }
}
