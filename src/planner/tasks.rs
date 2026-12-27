//! The only code that creates, edits, deletes and restores a task. Handlers and the agent's tools both call it, so a
//! task changes by the same rules whoever asks (BR-AGT-06).
//!
//! Transactions are ambient: a caller that wants a task change and another write (an `ai_changes` row) to commit
//! together wraps both calls in `db::transaction`, and each function here joins it.

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{InvalidInput, Sometimes, Validate};

use crate::models::{Tag, Task, TaskCreation, TaskStatus, User};
use crate::planner::{self, Edited, MONTHLY_LIMIT, OUTSIDE_CALENDAR};

// `#[validate]` takes only literals: keep those of `NewTask` and `EditTask` equal to these.
pub const MAX_TITLE: usize = 200;
pub const LAST_START: i16 = 1435;
pub const MIN_LENGTH: i16 = 5;
pub const MINUTES_PER_DAY: i16 = 1440;

const DEFAULT_LENGTH: i16 = 60;

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewTask {
    #[validate(required)]
    pub key: Uuid,
    #[validate(required, max_length(200))]
    pub title: String,
    pub due_on: Option<Date>,
    #[validate(min_value(0), max_value(1435))]
    pub start_minute: Option<i16>,
    #[validate(min_value(5), max_value(1440))]
    pub duration_minutes: Option<i16>,
    pub tag: Option<Tag>,
}

/// An absent field is unchanged; an explicit `null` clears it.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct EditTask {
    #[validate(required, max_length(200))]
    pub title: Sometimes<String>,
    pub status: Sometimes<TaskStatus>,
    pub due_on: Sometimes<Option<Date>>,
    #[validate(min_value(0), max_value(1435))]
    pub start_minute: Sometimes<Option<i16>>,
    #[validate(min_value(5), max_value(1440))]
    pub duration_minutes: Sometimes<Option<i16>>,
    pub tag: Sometimes<Option<Tag>>,
}

pub enum Creation {
    Created(Task),
    /// The key was used before: the task it made, unchanged.
    Repeated(Task),
    /// A Basic person on the platform has used the month's places (BR-TSK-08).
    AtLimit,
}

pub fn limit_message() -> String {
    format!("You have used your {MONTHLY_LIMIT} new tasks for this month")
}

pub async fn create(user: &User, input: &NewTask) -> laravel::Result<Creation> {
    input.validate().await?;
    let slot = Slot {
        due_on: input.due_on,
        start_minute: input.start_minute,
        duration_minutes: input.duration_minutes,
    }
    .checked()?;

    match create_once(user, input, slot).await {
        Err(error) if db::is_unique_violation(&error) => repeat_of(user, input.key).await?.ok_or(error),
        other => other,
    }
}

pub async fn edit(user: &User, id: &str, input: &EditTask) -> laravel::Result<Edited<Task>> {
    input.validate().await?;

    db::transaction(async |_| {
        let before = Task::lock_live(user, id).await?;
        let mut task = before.clone();

        let due_on = match input.due_on {
            Sometimes::Present(due_on) => due_on,
            Sometimes::Missing => task.due_on,
        };
        let start_minute = match input.start_minute {
            Sometimes::Present(start_minute) => start_minute,
            Sometimes::Missing if input.due_on.is_null() => None,
            Sometimes::Missing => task.start_minute,
        };
        let duration_minutes = match input.duration_minutes {
            Sometimes::Present(duration_minutes) => duration_minutes,
            Sometimes::Missing if start_minute.is_none() => None,
            Sometimes::Missing => task.duration_minutes,
        };
        let slot = Slot {
            due_on,
            start_minute,
            duration_minutes,
        }
        .checked()?;

        let status = input.status.present().copied().unwrap_or(task.status);
        let done_at = match (task.status, status) {
            (TaskStatus::Todo, TaskStatus::Done) => Some(laravel::now().timestamp()),
            (TaskStatus::Done, TaskStatus::Todo) => None,
            _ => task.done_at,
        };
        let title = input.title.present().cloned().unwrap_or_else(|| task.title.clone());
        let tag = match input.tag {
            Sometimes::Present(tag) => tag,
            Sometimes::Missing => task.tag,
        };

        update!(task {
            title,
            status,
            done_at,
            due_on: slot.due_on,
            start_minute: slot.start_minute,
            duration_minutes: slot.duration_minutes,
            tag,
        })
        .await?;

        Ok(Edited { before, after: task })
    })
    .await
}

/// An edit that takes an earlier one back. A task it marks done again gets back the moment it was finished.
pub async fn put_back(user: &User, id: &str, input: &EditTask, finished_at: Option<Timestamp>) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut task = edit(user, id, input).await?.after;

        if finished_at.is_some() && task.status == TaskStatus::Done {
            update!(task { done_at: finished_at }).await?;
        }

        Ok(())
    })
    .await
}

/// Deleting never gives the monthly place back: the creation row stays (BR-TSK-09).
pub async fn delete(user: &User, id: &str) -> laravel::Result<Task> {
    let mut task = Task::find_live(user, id).await?;

    update!(task {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;

    Ok(task)
}

/// Also answers with a task that is not deleted, so a double click on Undo is harmless.
pub async fn restore(user: &User, id: &str) -> laravel::Result<Task> {
    let mut task = Task::find_restorable(user, id).await?;

    update!(task {
        deleted_at: None::<Timestamp>
    })
    .await?;

    Ok(task)
}

struct Slot {
    due_on: Option<Date>,
    start_minute: Option<i16>,
    duration_minutes: Option<i16>,
}

impl Slot {
    /// Checks the whole result, not only the fields that were sent (BR-TSK-03 to 05), and settles the length.
    fn checked(self) -> laravel::Result<Slot> {
        let mut errors = InvalidInput::new();

        if self.due_on.is_some_and(|due_on| !planner::in_calendar(due_on)) {
            errors.add("dueOn", OUTSIDE_CALENDAR);
        }
        if self.start_minute.is_some() && self.due_on.is_none() {
            errors.add("startMinute", "A start time needs a date.");
        }
        if self.duration_minutes.is_some() && self.start_minute.is_none() {
            errors.add("durationMinutes", "A length needs a start time.");
        }

        let duration_minutes = self
            .start_minute
            .map(|_| self.duration_minutes.unwrap_or(DEFAULT_LENGTH));

        if let (Some(start), Some(length)) = (self.start_minute, duration_minutes)
            && start + length > MINUTES_PER_DAY
        {
            errors.add("durationMinutes", "The task must end by midnight.");
        }

        if !errors.is_empty() {
            return Err(errors.into());
        }

        Ok(Slot {
            duration_minutes,
            ..self
        })
    }
}

/// One transaction holding a lock on the person, so two requests cannot both take the last place (BR-TSK-08).
async fn create_once(user: &User, input: &NewTask, slot: Slot) -> laravel::Result<Creation> {
    db::transaction(async |_| {
        User::query()
            .filter(User::id.eq(user.id))
            .lock_for_update()
            .value(User::id)
            .await?;

        if let Some(repeated) = repeat_of(user, input.key).await? {
            return Ok(repeated);
        }

        let month = planner::local_month(user);
        if user.limits_on() && planner::used_in_month(user, &month).await? >= MONTHLY_LIMIT {
            return Ok(Creation::AtLimit);
        }

        let task = create!(Task {
            user: user,
            title: &input.title,
            status: TaskStatus::Todo,
            due_on: slot.due_on,
            start_minute: slot.start_minute,
            duration_minutes: slot.duration_minutes,
            tag: input.tag,
        })
        .await?;

        create!(TaskCreation {
            user_id: user.id,
            idempotency_key: input.key,
            task_id: task.id,
            created_on_local_month: &month,
        })
        .await?;

        Ok(Creation::Created(task))
    })
    .await
}

async fn repeat_of(user: &User, key: Uuid) -> laravel::Result<Option<Creation>> {
    let Some(prior) = TaskCreation::query()
        .filter(TaskCreation::user_id.eq(user.id) & TaskCreation::idempotency_key.eq(key))
        .first()
        .await?
    else {
        return Ok(None);
    };

    // The key stays used after the task is deleted or purged (BR-TSK-09), so it must not create another.
    let task = Task::query()
        .filter(Task::id.eq(prior.task_id) & Task::deleted_at.is_null())
        .first()
        .await?
        .or_abort(404)?;

    Ok(Some(Creation::Repeated(task)))
}
