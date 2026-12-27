//! Who is asking: registration, client metadata documents and the addresses an answer may go to
//! (docs/architecture/connector.md, "Decisions").

use laravel::http::client;
use laravel::http::client::reqwest::{Url, redirect};
use laravel::model::create;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;
use laravel::{db, str, task};
use serde::Deserialize;
use serde_json::json;

use crate::models::{ClientKind, ConnectClient};

/// Metadata documents are fetched only from these sites; any other app registers.
pub const DOCUMENT_HOSTS: [&str; 2] = ["claude.ai", "chatgpt.com"];

/// Where a metadata document may send the answer, besides the person's own computer. We vouch for the app it names, so
/// it must not name a stranger's site.
const ANSWER_HOSTS: [&str; 3] = ["claude.ai", "claude.com", "chatgpt.com"];

const DOCUMENT_BYTES: usize = 64 * 1024;
const DOCUMENT_SECONDS: i64 = 5;
const DOCUMENT_HOURS: i64 = 24;

/// How long an app that never led to a connection is kept.
const UNUSED_DAYS: i64 = 7;

const NAME_CHARS: usize = 80;
const ADDRESS_BYTES: usize = 2000;
const MOST_ADDRESSES: usize = 10;
const ALL_ADDRESSES_BYTES: usize = 4 * 1024;

/// The fields of a registration request that we use; others are ignored. Public clients only.
#[derive(Debug, Deserialize)]
pub struct Registration {
    pub client_name: Option<String>,
    #[serde(default)]
    pub redirect_uris: Vec<String>,
}

/// A registration that `Registration::check` let through.
pub struct ValidRegistration {
    name: String,
    redirect_uris: Vec<String>,
}

impl Registration {
    /// What is wrong with the return addresses, or the registration to store: each must be https, or http on
    /// localhost, 127.0.0.1 or [::1].
    pub fn check(self) -> Result<ValidRegistration, &'static str> {
        let Some(first) = self.redirect_uris.first() else {
            return Err("Give at least one redirect_uri.");
        };
        if self.redirect_uris.len() > MOST_ADDRESSES {
            return Err("Give at most 10 redirect_uris.");
        }
        if self.redirect_uris.iter().map(String::len).sum::<usize>() > ALL_ADDRESSES_BYTES {
            return Err("Give at most 4 KB of redirect_uris.");
        }
        if !self.redirect_uris.iter().all(|uri| return_address(uri).is_some()) {
            return Err("A redirect_uri must be https, or http on localhost, 127.0.0.1 or [::1], without a fragment.");
        }

        Ok(ValidRegistration {
            name: name_or_host(self.client_name.as_deref().unwrap_or_default(), first),
            redirect_uris: self.redirect_uris,
        })
    }
}

#[derive(Deserialize)]
struct Document {
    client_id: String,
    client_name: String,
    redirect_uris: Vec<String>,
}

/// Stores a client that registers itself.
pub async fn register(input: ValidRegistration) -> laravel::Result<ConnectClient> {
    create!(ConnectClient {
        client_id: str::random(32),
        name: input.name,
        redirect_uris: json!(input.redirect_uris),
        kind: ClientKind::Registered,
    })
    .await
}

/// The client behind a `client_id`: one we stored, or the document at that address when it is on a `DOCUMENT_HOSTS`
/// site. `None` when it is unknown or the document is unusable.
pub async fn find(client_id: &str) -> laravel::Result<Option<ConnectClient>> {
    let stored = stored(client_id).await?;
    let fetched_after = laravel::now().minus(DOCUMENT_HOURS.hours()).timestamp();

    if let Some(client) = stored
        && client.fetched_at.is_none_or(|fetched_at| fetched_at > fetched_after)
    {
        return Ok(Some(client));
    }

    if !is_document_address(client_id) {
        return Ok(None);
    }
    let Some(document) = fetch(client_id).await else {
        return Ok(None);
    };

    // An app may list addresses we never answer to, such as a phone app's own scheme. The others still work.
    let redirect_uris: Vec<_> = document
        .redirect_uris
        .into_iter()
        .filter(|uri| return_address(uri).is_some_and(|address| may_answer_for_document(&address)))
        .collect();
    let Some(first) = redirect_uris.first() else {
        return Ok(None);
    };

    ConnectClient::update_or_create(
        ConnectClient::client_id.eq(client_id),
        create!(ConnectClient {
            name: name_or_host(&document.client_name, first),
            redirect_uris: json!(redirect_uris),
            kind: ClientKind::Document,
            fetched_at: Some(laravel::now().timestamp()),
            ..
        }),
    )
    .await
    .map(Some)
}

/// The client as we know it, without fetching anything.
pub async fn stored(client_id: &str) -> laravel::Result<Option<ConnectClient>> {
    // The database cannot hold a zero byte, so asking for one would be an error instead of "unknown".
    if client_id.len() > ADDRESS_BYTES || client_id.chars().any(char::is_control) {
        return Ok(None);
    }

    ConnectClient::query()
        .filter(ConnectClient::client_id.eq(client_id))
        .first()
        .await
}

/// Drops the apps that lead to nothing, because anyone can register one: after `UNUSED_DAYS` when it never led to a
/// connection, and otherwise once its last connection was made or ended before `idle_since` and none is live. One that
/// holds a code is kept, because it is about to exchange it.
pub async fn forget_unused(idle_since: Timestamp) -> laravel::Result<()> {
    let now = laravel::now();
    let unused_since = now.minus(UNUSED_DAYS.days()).timestamp();
    let now = now.timestamp();

    db::query!(
        "DELETE FROM connect_clients
         WHERE NOT EXISTS (
                SELECT 1 FROM connect_codes
                WHERE connect_codes.client_id = connect_clients.client_id AND used_at IS NULL AND expires_at >= {now}
            ) AND (
                (last_used_at IS NULL AND coalesce(fetched_at, created_at) < {unused_since})
                OR (last_used_at < {idle_since} AND NOT EXISTS (
                    SELECT 1 FROM connections
                    WHERE connections.client_id = connect_clients.client_id AND connections.ended_at IS NULL
                ))
            )"
    )
    .delete()
    .await?;

    Ok(())
}

/// Whether `redirect_uri` is one of the addresses the client gave, compared exactly. Only the port of an http address on
/// the person's own computer may differ: an app there gets a free port each time it starts (RFC 8252, section 7.3).
pub fn accepts_redirect(client: &ConnectClient, redirect_uri: &str) -> bool {
    let Some(asked) = return_address(redirect_uri) else {
        return false;
    };
    let given = client.redirect_uris.as_array().into_iter().flatten();

    given.filter_map(|uri| uri.as_str()).any(|uri| {
        uri == redirect_uri
            || (is_own_computer(&asked)
                && return_address(uri).is_some_and(|given| portless(given) == portless(asked.clone())))
    })
}

pub fn host_of(redirect_uri: &str) -> Option<String> {
    return_address(redirect_uri)?.host_str().map(str::to_owned)
}

/// Whether we know the app is what it says: its document came from one of the two sites, and the answer does not go to
/// the person's own computer, where any program can wait for it.
pub fn is_verified(client: &ConnectClient, redirect_uri: &str) -> bool {
    client.kind == ClientKind::Document
        && return_address(redirect_uri).is_some_and(|address| !is_own_computer(&address))
}

/// An address an answer may go to: https, or http on the person's own computer.
pub fn return_address(uri: &str) -> Option<Url> {
    // `Url` drops line breaks silently, so the text compared would not be the address used.
    if uri.len() > ADDRESS_BYTES || uri.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }

    let address = Url::parse(uri).ok()?;
    let safe = address.scheme() == "https" || is_own_computer(&address);
    let plain = address.fragment().is_none() && address.username().is_empty() && address.password().is_none();

    (safe && plain).then_some(address)
}

fn is_own_computer(address: &Url) -> bool {
    address.scheme() == "http" && matches!(address.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn may_answer_for_document(address: &Url) -> bool {
    is_own_computer(address) || address.host_str().is_some_and(|host| ANSWER_HOSTS.contains(&host))
}

fn portless(mut address: Url) -> Url {
    // Fails only for an address without a host, and a return address has one.
    let _ = address.set_port(None);

    address
}

/// The address must be written the way we would request it, so nothing in it can point elsewhere.
fn is_document_address(client_id: &str) -> bool {
    Url::parse(client_id).is_ok_and(|url| {
        url.as_str() == client_id
            && url.scheme() == "https"
            && url.host_str().is_some_and(|host| DOCUMENT_HOSTS.contains(&host))
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && url.path() != "/"
    })
}

async fn fetch(client_id: &str) -> Option<Document> {
    let read = async {
        let response = client::get(client_id)
            .accept_json()
            .configure_transport(|transport| transport.redirect(redirect::Policy::none()))
            .stream()
            .await
            .ok()?;
        if response.status() != 200 {
            return None;
        }

        let mut body = Vec::new();
        let mut chunks = response.chunks();
        while let Some(chunk) = chunks.try_next().await.ok()? {
            if body.len() + chunk.len() > DOCUMENT_BYTES {
                return None;
            }
            body.extend_from_slice(&chunk);
        }

        serde_json::from_slice::<Document>(&body).ok()
    };

    // The client's own timeout starts again with each piece, so a slow drip would never end.
    task::timeout(DOCUMENT_SECONDS.seconds(), read)
        .await
        .ok()?
        .filter(|document| document.client_id == client_id)
}

fn name_or_host(name: &str, redirect_uri: &str) -> String {
    let shown: String = name.chars().filter(|c| !hides_text(*c)).collect();
    let shown = shown.split_whitespace().collect::<Vec<_>>().join(" ");
    let shown = if shown.is_empty() {
        host_of(redirect_uri).unwrap_or_default()
    } else {
        shown
    };

    shown.chars().take(NAME_CHARS).collect::<String>().trim_end().to_owned()
}

/// Characters that cannot be seen or that turn the text around them, with which a name could pass for another.
fn hides_text(c: char) -> bool {
    (c.is_control() && !c.is_whitespace())
        || matches!(c,
            '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}')
}
