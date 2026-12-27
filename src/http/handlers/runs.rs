//! Agent runs on the calendar (docs/architecture/runs.md, "Routes").

use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;

use crate::connect::work;
use crate::http::payloads::{RunDetailPayload, RunEnvelope, RunPayload, RunsEnvelope};
use crate::models::{Run, User};
use crate::planner::{self, OUTSIDE_CALENDAR};
use crate::runs::driver::{self, own_app};
use crate::runs::plans::{self, RunKey};

#[laravel::query]
pub struct RunsQuery {
    from: Date,
    to: Date,
}

/// The most days one request may ask for: a month view with the weeks around it.
const MOST_DAYS: i64 = 42;

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<RunsQuery>,
) -> laravel::Result<Response> {
    let RunsQuery { from, to } = query;
    if !planner::in_calendar(from) {
        invalid!(from => OUTSIDE_CALENDAR);
    }
    if !planner::in_calendar(to) {
        invalid!(to => OUTSIDE_CALENDAR);
    }
    if to < from {
        invalid!(to => "The end must not be before the start.");
    }
    if i64::from(from.until(to)?.get_days()) >= MOST_DAYS {
        invalid!(to => "Ask for at most 42 days at a time.");
    }

    let entries = plans::list(&user, from, to).await?;

    Ok(Json(RunsEnvelope {
        runs: entries.iter().map(RunPayload::from).collect(),
        reported: work::reported_between(&user, from, to).await?,
    })
    .into_response())
}

pub async fn show(Params(id): Params<String>, Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let run = Run::find_own(&user, &id).await?;

    Ok(Json(detail_of(&run).await?).into_response())
}

pub async fn stop(Params(id): Params<String>, Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let run = driver::request_stop(&user, &id).await?;

    Ok(Json(detail_of(&run).await?).into_response())
}

pub async fn again(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<RunKey>,
) -> laravel::Result<Response> {
    let (run, status) = plans::again(&user, &id, input.key).await?.into_parts();

    Ok((status, Json(detail_of(&run).await?)).into_response())
}

pub(super) async fn detail_of(run: &Run) -> laravel::Result<RunEnvelope> {
    Ok(RunEnvelope {
        run: RunDetailPayload::new(run, own_app::app_gone(run).await?),
    })
}
