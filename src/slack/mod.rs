//! Tasks from Slack, and the day's plan sent there (docs/architecture/slack-and-google.md).

pub mod command;
pub mod link;
pub mod oauth;
pub mod plan;
pub mod signature;

use std::error::Error as StdError;
use std::sync::LazyLock;

use laravel::http::client::reqwest::{self, redirect::Policy};
use laravel::http::client::{Client, Error as HttpError, PendingRequest};
use laravel::prelude::*;
use laravel::slack::IntoMarkdown;
use serde_json::Value;

use crate::config::integrations::Integrations;

/// Follows no redirect: a token goes to Slack and nowhere else.
static CLIENT: LazyLock<Client> =
    LazyLock::new(|| Client::new().configure_transport(|transport| transport.redirect(Policy::none())));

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

    format!("{}{path}", stand_in.unwrap_or("https://slack.com"))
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

fn never_connected(error: &(dyn StdError + 'static)) -> bool {
    let mut cause = Some(error);
    while let Some(error) = cause {
        if error
            .downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_connect)
        {
            return true;
        }
        cause = error.source();
    }

    false
}

/// Text that Slack shows as it is: a title such as `<!channel>` calls nobody.
fn escape(text: &str) -> String {
    text.into_markdown().as_str().to_owned()
}
