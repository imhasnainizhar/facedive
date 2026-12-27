//! The connector: an MCP server and the sign-in for the apps that use it (docs/architecture/connector.md). The modules
//! and what each owns are listed there; this file holds the pieces they share.

pub mod clients;
pub mod grants;
pub mod protocol;
pub mod repeats;
pub mod tools;
pub mod work;

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::agent::changes::{self, Items};
use crate::config::facedive::Facedive;
use crate::http::payloads::{
    AppChangePayload, AppSettingsPayload, ChangePayload, ConnectionPayload, ConnectionsStatePayload,
};
use crate::models::{AiChange, ChangeState, Connection, User};
use crate::runs::driver::own_app;

/// The one scope: reading and planning the person's tasks and events.
pub const SCOPE: &str = "planner";

/// The full address of a path of ours, from the configured address: a request's own host is a stranger's to choose.
pub fn url(path: &str) -> String {
    format!("{}{path}", laravel::config().app.url)
}

/// The shared prop `connections`: `None` on the platform, where the connector is not shown. `waiting` counts the
/// delete questions that connected apps asked and the person has not answered (BH-CON-16).
pub async fn shared(user: &User) -> laravel::Result<Option<ConnectionsStatePayload>> {
    if !laravel::config().section::<Facedive>().connector_on() {
        return Ok(None);
    }

    Ok(Some(ConnectionsStatePayload {
        waiting: changes::asked_by_apps(user).count().await?,
    }))
}

const CHANGES_PER_PAGE: usize = 20;

/// The last change of a page. The id settles the order of changes made in the same microsecond, so a page never skips
/// or repeats one.
#[derive(Clone, Copy)]
struct Cursor {
    at: Timestamp,
    id: Uuid,
}

impl fmt::Display for Cursor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.at.as_microsecond(), self.id)
    }
}

impl FromStr for Cursor {
    type Err = laravel::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (micros, id) = value.split_once('.').or_abort(422)?;
        // PostgreSQL answers an error for a moment before its own start, so only a plausible one gets that far.
        let at = Some(Timestamp::from_microsecond(micros.parse()?)?)
            .filter(|at| *at >= Timestamp::UNIX_EPOCH)
            .or_abort(422)?;

        Ok(Self { at, id: id.parse()? })
    }
}

/// The props of Settings > Connected apps: the address to paste, the person's connections, the delete questions
/// waiting, and the changes made by apps, newest first. `after` continues a list that `more` cut.
pub async fn settings(user: &User, after: Option<&str>) -> laravel::Result<AppSettingsPayload> {
    let after = match after {
        None => None,
        Some(after) => match after.parse::<Cursor>() {
            Ok(cursor) => Some(cursor),
            Err(_) => invalid!(after => "Reload the page to see more changes."),
        },
    };

    let connections = Connection::live_of(user).await?;
    let under_way = own_app::under_way(&connections).await?;
    let asked = changes::asked_by_apps(user)
        .order_by(AiChange::created_at.desc())
        .order_by(AiChange::id.desc())
        .get()
        .await?;
    let (made, more) = page_of_changes(user, after).await?;

    let shown: Vec<&AiChange> = asked.iter().chain(&made).collect();
    let names = names_of(&shown).await?;
    let items = Items::load(&shown).await?;
    let present = |changes: &[AiChange]| -> Vec<AppChangePayload> {
        changes
            .iter()
            .map(|change| AppChangePayload {
                change: ChangePayload::new(change, items.for_change(change)),
                app: change
                    .connection_id
                    .and_then(|id| names.get(&id).cloned())
                    .unwrap_or_default(),
                at: change.created_at,
            })
            .collect()
    };

    Ok(AppSettingsPayload {
        address: grants::resource(),
        connections: connections
            .iter()
            .map(|connection| ConnectionPayload {
                id: connection.id,
                name: connection.name.clone(),
                host: connection.redirect_host.clone(),
                connected_at: connection.created_at,
                last_used_at: connection.last_used_at,
                work_under_way: under_way.get(&connection.id).copied().unwrap_or_default(),
            })
            .collect(),
        asked: present(&asked),
        changes: present(&made),
        more: more.map(|cursor| cursor.to_string()),
        reported: work::reported(&connections).await?,
    })
}

/// The answered and applied changes of apps, newest first, and where the next page starts when there is one.
async fn page_of_changes(user: &User, after: Option<Cursor>) -> laravel::Result<(Vec<AiChange>, Option<Cursor>)> {
    let mut query = changes::by_apps(user).filter(AiChange::state.ne(ChangeState::Asked));
    if let Some(Cursor { at, id }) = after {
        // The first half alone lets the index start at the cursor, however far back it is.
        query = query.filter(AiChange::created_at.le(at) & (AiChange::created_at.lt(at) | AiChange::id.lt(id)));
    }
    // One more than a page tells whether another follows.
    let mut made = query
        .order_by(AiChange::created_at.desc())
        .order_by(AiChange::id.desc())
        .limit(CHANGES_PER_PAGE as u64 + 1)
        .get()
        .await?;
    let another_follows = made.len() > CHANGES_PER_PAGE;
    made.truncate(CHANGES_PER_PAGE);
    let more = made.last().filter(|_| another_follows).map(|last| Cursor {
        at: last.created_at,
        id: last.id,
    });

    Ok((made, more))
}

/// The names of the apps that made these changes, ended ones included: what they did stays listed.
async fn names_of(changes: &[&AiChange]) -> laravel::Result<HashMap<Uuid, String>> {
    let ids: Vec<Uuid> = changes.iter().filter_map(|change| change.connection_id).collect();

    Ok(Connection::query()
        .filter(Connection::id.is_in(ids))
        .get()
        .await?
        .into_iter()
        .map(|connection| (connection.id, connection.name))
        .collect())
}
