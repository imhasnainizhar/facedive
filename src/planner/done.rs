//! Finished tasks, latest first, a page at a time (BH-TSK-18).

use std::fmt;
use std::str::FromStr;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{Task, TaskStatus, User};

const PAGE: usize = 50;

pub struct DonePage {
    pub tasks: Vec<Task>,
    pub more: Option<DoneCursor>,
}

/// The last task of a page. The id settles the order of tasks finished at the same moment.
#[derive(Clone, Copy)]
pub struct DoneCursor {
    done_at: Timestamp,
    id: Uuid,
}

impl DonePage {
    pub async fn load(user: &User, before: Option<DoneCursor>) -> laravel::Result<Self> {
        let mut query = Task::query()
            .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null())
            .filter(Task::status.eq(TaskStatus::Done));
        if let Some(DoneCursor { done_at, id }) = before {
            // The first half alone lets the index start at the cursor, however far back it is.
            query = query.filter(Task::done_at.le(done_at) & (Task::done_at.lt(done_at) | Task::id.lt(id)));
        }

        // One more than a page tells whether another follows.
        let mut tasks = query
            .order_by(Task::done_at.desc())
            .order_by(Task::id.desc())
            .limit(PAGE as u64 + 1)
            .get()
            .await?;
        let another_follows = tasks.len() > PAGE;
        tasks.truncate(PAGE);

        let more = tasks
            .last()
            .filter(|_| another_follows)
            .and_then(|last| last.done_at.map(|done_at| DoneCursor { done_at, id: last.id }));

        Ok(Self { tasks, more })
    }
}

impl fmt::Display for DoneCursor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.done_at.as_microsecond(), self.id)
    }
}

impl FromStr for DoneCursor {
    type Err = laravel::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let (micros, id) = value.split_once('.').or_abort(422)?;
        // Finished tasks are never older than 1970; an earlier moment is one PostgreSQL would answer with an error.
        let done_at = Some(Timestamp::from_microsecond(micros.parse()?)?)
            .filter(|done_at| *done_at >= Timestamp::UNIX_EPOCH)
            .or_abort(422)?;

        Ok(Self {
            done_at,
            id: id.parse()?,
        })
    }
}
