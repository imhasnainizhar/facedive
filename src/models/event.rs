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

/// A change of ours that Google has not had yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PendingPush {
    Create,
    Change,
    Delete,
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
    /// Where the event opens in Google Calendar.
    pub google_link: Option<String>,
    /// Starts and ends at midnight in the person's zone; the database holds this.
    #[default]
    pub all_day: bool,
    /// False for an event that is changed in Google only (BR-GOO-04, 08).
    #[default]
    pub editable: bool,
    pub push: Option<PendingPush>,
    #[default]
    pub push_tries: i16,
    /// Made here and copied to Google, so disconnecting keeps it (BR-GOO-10).
    #[default]
    pub copied: bool,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Event {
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

    /// An event that is live or still within the trash window (BR-TSK-12).
    pub async fn find_restorable(user: &User, id: &str) -> laravel::Result<Event> {
        Event::query()
            .filter(Event::user_id.eq(user.id) & Event::id.eq(parse_id(id)?))
            .filter(Event::deleted_at.is_null() | Event::deleted_at.ge(trash_cutoff()))
            .first()
            .await?
            .or_abort(404)
    }
}
