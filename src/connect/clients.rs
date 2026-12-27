//! Who is asking: registration, client metadata documents and the addresses an answer may go to
//! (docs/architecture/connector.md, "Decisions").

use serde::Deserialize;

use crate::connect::not_built;
use crate::models::ConnectClient;

/// Metadata documents are fetched only from these sites; any other app registers.
pub const DOCUMENT_HOSTS: [&str; 2] = ["claude.ai", "chatgpt.com"];

/// The fields of a registration request that we use; others are ignored. Public clients only.
#[derive(Debug, Deserialize)]
pub struct Registration {
    pub client_name: Option<String>,
    pub redirect_uris: Vec<String>,
}

/// Stores a client that registers itself. A refusal is 422 with the reason, such as a return address that is not
/// https and not on localhost, 127.0.0.1 or [::1].
pub async fn register(_input: &Registration) -> laravel::Result<ConnectClient> {
    not_built()
}

/// The client behind a `client_id`: one we stored, or the document at that address when it is on a `DOCUMENT_HOSTS`
/// site (5 seconds, 64 KB, no redirects, kept for a day). `None` when it is unknown or the document is unusable.
pub async fn find(_client_id: &str) -> laravel::Result<Option<ConnectClient>> {
    not_built()
}

/// Whether `redirect_uri` is one of the addresses the client gave, compared exactly.
pub fn accepts_redirect(_client: &ConnectClient, _redirect_uri: &str) -> bool {
    false
}

/// The host the person sees on the consent page, from a return address.
pub fn host_of(_redirect_uri: &str) -> Option<String> {
    None
}
