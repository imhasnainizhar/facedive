//! Google's token for one person.

use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use laravel::prelude::*;
use laravel::str::random;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{Reply, Trouble, address, call, link};
use crate::config::integrations::{GoogleApp, Integrations};
use crate::connect_flow;
use crate::models::User;
use crate::outbound::client;

const EVENTS_SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";
const PENDING: &str = "google.connect";

pub use crate::connect_flow::Answer;

#[derive(Serialize, Deserialize)]
struct Kept {
    verifier: String,
    callback: String,
}

pub struct Grant {
    pub sub: String,
    pub email: String,
    pub access: String,
    pub refresh: String,
    pub expires_at: Timestamp,
}

pub struct FreshAccess {
    pub access: String,
    /// Only when Google replaced the old one.
    pub refresh: Option<String>,
    pub expires_at: Timestamp,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Cancelled,
    /// Opened twice, by someone else, or not started here.
    Stale,
    /// The person did not tick the box for their events.
    NoCalendar,
    Failed,
}

impl From<connect_flow::Refusal> for Refusal {
    fn from(refusal: connect_flow::Refusal) -> Self {
        match refusal {
            connect_flow::Refusal::Cancelled => Refusal::Cancelled,
            connect_flow::Refusal::Stale => Refusal::Stale,
            connect_flow::Refusal::Failed => Refusal::Failed,
        }
    }
}

pub fn start(session: &Session, app: GoogleApp<'_>, user: &User, callback: String) -> String {
    let kept = Kept {
        verifier: random(64),
        callback,
    };
    let scope = format!("openid email {EVENTS_SCOPE}");
    let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(kept.verifier.as_bytes()));
    // `offline` with `consent` makes Google give a refresh token every time, not only the first.
    let params = [
        ("client_id", app.client_id),
        ("redirect_uri", &kept.callback),
        ("response_type", "code"),
        ("scope", &scope),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("access_type", "offline"),
        ("prompt", "consent"),
    ];

    connect_flow::start(
        session,
        PENDING,
        user,
        &address("https://accounts.google.com", "/o/oauth2/v2/auth"),
        &params,
        &kept,
    )
}

/// Turns what Google sent back into access, once: the pending connection is gone afterwards, whatever the outcome.
pub async fn finish(session: &Session, app: GoogleApp<'_>, user: &User, answer: Answer) -> Result<Grant, Refusal> {
    let (code, kept): (String, Kept) = connect_flow::take(session, PENDING, user, answer)?;

    let reply = token(&[
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &kept.callback),
        ("client_id", app.client_id),
        ("client_secret", app.client_secret.expose()),
        ("code_verifier", &kept.verifier),
    ])
    .await
    .map_err(|_| Refusal::Failed)?;
    let body = &reply.body;
    let access = body["access_token"].as_str().ok_or(Refusal::Failed)?;

    let scopes = body["scope"].as_str().unwrap_or_default();
    if !scopes.split(' ').any(|scope| scope == EVENTS_SCOPE) {
        // Without knowing who it is, the token is kept: giving it back could end a connection that works.
        let claims = claims(body["id_token"].as_str().unwrap_or_default());
        if let Some(sub) = claims.as_ref().and_then(|claims| claims["sub"].as_str()) {
            link::give_back(sub, access).await.map_err(|_| Refusal::Failed)?;
        }
        return Err(Refusal::NoCalendar);
    }

    let claims = claims(body["id_token"].as_str().unwrap_or_default()).ok_or(Refusal::Failed)?;
    if claims["aud"] != app.client_id {
        return Err(Refusal::Failed);
    }

    let text = |value: &Value| value.as_str().map(str::to_owned).ok_or(Refusal::Failed);
    Ok(Grant {
        sub: text(&claims["sub"])?,
        email: text(&claims["email"])?,
        access: access.to_owned(),
        refresh: text(&body["refresh_token"])?,
        expires_at: expiry(body),
    })
}

pub async fn refresh(refresh_token: &str) -> Result<FreshAccess, Trouble> {
    let config = laravel::config();
    let integrations = config.section::<Integrations>();
    let app = integrations.google().ok_or(Trouble::Later)?;
    let reply = token(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", app.client_id),
        ("client_secret", app.client_secret.expose()),
    ])
    .await
    .map_err(|trouble| match trouble {
        // Here 401 is about this installation's own app, and must not cost anyone their connection.
        Trouble::Unauthorized => {
            tracing::error!("Google does not accept GOOGLE_CLIENT_ID and GOOGLE_CLIENT_SECRET");
            Trouble::Later
        }
        other => other,
    })?;

    match reply.body["access_token"].as_str() {
        Some(access) => Ok(FreshAccess {
            access: access.to_owned(),
            refresh: reply.body["refresh_token"].as_str().map(str::to_owned),
            expires_at: expiry(&reply.body),
        }),
        None if reply.body["error"] == "invalid_grant" => Err(Trouble::AccessLost),
        None => {
            tracing::error!(status = reply.status, error = %reply.body["error"], "Google refused to renew an access token");
            Err(Trouble::Later)
        }
    }
}

/// Gives access back to Google. Without an answer after three tries, only the person can still remove it there.
pub async fn revoke(token: &str) {
    let answer = client()
        .post(address("https://oauth2.googleapis.com", "/revoke"))
        .query([("token", token)])
        .redact_url()
        .retry(3, 500.milliseconds())
        .timeout(5.seconds())
        .await;

    // 400 means that the token was already dead, which is what we want.
    if let Err(error) = answer
        && error.response().is_none_or(|response| response.status() != 400)
    {
        tracing::warn!("Google did not confirm that access was given back");
    }
}

async fn token(form: &[(&str, &str)]) -> Result<Reply, Trouble> {
    call(
        client()
            .post(address("https://oauth2.googleapis.com", "/token"))
            .form(form),
    )
    .await
}

fn expiry(body: &Value) -> Timestamp {
    laravel::now().timestamp() + body["expires_in"].as_i64().unwrap_or(0).clamp(0, 86_400).seconds()
}

/// The claims of an id token that came straight from Google over TLS, which is what vouches for them.
fn claims(id_token: &str) -> Option<Value> {
    let claims = BASE64_URL_SAFE_NO_PAD.decode(id_token.split('.').nth(1)?).ok()?;

    serde_json::from_slice(&claims).ok()
}
