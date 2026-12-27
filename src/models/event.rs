use laravel::db::Builder;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;
use crate::planner::{parse_id, trash_cutoff};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum EventSource {
    Own,
    Google,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PendingPush {
    Create,
    Change,
    Delete,
}

/// Why an event is changed in Google only, where there is a word for it (BR-GOO-04).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ReadOnlyWhy {
    Repeats,
    Guests,
    NotYours,
    Birthday,
}

/// An event is a moment in the world (EVT-02): UTC instants, unlike a task's local date and minute.
#[model]
pub struct Event {
    pub id: Uuid,
    pub user_id: Uuid,
    pub idempotency_key: Uuid,
    pub title: String,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub source: EventSource,
    pub google_id: Option<String>,
    pub google_etag: Option<String>,
    pub google_link: Option<String>,
    #[default]
    pub all_day: bool,
    /// False for an event that is changed in Google only (BR-GOO-04, 08).
    #[default]
    pub editable: bool,
    /// Set only when `editable` is false.
    pub read_only_why: Option<ReadOnlyWhy>,
    pub push: Option<PendingPush>,
    #[default]
    pub push_tries: i16,
    /// When `push` was last tried.
    pub tried_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Event {
    /// The agent and connected apps change only the person's own events that are changed here (BR-AGT-07).
    pub fn agent_may_change(&self) -> bool {
        self.source == EventSource::Own && self.editable
    }

    /// The person's live events that reach into the time between `from` and `to`.
    pub fn overlapping(user_id: Uuid, from: Timestamp, to: Timestamp) -> Builder<Event> {
        Event::query()
            .filter(Event::user_id.eq(user_id) & Event::deleted_at.is_null())
            .filter(Event::starts_at.lt(to) & Event::ends_at.gt(from))
    }

    pub async fn find_live(user: &User, id: &str) -> laravel::Result<Event> {
        Self::live(user, id)?.first().await?.or_abort(404)
    }

    /// Held against other edits until the transaction ends, so a change is checked against the latest row.
    pub async fn lock_live(user: &User, id: &str) -> laravel::Result<Event> {
        Self::live(user, id)?.lock_for_update().first().await?.or_abort(404)
    }

    /// Another person's event, a deleted one and a malformed id all answer the same 404 (BR-ACC-08).
    fn live(user: &User, id: &str) -> laravel::Result<Builder<Event>> {
        Ok(Event::query()
            .filter(Event::user_id.eq(user.id) & Event::id.eq(parse_id(id)?) & Event::deleted_at.is_null()))
    }

    /// An event that is live or still within the trash window (BR-TSK-12), held until the transaction ends.
    pub async fn lock_restorable(user: &User, id: &str) -> laravel::Result<Event> {
        Event::query()
            .filter(Event::user_id.eq(user.id) & Event::id.eq(parse_id(id)?))
            .filter(Event::deleted_at.is_null() | Event::deleted_at.ge(trash_cutoff()))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)
    }
}
