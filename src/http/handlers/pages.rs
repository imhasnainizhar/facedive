use laravel::auth::{Auth, Authenticated};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::time::{Dates, ToSpan};

use crate::http::payloads::{EventPayload, TaskPayload};
use crate::models::{Event, Task, TaskStatus, User};
use crate::planner;

/// Signed out: the landing page. Signed in: the calendar (BH-ACC-12).
pub async fn landing(auth: Auth<User>) -> laravel::Result<Response> {
    if auth.check().await? {
        return Ok(Redirect::to("/calendar").into_response());
    }

    Ok(inertia::render("Landing", props! {}).into_response())
}

/// `week` is any date in the week to show; one that does not parse falls back to this week.
#[laravel::query]
pub struct CalendarQuery {
    week: Option<Date>,
}

#[laravel::auth::page(home)]
pub async fn calendar(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<CalendarQuery>,
) -> laravel::Result<Page> {
    let zone = planner::zone(&user);
    let now = planner::local_now(&user);
    let today = now.date();

    let week = planner::Week::containing(query.week.unwrap_or(today))?;
    let (week_starts_at, week_ends_at) = week.instants(&zone)?;

    let tasks = Task::query()
        .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null())
        .filter(Task::due_on.between(week.start, week.end()?))
        .order_by(Task::due_on)
        .order_by(Task::start_minute)
        .order_by(Task::created_at)
        .get()
        .await?;

    let events = Event::query()
        .filter(Event::user_id.eq(user.id) & Event::deleted_at.is_null())
        .filter(Event::starts_at.lt(week_ends_at) & Event::ends_at.gt(week_starts_at))
        .order_by(Event::starts_at)
        .get()
        .await?;

    let recently_done = now.timestamp().minus(7.days());
    let list_tasks = Task::query()
        .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null())
        .filter(Task::status.eq(TaskStatus::Todo) | Task::done_at.ge(recently_done))
        .order_by(Task::due_on)
        .order_by(Task::start_minute)
        .order_by(Task::created_at)
        .get()
        .await?;

    Ok(inertia::render(
        "Calendar",
        props! {
            weekStart => week.start,
            today,
            tasks => tasks.iter().map(TaskPayload::from).collect::<Vec<_>>(),
            events => events.iter().map(EventPayload::from).collect::<Vec<_>>(),
            listTasks => list_tasks.iter().map(TaskPayload::from).collect::<Vec<_>>(),
            limit => planner::limit_for(&user).await?,
        },
    ))
}
