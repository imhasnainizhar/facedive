//! The connector: an MCP server and the sign-in for the apps that use it (docs/architecture/connector.md). The modules
//! and what each owns are listed there; this file holds the pieces they share.

pub mod clients;
pub mod grants;
pub mod protocol;
pub mod tools;

use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;

use crate::config::facedive::Facedive;
use crate::http::payloads::{
    AppChangePayload, AppSettingsPayload, ChangePayload, ConnectionPayload, ConnectionsStatePayload, ItemPayload,
};
use crate::models::{AiChange, ChangeState, Connection, Event, ItemKind, Task, User};

/// The one scope: reading and planning the person's tasks and events.
pub const SCOPE: &str = "planner";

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

/// The changes of apps one page lists, newest first.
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

    let connections = Connection::query()
        .filter(Connection::user_id.eq(user.id) & Connection::ended_at.is_null())
        .order_by(Connection::created_at.desc())
        .order_by(Connection::id.desc())
        .get()
        .await?;

    let by_apps = AiChange::user_id.eq(user.id) & AiChange::connection_id.is_not_null();
    let asked = AiChange::query()
        .filter(by_apps.clone() & AiChange::state.eq(ChangeState::Asked))
        .order_by(AiChange::created_at.desc())
        .order_by(AiChange::id.desc())
        .get()
        .await?;

    let mut query = AiChange::query().filter(by_apps & AiChange::state.ne(ChangeState::Asked));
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
        address: format!("{}/mcp", laravel::config().app.url.trim_end_matches('/')),
        connections: connections
            .iter()
            .map(|connection| ConnectionPayload {
                id: connection.id,
                name: connection.name.clone(),
                host: connection.redirect_host.clone(),
                connected_at: connection.created_at,
                last_used_at: connection.last_used_at,
            })
            .collect(),
        asked: present(&asked),
        changes: present(&made),
        more: more.map(|cursor| cursor.to_string()),
    })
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

/// The tasks and events the changes are about, as they are now: two queries, however many changes there are.
struct Items {
    tasks: HashMap<Uuid, Task>,
    events: HashMap<Uuid, Event>,
}

impl Items {
    async fn load(changes: &[&AiChange]) -> laravel::Result<Self> {
        let ids = |kind| {
            changes
                .iter()
                .filter(move |change| change.item_kind == kind)
                .map(|change| change.item_id)
                .collect::<Vec<_>>()
        };

        Ok(Self {
            tasks: Task::query()
                .filter(Task::id.is_in(ids(ItemKind::Task)) & Task::deleted_at.is_null())
                .get()
                .await?
                .into_iter()
                .map(|task| (task.id, task))
                .collect(),
            events: Event::query()
                .filter(Event::id.is_in(ids(ItemKind::Event)) & Event::deleted_at.is_null())
                .get()
                .await?
                .into_iter()
                .map(|event| (event.id, event))
                .collect(),
        })
    }

    fn for_change(&self, change: &AiChange) -> Option<ItemPayload> {
        match change.item_kind {
            ItemKind::Task => self.tasks.get(&change.item_id).map(ItemPayload::from),
            ItemKind::Event => self.events.get(&change.item_id).map(ItemPayload::from),
        }
    }
}
