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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// No answer, or "not now". The call may still have reached Google.
    Later,
    /// The access token was not accepted; a new one may be.
    Unauthorized,
    AccessLost,
    /// The API is not enabled for this installation's Google app.
    Unavailable,
    Refused(u16),
}

struct Reply {
    status: u16,
    body: Value,
}

/// `path` at `host`, or on the stand-in server when this installation has one (local checks only).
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
        403 => forbidden(reply),
        _ => Ok(reply),
    }
}

/// A 403 stands for several things; the reason tells them apart, and one we do not know ends no connection.
fn forbidden(reply: Reply) -> Result<Reply, Trouble> {
    let error = &reply.body["error"];
    let reasons = [&error["errors"], &error["details"]]
        .into_iter()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|error| error["reason"].as_str());

    for reason in reasons {
        match reason {
            "quotaExceeded" => return Err(Trouble::Later),
            limit if limit.ends_with("LimitExceeded") => return Err(Trouble::Later),
            "accessNotConfigured" | "SERVICE_DISABLED" => return Err(Trouble::Unavailable),
            "insufficientPermissions" | "ACCESS_TOKEN_SCOPE_INSUFFICIENT" => return Err(Trouble::AccessLost),
            _ => {}
        }
    }

    Ok(reply)
}
