//! What calls to other companies share: the client, their addresses and whether a failed request left this server.
//! What a failure means stays with each caller.

use std::error::Error as StdError;
use std::io::ErrorKind;
use std::sync::LazyLock;

use laravel::http::client::Client;
use laravel::http::client::reqwest::{self, redirect::Policy};

static CLIENT: LazyLock<Client> =
    LazyLock::new(|| Client::new().configure_transport(|transport| transport.redirect(Policy::none())));

/// Follows no redirect: a key or a token goes to the company it was made for and nowhere else.
pub fn client() -> &'static Client {
    &CLIENT
}

/// `path` at `host`, or at the stand-in server when this installation has one (local checks only).
pub fn address(stand_in: Option<&str>, host: &str, path: &str) -> String {
    format!("{}{path}", stand_in.unwrap_or(host).trim_end_matches('/'))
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

/// Only a refused connection or an unknown host: a run is started again only when nothing else could have happened.
pub fn never_left(error: &(dyn StdError + 'static)) -> bool {
    causes(error).any(|cause| {
        let refused = cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == ErrorKind::ConnectionRefused);

        refused || cause.to_string().starts_with("dns error")
    })
}

/// Any failure while connecting, a time-out too: no Slack message was posted over a connection that never opened.
pub fn never_connected(error: &(dyn StdError + 'static)) -> bool {
    causes(error).any(|cause| {
        cause
            .downcast_ref::<reqwest::Error>()
            .is_some_and(reqwest::Error::is_connect)
    })
}

fn causes<'a>(error: &'a (dyn StdError + 'static)) -> impl Iterator<Item = &'a (dyn StdError + 'static)> {
    std::iter::successors(Some(error), |&cause| cause.source())
}
