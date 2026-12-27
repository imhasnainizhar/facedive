//! The shapes of Slack, Google Calendar and Drive (docs/architecture/slack-and-google.md, "Types and routes"), mirrored
//! by `resources/js/types.ts`.

use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::TaskFile;

#[derive(Clone, Debug, Serialize)]
pub struct TaskFilePayload {
    pub id: Uuid,
    pub name: String,
    pub mime: String,
    pub link: String,
}

impl From<&TaskFile> for TaskFilePayload {
    fn from(file: &TaskFile) -> Self {
        Self {
            id: file.id,
            name: file.name.clone(),
            mime: file.mime.clone(),
            link: file.link.clone(),
        }
    }
}

/// The 201 of POST /tasks/{id}/files.
#[derive(Debug, Serialize)]
pub struct TaskFileEnvelope {
    pub file: TaskFilePayload,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoogleConnectionPayload {
    /// The installation has a Google app.
    pub ready: bool,
    pub email: Option<String>,
    pub trouble: bool,
    pub synced_at: Option<Timestamp>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrivePayload {
    pub ready: bool,
    pub picker_key: String,
    pub project_number: String,
    pub client_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlackConnectionPayload {
    /// The installation has a Slack app.
    pub ready: bool,
    pub team: Option<String>,
    pub trouble: bool,
    pub plan_minute: Option<i16>,
}

/// The prop `connectionSettings`.
#[derive(Debug, Serialize)]
pub struct IntegrationsPayload {
    pub google: GoogleConnectionPayload,
    pub drive: Option<DrivePayload>,
    pub slack: SlackConnectionPayload,
}
