//! What the three adapters share: sending a request, reading its answer and what each failure means for a run. The
//! provider's answer is untrusted.

use std::error::Error as StdError;
use std::io::ErrorKind;
use std::sync::LazyLock;

use laravel::http::client::reqwest::redirect::Policy;
use laravel::http::client::{Client, Error as HttpError, PendingRequest};
use laravel::prelude::*;
use serde_json::Value;

use crate::models::Run;
use crate::runs::power::Trouble;
use crate::runs::reason::Reason;

/// How many pages of a list an adapter reads before it gives up looking.
pub const MAX_PAGES: usize = 20;

/// Follows no redirect: a key goes to its provider and nowhere else, and a redirected call answers `Unknown`.
static CLIENT: LazyLock<Client> =
    LazyLock::new(|| Client::new().configure_transport(|transport| transport.redirect(Policy::none())));

pub fn get(url: String) -> PendingRequest {
    CLIENT.get(url)
}

pub fn post(url: String) -> PendingRequest {
    CLIENT.post(url)
}

/// What a call came back with. `body` is `Null` when the answer was not JSON.
pub struct Reply {
    pub status: u16,
    pub body: Value,
}

/// What a failed answer means, which depends on the call.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// The call that names the model: a 404 means the model is gone.
    Model,
    /// The call that fires a routine, which cannot be asked about later: a 5xx is not a certain "no".
    Routine,
    /// The call that hands over the work: a 5xx may have been acted on, and a 409 can mean that the first request with
    /// the same key is still at work, so neither is a certain "no".
    Send,
}

/// Sends `request` with the time limit of 15 seconds. A failure to get an answer is `Later` only when nothing can
/// have left; a timeout or a dropped connection may have reached the provider, so it is `Unknown`.
pub async fn call(request: PendingRequest) -> Result<Reply, Trouble> {
    match request.timeout(15.seconds()).await {
        Ok(response) => Ok(Reply {
            status: response.status().as_u16(),
            body: response.json().unwrap_or(Value::Null),
        }),
        Err(HttpError::Connection(error)) if !error.is_timeout() && never_left(&error) => Err(Trouble::Later),
        Err(HttpError::Connection(_)) => Err(Trouble::Unknown),
        Err(_) => Err(Trouble::No(Reason::Other)),
    }
}

/// Whether the connection was refused or the host not found, so the request cannot have reached the provider.
pub(crate) fn never_left(error: &(dyn StdError + 'static)) -> bool {
    let mut cause = Some(error);
    while let Some(error) = cause {
        let refused = error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == ErrorKind::ConnectionRefused);
        if refused || error.to_string().starts_with("dns error") {
            return true;
        }
        cause = error.source();
    }

    false
}

impl Reply {
    /// The body of a 2xx answer, or what the failure means.
    pub fn into_body(self, kind: Kind) -> Result<Value, Trouble> {
        if (200..300).contains(&self.status) {
            Ok(self.body)
        } else {
            Err(trouble_of(self.status, &self.body, kind))
        }
    }
}

fn trouble_of(status: u16, body: &Value, kind: Kind) -> Trouble {
    match status {
        400 | 402 | 429 if is_out_of_credit(status, body) => Trouble::No(Reason::NoCredit),
        // Paused or refused for another reason: the answer names no code that tells the two apart.
        400 if kind == Kind::Routine => Trouble::No(Reason::RoutineRefused),
        401 | 403 => Trouble::No(Reason::KeyRefused),
        402 => Trouble::No(Reason::NoCredit),
        404 if kind == Kind::Model => Trouble::No(Reason::ModelGone),
        404 if kind == Kind::Routine => Trouble::No(Reason::NoRoutine),
        429 => Trouble::Later,
        408 | 409 | 500..=599 if matches!(kind, Kind::Routine | Kind::Send) => Trouble::Unknown,
        500..=599 => Trouble::Later,
        400..=499 => Trouble::No(Reason::Other),
        _ => Trouble::Unknown,
    }
}

/// Read from the provider's code: words such as "billing" also stand in the message of a passing rate limit.
fn is_out_of_credit(status: u16, body: &Value) -> bool {
    let error = &body["error"];
    let coded = [&error["code"], &error["type"]]
        .into_iter()
        .filter_map(Value::as_str)
        .any(is_credit_code);
    // Anthropic sends this one as a plain bad request, with no code of its own.
    let worded = status == 400
        && error["message"]
            .as_str()
            .is_some_and(|message| message.starts_with("Your credit balance is too low"));

    coded || worded
}

/// Whether a provider's error code says that the account cannot pay for more.
pub fn is_credit_code(code: &str) -> bool {
    matches!(
        code,
        "insufficient_quota"
            | "billing_error"
            | "usage_limit_exceeded"
            | "project_spend_limit_exceeded"
            | "organization_spend_limit_exceeded"
            | "organization_usage_limit_exceeded"
            | "billing_not_active"
            | "credit_balance_exhausted"
    )
}

/// `value` as one value of a query string.
pub fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// An id a provider gave, if it is safe to put in a path.
pub fn safe_id(id: &Value) -> Result<String, Trouble> {
    match id.as_str() {
        Some(id)
            if !id.is_empty()
                && id.len() <= 200
                && id.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) =>
        {
            Ok(id.to_owned())
        }
        _ => Err(Trouble::Unknown),
    }
}

/// The session of a run that has one.
pub fn session_of(run: &Run) -> Result<&str, Trouble> {
    run.session_id.as_deref().ok_or(Trouble::No(Reason::Other))
}

/// What the run may spend. Every run through a key has a limit (BR-RUN-30).
pub fn limit_of(run: &Run) -> Result<i32, Trouble> {
    run.spend_limit_cents.ok_or(Trouble::No(Reason::Other))
}

/// A cost the provider gave in cents, kept inside what a row holds.
pub fn cents(value: i64) -> i32 {
    value.clamp(0, i64::from(i32::MAX)) as i32
}
