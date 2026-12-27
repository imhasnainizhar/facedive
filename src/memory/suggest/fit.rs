use laravel::db::Builder;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::{Date, DateTime};
use laravel::time::{Timestamp, ToSpan};

use crate::agent::refusal::refuse;
use crate::models::{Event, Suggestion, Task, TaskStatus, User};
use crate::planner;

/// Of these, the person's own unfinished tasks that have no time yet (BR-MEM-17).
pub(super) fn placeable(user: &User, ids: Vec<Uuid>) -> Builder<Task> {
    Task::query()
        .filter(Task::user_id.eq(user.id) & Task::id.is_in(ids) & Task::deleted_at.is_null())
        .filter(Task::status.eq(TaskStatus::Todo) & Task::start_minute.is_null())
}

/// The day the person gave a task, which a draft keeps unless it has passed (BR-MEM-17).
pub(super) fn day_of(task: &Task, today: Date) -> Option<Date> {
    task.due_on.filter(|day| *day >= today)
}

/// What already has a time on some days, read once to check many blocks.
pub(super) struct Calendar {
    tasks: Vec<Task>,
    events: Vec<Event>,
}

impl Calendar {
    pub(super) async fn load(user: &User, first: Date, last: Date) -> laravel::Result<Self> {
        let zone = planner::zone(user);
        let starts = first.to_zoned_datetime(zone.clone())?.timestamp();
        let ends = last.checked_add(1.days())?.to_zoned_datetime(zone)?.timestamp();

        Ok(Self {
            tasks: Task::query()
                .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null())
                .filter(Task::due_on.between(first, last) & Task::start_minute.is_not_null())
                .get()
                .await?,
            events: Event::query()
                .filter(Event::user_id.eq(user.id) & Event::deleted_at.is_null())
                .filter(Event::starts_at.lt(ends) & Event::ends_at.gt(starts))
                .get()
                .await?,
        })
    }

    /// Whether a block can go there: still to come, on the person's clock, and over nothing (BR-MEM-18).
    pub(super) fn free(&self, user: &User, day: Date, start: i16, minutes: i16) -> laravel::Result<()> {
        let (starts, ends) = instants(user, day, start, minutes)?;

        if starts <= laravel::now().timestamp() {
            return Err(refuse("That time is in the past."));
        }
        if self
            .events
            .iter()
            .any(|event| starts < event.ends_at && event.starts_at < ends)
        {
            return Err(refuse("That overlaps an event."));
        }
        if self.tasks.iter().any(|task| {
            let (Some(from), Some(to)) = (task.start_minute, task.end_minute()) else {
                return false;
            };
            task.due_on == Some(day) && start < to && from < start + minutes
        }) {
            return Err(refuse("That overlaps a task that has a time."));
        }

        Ok(())
    }
}

/// When the block begins and ends. A time the clock skips is refused. A block that ends in the hour the clock repeats
/// ends at the later one, so nothing in either is covered.
fn instants(user: &User, day: Date, start: i16, minutes: i16) -> laravel::Result<(Timestamp, Timestamp)> {
    let zone = planner::zone(user);
    let at =
        |minute: i16| -> laravel::Result<DateTime> { Ok(day.at(0, 0, 0, 0).checked_add(i64::from(minute).minutes())?) };

    let asked = at(start)?;
    let begins = asked.to_zoned_datetime(zone.clone())?;
    if begins.datetime() != asked {
        return Err(refuse("That time does not exist on that day."));
    }
    let ends = zone.to_ambiguous_timestamp(at(start + minutes)?).later()?;

    Ok((begins.timestamp(), ends))
}

/// Whether it could still be accepted. `tasks` are those of its draft that are still `placeable`.
pub(super) fn fits(user: &User, calendar: &Calendar, tasks: &[Task], suggestion: &Suggestion) -> laravel::Result<bool> {
    if let Some(id) = suggestion.task_id {
        let Some(task) = tasks.iter().find(|task| task.id == id) else {
            return Ok(false);
        };
        if day_of(task, planner::local_now(user).date()).is_some_and(|planned| planned != suggestion.due_on) {
            return Ok(false);
        }
    }

    match calendar.free(
        user,
        suggestion.due_on,
        suggestion.start_minute,
        suggestion.duration_minutes,
    ) {
        Err(error) if error.status() == StatusCode::UNPROCESSABLE_ENTITY => Ok(false),
        other => other.map(|()| true),
    }
}
