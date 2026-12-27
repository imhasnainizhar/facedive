//! Google Calendar, both ways (docs/architecture/slack-and-google.md).

pub mod calendar;
pub mod link;
pub mod notices;
pub mod oauth;
pub mod sync;

use laravel::http::client::PendingRequest;
use laravel::prelude::*;
use serde_json::Value;

use crate::config::integrations::Integrations;
use crate::outbound;

/// Why a call to Google did not do what it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// No answer, or "not now". The call may still have reached Google.
    Later,
    /// The access token was not accepted; a new one may be.
    Unauthorized,
    /// The person or Google withdrew our access.
    AccessLost,
    /// Google refused this one request.
    Refused(u16),
}

struct Reply {
    status: u16,
    body: Value,
}

/// An address at Google, or the same path on the stand-in server when this installation has one (local checks only).
fn address(host: &str, path: &str) -> String {
    let config = laravel::config();
    let stand_in = config.section::<Integrations>().google_stand_in();

    outbound::address(stand_in, host, path)
}

async fn call(request: PendingRequest) -> Result<Reply, Trouble> {
    let response = request.timeout(20.seconds()).await.map_err(|_| Trouble::Later)?;
    let reply = Reply {
        status: response.status().as_u16(),
        body: response.json().unwrap_or(Value::Null),
    };

    match reply.status {
        401 => Err(Trouble::Unauthorized),
        408 | 429 | 500..=599 => Err(Trouble::Later),
        403 if is_limit(&reply.body) => Err(Trouble::Later),
        _ => Ok(reply),
    }
}

/// A 403 also stands for "too many requests"; the reason tells the two apart.
fn is_limit(body: &Value) -> bool {
    body["error"]["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|error| error["reason"].as_str())
        .any(|reason| reason.ends_with("LimitExceeded") || reason == "quotaExceeded")
}
