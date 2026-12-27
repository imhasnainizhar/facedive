//! Tasks from Slack, and the day's plan sent there (docs/architecture/slack-and-google.md).

pub mod command;
pub mod link;
pub mod oauth;
pub mod plan;
pub mod signature;

use laravel::http::client::{Error as HttpError, PendingRequest};
use laravel::prelude::*;
use laravel::slack::IntoMarkdown;
use serde_json::Value;

use crate::config::integrations::Integrations;
use crate::outbound::{self, never_connected};

/// Why a call to Slack did not do what it was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Certainly not done: try again later.
    Later,
    /// Cannot tell whether it was done.
    Unknown,
    /// Slack no longer accepts the workspace's token.
    TokenLost,
    /// Slack refused this one request.
    Refused,
}

/// An address at Slack, or the same path on the stand-in server when this installation has one (local checks only).
fn address(path: &str) -> String {
    let config = laravel::config();
    let stand_in = config.section::<Integrations>().slack_stand_in();

    outbound::address(stand_in, "https://slack.com", path)
}

/// Slack answers a refusal with 200 and `ok: false`.
async fn call(request: PendingRequest) -> Result<Value, Trouble> {
    let response = match request.timeout(10.seconds()).await {
        Ok(response) => response,
        Err(HttpError::Connection(error)) if never_connected(&error) => return Err(Trouble::Later),
        Err(_) => return Err(Trouble::Unknown),
    };
    if response.status() == 429 {
        return Err(Trouble::Later);
    }

    let body: Value = response.json().unwrap_or(Value::Null);
    if body["ok"] == true {
        return Ok(body);
    }

    match body["error"].as_str() {
        None | Some("internal_error" | "fatal_error" | "request_timeout" | "service_unavailable") => {
            Err(Trouble::Unknown)
        }
        Some("ratelimited" | "rate_limited") => Err(Trouble::Later),
        Some("invalid_auth" | "not_authed" | "account_inactive" | "token_revoked" | "token_expired") => {
            Err(Trouble::TokenLost)
        }
        Some(error) => {
            tracing::warn!(error, "Slack refused a request");
            Err(Trouble::Refused)
        }
    }
}

/// Text that Slack shows as it is: a title such as `<!channel>` calls nobody.
fn escape(text: &str) -> String {
    text.into_markdown().as_str().to_owned()
}
