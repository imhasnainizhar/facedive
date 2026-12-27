//! The JSON shapes the contract promises (docs/architecture/interface-contract.md), mirrored by
//! `resources/js/types.ts`. Models never go to the browser directly: they carry columns the contract leaves out.

mod agent;
mod billing;
mod connect;
mod integrations;
mod memory;
mod runs;

pub use agent::*;
pub use billing::*;
pub use connect::*;
pub use integrations::*;
pub use memory::*;
pub use runs::*;

use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::config::facedive::Facedive;
use crate::models::{Accent, Event, EventSource, Plan, ReadOnlyWhy, Tag, Task, TaskFile, TaskStatus, User};
use crate::planner::files;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskPayload {
    pub id: Uuid,
    pub title: String,
    pub status: TaskStatus,
    pub due_on: Option<Date>,
    pub start_minute: Option<i16>,
    pub duration_minutes: Option<i16>,
    pub tag: Option<Tag>,
    pub done_at: Option<Timestamp>,
    pub files: Vec<TaskFilePayload>,
}

impl TaskPayload {
    pub fn new(task: &Task, attached: &[TaskFile]) -> Self {
        Self {
            id: task.id,
            title: task.title.clone(),
            status: task.status,
            due_on: task.due_on,
            start_minute: task.start_minute,
            duration_minutes: task.duration_minutes,
            tag: task.tag,
            done_at: task.done_at,
            files: attached.iter().map(TaskFilePayload::from).collect(),
        }
    }

    pub async fn of(task: &Task) -> laravel::Result<Self> {
        let attached = files::of(&[task.id]).await?;

        Ok(Self::new(task, attached.for_task(task.id)))
    }

    pub async fn list(tasks: &[Task]) -> laravel::Result<Vec<Self>> {
        let ids: Vec<Uuid> = tasks.iter().map(|task| task.id).collect();
        let attached = files::of(&ids).await?;

        Ok(tasks
            .iter()
            .map(|task| Self::new(task, attached.for_task(task.id)))
            .collect())
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventPayload {
    pub id: Uuid,
    pub title: String,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub source: EventSource,
    pub all_day: bool,
    pub editable: bool,
    pub read_only_why: Option<ReadOnlyWhy>,
    pub link: Option<String>,
}

impl From<&Event> for EventPayload {
    fn from(event: &Event) -> Self {
        Self {
            id: event.id,
            title: event.title.clone(),
            starts_at: event.starts_at,
            ends_at: event.ends_at,
            source: event.source,
            all_day: event.all_day,
            editable: event.editable,
            read_only_why: event.read_only_why,
            link: event.google_link.clone(),
        }
    }
}

/// 409 to an update from a panel that Google's copy has overtaken.
#[derive(Clone, Debug, Serialize)]
pub struct ChangedInGooglePayload {
    pub code: &'static str,
    pub item: EventPayload,
}

#[derive(Debug, Serialize)]
pub struct LimitPayload {
    pub used: u32,
    pub max: u32,
}

/// `{ task, limit }` of POST /tasks; `limit` is `null` when limits are off for the person.
#[derive(Debug, Serialize)]
pub struct TaskCreatedPayload {
    pub task: TaskPayload,
    pub limit: Option<LimitPayload>,
}

#[derive(Debug, Serialize)]
pub struct TaskEnvelope {
    pub task: TaskPayload,
}

/// One page of finished tasks; `more_done` asks for the next one and is `null` on the last.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DoneTasksPayload {
    pub tasks: Vec<TaskPayload>,
    pub more_done: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EventEnvelope {
    pub event: EventPayload,
}

/// The 409 of POST /tasks at the limit (BH-TSK-10).
#[derive(Debug, Serialize)]
pub struct TaskLimitPayload {
    pub code: &'static str,
    pub message: String,
}

/// The signed-in person as every page sees them. `plan` is `null` outside the platform (BR-ACC-02).
#[derive(Debug, Serialize)]
pub struct UserPayload {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub timezone: String,
    pub accent: Accent,
    pub plan: Option<Plan>,
}

impl From<&User> for UserPayload {
    fn from(user: &User) -> Self {
        let plan = laravel::config()
            .section::<Facedive>()
            .shows_plans()
            .then_some(user.plan);

        Self {
            id: user.id,
            name: user.name.clone(),
            email: user.email.clone(),
            timezone: user.timezone.clone(),
            accent: user.accent,
            plan,
        }
    }
}
