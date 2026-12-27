//! The JSON shapes of the connector (docs/architecture/connector.md), mirrored by `resources/js/types.ts`.

use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::http::payloads::ChangePayload;

/// The shared prop `connections`.
#[derive(Debug, Serialize)]
pub struct ConnectionsStatePayload {
    pub waiting: u64,
}

/// One connected app. `host` is the site its answers go to.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionPayload {
    pub id: Uuid,
    pub name: String,
    pub host: String,
    pub connected_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    /// The runs this app has taken and not finished (BR-CON-24).
    pub work_under_way: u64,
}

/// A change an app made, or a delete it asked about, with the app's name and when.
#[derive(Debug, Serialize)]
pub struct AppChangePayload {
    #[serde(flatten)]
    pub change: ChangePayload,
    pub app: String,
    pub at: Timestamp,
}

/// The props `appSettings` of Settings > Connected apps.
#[derive(Debug, Serialize)]
pub struct AppSettingsPayload {
    pub address: String,
    pub connections: Vec<ConnectionPayload>,
    pub asked: Vec<AppChangePayload>,
    pub changes: Vec<AppChangePayload>,
    pub more: Option<String>,
    pub reported: Vec<ReportedPayload>,
}

/// A schedule an app reported from its own side, with the app's name. GET /runs sends only those with a `next_at`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportedPayload {
    pub id: Uuid,
    pub app: String,
    pub name: String,
    pub runs_when: String,
    pub next_at: Option<Timestamp>,
    pub seen_at: Timestamp,
}
