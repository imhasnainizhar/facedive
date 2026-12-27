//! The connector: an MCP server and the sign-in for the apps that use it (docs/architecture/connector.md). The modules
//! and what each owns are listed there; this file holds the pieces they share.

pub mod clients;
pub mod grants;
pub mod protocol;
pub mod tools;

use laravel::prelude::*;

use crate::config::facedive::Facedive;
use crate::http::payloads::{AppSettingsPayload, ConnectionsStatePayload};
use crate::models::{AiChange, ChangeState, User};

/// The one scope: reading and planning the person's tasks and events.
pub const SCOPE: &str = "planner";

#[derive(Debug, thiserror::Error)]
#[error("this part of the connector is not built yet")]
struct NotBuilt;

/// The answer of a stub until its slice is built: 501.
pub(crate) fn unbuilt() -> laravel::Error {
    laravel::Error::new(StatusCode::NOT_IMPLEMENTED, NotBuilt)
}

pub(crate) fn not_built<T>() -> laravel::Result<T> {
    Err(unbuilt())
}

/// The shared prop `connections`: `None` on the platform, where the connector is not shown. `waiting` counts the
/// delete questions that connected apps asked and the person has not answered (BH-CON-16).
pub async fn shared(user: &User) -> laravel::Result<Option<ConnectionsStatePayload>> {
    if !laravel::config().section::<Facedive>().connector_on() {
        return Ok(None);
    }

    let waiting = AiChange::query()
        .filter(
            AiChange::user_id.eq(user.id)
                & AiChange::connection_id.is_not_null()
                & AiChange::state.eq(ChangeState::Asked),
        )
        .count()
        .await?;

    Ok(Some(ConnectionsStatePayload { waiting }))
}

/// The props of Settings > Connected apps: the address to paste, the person's connections, the delete questions
/// waiting, and the changes made by apps, newest first. `after` continues a list that `more` cut.
pub async fn settings(_user: &User, _after: Option<&str>) -> laravel::Result<AppSettingsPayload> {
    not_built()
}
