use laravel::ai::Schema;
use laravel::db::Builder;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::User;
use crate::planner::{parse_id, trash_cutoff};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Todo,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, Schema)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    Work,
    Personal,
    Admin,
    Health,
}

#[model]
pub struct Task {
    pub id: Uuid,
    pub user_id: Uuid,
    pub title: String,
    pub status: TaskStatus,
    pub done_at: Option<Timestamp>,
    /// A local calendar date: tasks follow the person's clock (TSK-06).
    pub due_on: Option<Date>,
    /// Minutes after local midnight; only with `due_on`.
    pub start_minute: Option<i16>,
    pub duration_minutes: Option<i16>,
    pub tag: Option<Tag>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Task {
    /// Minutes after local midnight; `None` without a start time.
    pub fn end_minute(&self) -> Option<i16> {
        Some(self.start_minute? + self.duration_minutes?)
    }

    pub async fn find_live(user: &User, id: &str) -> laravel::Result<Task> {
        Self::live(user, id)?.first().await?.or_abort(404)
    }

    /// Held against other edits until the transaction ends, so a change is checked against the latest row.
    pub async fn lock_live(user: &User, id: &str) -> laravel::Result<Task> {
        Self::live(user, id)?.lock_for_update().first().await?.or_abort(404)
    }

    /// Another person's task, a deleted one and a malformed id all answer the same 404 (BR-ACC-08).
    fn live(user: &User, id: &str) -> laravel::Result<Builder<Task>> {
        Ok(Task::query().filter(Task::user_id.eq(user.id) & Task::id.eq(parse_id(id)?) & Task::deleted_at.is_null()))
    }

    /// A task that is live or still within the trash window (BR-TSK-12).
    pub async fn find_restorable(user: &User, id: &str) -> laravel::Result<Task> {
        Task::query()
            .filter(Task::user_id.eq(user.id) & Task::id.eq(parse_id(id)?))
            .filter(Task::deleted_at.is_null() | Task::deleted_at.ge(trash_cutoff()))
            .first()
            .await?
            .or_abort(404)
    }
}
