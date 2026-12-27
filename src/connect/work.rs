//! Work in the person's own app (docs/architecture/connector.md): giving out the runs that wait for it, keeping the
//! results it sends, and the schedules it says it has on its own side (BR-CON-18 to BR-CON-23).

use std::collections::HashMap;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::agent::refusal::refuse;
use crate::connect::grants::Caller;
use crate::http::payloads::ReportedPayload;
use crate::models::{Connection, ReportedSchedule, User};
use crate::planner::{self, OUTSIDE_CALENDAR};
use crate::runs::clock;
use crate::runs::driver::own_app::{self, Finish};
use crate::runs::now;
use crate::runs::reason::Reason;

const RESULT_MAX: usize = 50_000;
const SCHEDULES_MAX: usize = 50;
const SCHEDULE_TEXT_MAX: usize = 200;

const NOT_YOURS: &str =
    "This app has not taken a run with this run_id. Send the run_id that take_due_work gave to this app.";

#[derive(Deserialize)]
pub struct Finished {
    run_id: String,
    result: String,
    #[serde(default)]
    failed: bool,
}

#[derive(Deserialize)]
pub struct Report {
    schedules: Vec<ReportedItem>,
}

#[derive(Deserialize)]
struct ReportedItem {
    name: String,
    runs_when: String,
    next_at: Option<String>,
}

/// Gives the caller the person's oldest offered run, once.
pub async fn take(caller: &Caller) -> laravel::Result<Value> {
    let user = &caller.user;
    let Some(run) = own_app::take_offered(user, caller.connection.id).await? else {
        return Ok(json!({ "result": "Nothing is due." }));
    };

    Ok(json!({
        "run_id": run.id,
        "title": run.title,
        "instructions": run.instructions,
        "planned_for": run.starts_at.to_zoned_datetime(planner::zone(user)).format("%Y-%m-%dT%H:%M:%S%:z"),
        "left": own_app::waiting_for(user).await?,
    }))
}

/// Keeps what the app that took the run sent back. The first result stays: sending the same one again is fine, another
/// one is refused.
pub async fn finish(caller: &Caller, input: Finished) -> laravel::Result<Value> {
    // PostgreSQL text cannot hold this character.
    let result = input.result.replace('\0', "").trim().to_owned();
    if !(1..=RESULT_MAX).contains(&result.chars().count()) {
        return Err(refuse(format!(
            "The result must have 1 to {RESULT_MAX} characters. Nothing was saved: send it again."
        )));
    }
    let run_id: Uuid = input.run_id.trim().parse().map_err(|_| refuse(NOT_YOURS))?;
    let reason = input.failed.then_some(Reason::AppFailed);

    match own_app::finish(&caller.user, caller.connection.id, run_id, &result, reason).await? {
        Finish::Saved => Ok(json!({ "saved": true, "result": "Saved. The person sees it in Facedive." })),
        Finish::AlreadySaved => Ok(json!({ "saved": true, "result": "This result was already saved." })),
        Finish::HasAnother => Err(refuse(
            "This run already has a result, which was kept. The new one was not saved.",
        )),
        Finish::Stopped => Err(refuse("The person stopped this run, so its result was not saved.")),
        Finish::NotTaken => Err(refuse(NOT_YOURS)),
    }
}

/// Replaces the list of schedules this app reported before (BR-CON-23). A schedule with the same name keeps its id, so
/// what the person has open on the page stays open.
pub async fn report(caller: &Caller, input: Report) -> laravel::Result<Value> {
    if input.schedules.len() > SCHEDULES_MAX {
        return Err(refuse(format!(
            "Send at most {SCHEDULES_MAX} schedules. Nothing was changed."
        )));
    }

    let connection_id = caller.connection.id;
    let seen_at = now();
    let schedules = input
        .schedules
        .iter()
        .map(|item| {
            Ok((
                schedule_text("name", &item.name)?,
                schedule_text("runs_when", &item.runs_when)?,
                next_moment(&caller.user, item.next_at.as_deref())?,
            ))
        })
        .collect::<laravel::Result<Vec<_>>>()?;

    db::transaction(async |_| {
        // Locked, so two reports at once do not both add their list.
        Connection::query()
            .filter(Connection::id.eq(connection_id))
            .lock_for_update()
            .first()
            .await?;
        let mut earlier = ReportedSchedule::query()
            .filter(ReportedSchedule::connection_id.eq(connection_id))
            .order_by(ReportedSchedule::id)
            .get()
            .await?;
        for (name, runs_when, next_at) in &schedules {
            if let Some(place) = earlier.iter().position(|schedule| schedule.name == *name) {
                let mut schedule = earlier.remove(place);
                update!(schedule {
                    runs_when: runs_when.clone(),
                    next_at: *next_at,
                    seen_at,
                })
                .await?;
            } else {
                create!(ReportedSchedule {
                    connection_id,
                    name: name.clone(),
                    runs_when: runs_when.clone(),
                    next_at: *next_at,
                    seen_at,
                })
                .await?;
            }
        }
        ReportedSchedule::query()
            .filter(ReportedSchedule::id.is_in(earlier.iter().map(|schedule| schedule.id)))
            .delete()
            .await?;

        Ok(())
    })
    .await?;

    Ok(json!({
        "shown": schedules.len(),
        "result": "Facedive now shows this list as reported by this app, in place of the one before.",
    }))
}

fn schedule_text(field: &str, text: &str) -> laravel::Result<String> {
    let text = text.replace('\0', "").trim().to_owned();
    if !(1..=SCHEDULE_TEXT_MAX).contains(&text.chars().count()) {
        return Err(refuse(format!(
            "Each {field} must have 1 to {SCHEDULE_TEXT_MAX} characters. Nothing was changed."
        )));
    }

    Ok(text)
}

fn next_moment(user: &User, text: Option<&str>) -> laravel::Result<Option<Timestamp>> {
    let Some(text) = text else {
        return Ok(None);
    };
    let at: Timestamp = text.trim().parse().map_err(|_| {
        refuse(format!(
            "\"{text}\" is not a moment: write next_at with its offset, like 2026-12-29T09:00:00+01:00. Nothing was changed."
        ))
    })?;
    if !planner::in_calendar(at.to_zoned_datetime(planner::zone(user)).date()) {
        return Err(refuse(OUTSIDE_CALENDAR));
    }

    Ok(Some(at))
}

/// The reported schedules whose next run falls on the person's days `from..=to`, by that moment.
pub async fn reported_between(user: &User, from: Date, to: Date) -> laravel::Result<Vec<ReportedPayload>> {
    let (first, end) = clock::span(from, to, &planner::zone(user))?;
    let mut found = reported(&Connection::live_of(user).await?).await?;

    found.retain(|schedule| schedule.next_at.is_some_and(|at| first <= at && at < end));
    found.sort_by_key(|schedule| schedule.next_at);

    Ok(found)
}

/// Every schedule that these live connections reported, by name. Asking only for live ones is what makes a list
/// disappear with its connection, however that ended; the daily tidying drops the rows.
pub async fn reported(live: &[Connection]) -> laravel::Result<Vec<ReportedPayload>> {
    let apps: HashMap<Uuid, &str> = live
        .iter()
        .map(|connection| (connection.id, connection.name.as_str()))
        .collect();

    Ok(ReportedSchedule::query()
        .filter(ReportedSchedule::connection_id.is_in(apps.keys().copied()))
        .order_by(ReportedSchedule::name)
        .order_by(ReportedSchedule::id)
        .get()
        .await?
        .into_iter()
        .map(|schedule| ReportedPayload {
            id: schedule.id,
            app: apps
                .get(&schedule.connection_id)
                .copied()
                .unwrap_or_default()
                .to_owned(),
            name: schedule.name,
            runs_when: schedule.runs_when,
            next_at: schedule.next_at,
            seen_at: schedule.seen_at,
        })
        .collect())
}
