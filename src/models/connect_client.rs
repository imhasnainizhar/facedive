use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// How we know an app: it registered itself, or its `client_id` is the address of a metadata document we fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    Registered,
    Document,
}

/// An app that may ask to connect. `name` is only what it calls itself (BR-CON-11); `redirect_uris` are the only
/// addresses an answer may go to.
#[model]
pub struct ConnectClient {
    pub id: Uuid,
    pub client_id: String,
    pub name: String,
    pub redirect_uris: serde_json::Value,
    pub kind: ClientKind,
    pub last_used_at: Option<Timestamp>,
    /// For a document, when it was last fetched.
    pub created_at: Timestamp,
}
