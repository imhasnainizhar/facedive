//! Connect, refresh and revoke: Google's token for one person.

use laravel::prelude::*;
use laravel::str::{Uuid, random};
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{CLIENT, Reply, Trouble, address, call};
use crate::config::integrations::{GoogleApp, Integrations};
use crate::models::User;
use crate::runs::powers::http::encode;

const EVENTS_SCOPE: &str = "https://www.googleapis.com/auth/calendar.events";
const PENDING: &str = "google.connect";

/// A connection that was started and not finished, kept in the session of the person who started it.
#[derive(Serialize, Deserialize)]
struct Pending {
    user_id: Uuid,
    state: String,
    verifier: String,
    callback: String,
}

/// What Google sends back to `/google/callback`.
#[laravel::query]
pub struct Answer {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// Lasting access to one person's events.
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

/// Google's address to send the person to.
pub fn start(session: &Session, app: GoogleApp<'_>, user: &User, callback: String) -> String {
    let pending = Pending {
        user_id: user.id,
        state: random(40),
        verifier: random(64),
        callback,
    };
    let scope = format!("openid email {EVENTS_SCOPE}");
    let challenge = base64url(&Sha256::digest(pending.verifier.as_bytes()));
    // `offline` with `consent` makes Google give a refresh token every time, not only the first.
    let query = [
        ("client_id", app.client_id),
        ("redirect_uri", &pending.callback),
        ("response_type", "code"),
        ("scope", &scope),
        ("state", &pending.state),
        ("code_challenge", &challenge),
        ("code_challenge_method", "S256"),
        ("access_type", "offline"),
        ("prompt", "consent"),
    ]
    .map(|(name, value)| format!("{name}={}", encode(value)))
    .join("&");

    session.put(PENDING, &pending);

    format!(
        "{}?{query}",
        address("https://accounts.google.com", "/o/oauth2/v2/auth")
    )
}

/// Turns what Google sent back into access, once: the pending connection is gone afterwards, whatever the outcome.
pub async fn finish(session: &Session, app: GoogleApp<'_>, user: &User, answer: Answer) -> Result<Grant, Refusal> {
    let pending: Pending = session.pull(PENDING).ok_or(Refusal::Stale)?;
    if pending.user_id != user.id || answer.state.as_deref() != Some(&pending.state) {
        return Err(Refusal::Stale);
    }
    if answer.error.as_deref() == Some("access_denied") {
        return Err(Refusal::Cancelled);
    }
    let code = answer.code.ok_or(Refusal::Failed)?;

    let reply = token(&[
        ("grant_type", "authorization_code"),
        ("code", &code),
        ("redirect_uri", &pending.callback),
        ("client_id", app.client_id),
        ("client_secret", app.client_secret.expose()),
        ("code_verifier", &pending.verifier),
    ])
    .await
    .map_err(|_| Refusal::Failed)?;
    let body = &reply.body;
    let access = body["access_token"].as_str().ok_or(Refusal::Failed)?;

    let scopes = body["scope"].as_str().unwrap_or_default();
    if !scopes.split(' ').any(|scope| scope == EVENTS_SCOPE) {
        revoke(access).await;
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
    let answer = CLIENT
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
        CLIENT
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
    serde_json::from_slice(&from_base64url(id_token.split('.').nth(1)?)?).ok()
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url(bytes: &[u8]) -> String {
    bytes
        .chunks(3)
        .flat_map(|chunk| {
            let word = chunk
                .iter()
                .enumerate()
                .fold(0_u32, |word, (at, byte)| word | u32::from(*byte) << (16 - 8 * at));

            (0..=chunk.len()).map(move |at| char::from(ALPHABET[(word >> (18 - 6 * at) & 63) as usize]))
        })
        .collect()
}

fn from_base64url(text: &str) -> Option<Vec<u8>> {
    let sextets: Vec<u32> = text
        .bytes()
        .map(|byte| ALPHABET.iter().position(|known| *known == byte).map(|at| at as u32))
        .collect::<Option<_>>()?;

    Some(
        sextets
            .chunks(4)
            .flat_map(|chunk| {
                let word = chunk
                    .iter()
                    .enumerate()
                    .fold(0, |word, (at, sextet)| word | sextet << (18 - 6 * at));

                (1..chunk.len()).map(move |at| (word >> (24 - 8 * at) & 255) as u8)
            })
            .collect(),
    )
}
