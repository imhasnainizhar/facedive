//! Runs started by hand: Run now and Again (BR-RUN-12, BH-RUN-21). The driver moves them on like any other run.

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::Snapshot;
use crate::agent::refusal::conflict;
use crate::models::{Repeats, Run, RunPlan, RunState, User};
use crate::runs::driver;
use crate::runs::now;

const STILL_RUNNING: &str = "An earlier run of this plan is still going. Try again when it has ended.";

pub enum Started {
    Started(Run),
    /// The key was used before: the run it started.
    Repeated(Run),
}

impl Started {
    /// The run, and the status that tells whether this press made it (201) or an earlier one did (200).
    pub fn into_parts(self) -> (Run, StatusCode) {
        match self {
            Started::Started(run) => (run, StatusCode::CREATED),
            Started::Repeated(run) => (run, StatusCode::OK),
        }
    }
}

/// Run now. 409 `still_running` while an earlier run of the plan is going. For a plan that does not repeat and has not
/// started, this is the planned run itself: its slot is used up and it does not run again at its time (BR-RUN-12).
pub async fn start_now(user: &User, id: &str, key: Uuid) -> laravel::Result<Started> {
    let plan = RunPlan::find_live(user, id).await?;

    launch(user, plan.id, key, None).await
}

/// Starts a new run from a run that has ended. 409 `still_running` while an earlier run of the plan is going.
pub async fn again(user: &User, run_id: &str, key: Uuid) -> laravel::Result<Started> {
    let run = Run::find_own(user, run_id).await?;

    launch(user, run.plan_id, key, Some(run)).await
}

async fn run_of_key(user: &User, key: Uuid) -> laravel::Result<Option<Run>> {
    Run::query()
        .filter(Run::user_id.eq(user.id) & Run::idempotency_key.eq(key))
        .first()
        .await
}

/// A run made by hand: Run now, or Again with `earlier` the run it repeats.
async fn launch(user: &User, plan_id: Uuid, key: Uuid, earlier: Option<Run>) -> laravel::Result<Started> {
    if let Some(run) = run_of_key(user, key).await? {
        return Ok(Started::Repeated(run));
    }

    let started = db::transaction(async |_| {
        // The plan is locked, so two presses cannot both find nothing running.
        let mut plan = RunPlan::query()
            .filter(RunPlan::id.eq(plan_id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;

        if let Some(run) = run_of_key(user, key).await? {
            return Ok(Started::Repeated(run));
        }
        if earlier.is_none() && plan.deleted_at.is_some() {
            return Err(laravel::abort(404));
        }

        let going = Run::query()
            .filter(Run::plan_id.eq(plan.id) & Run::state.is_in(RunState::LIVE))
            .exists()
            .await?;
        if going {
            return Err(conflict("still_running", STILL_RUNNING));
        }

        // Again takes the plan as it is now, so a fix made in the plan is what runs; a cancelled plan has only the run.
        let snapshot = match (&earlier, plan.deleted_at) {
            (Some(run), Some(_)) => Snapshot::from(run),
            _ => Snapshot::from(&plan),
        };
        // The run takes the plan's own slot, which has no row yet, so it takes the place of the key (a slot has no key).
        let slot = match (&earlier, plan.repeats) {
            (None, Repeats::Never) => plan.next_on,
            _ => None,
        };

        let starts_at = now();
        let (state, check_at) = driver::opening(snapshot.power, starts_at);

        let run = create!(Run {
            user_id: plan.user_id,
            plan_id: plan.id,
            slot_on: slot,
            idempotency_key: slot.is_none().then_some(key),
            starts_at,
            state,
            check_at,
            ..snapshot
        })
        .await?;
        if slot.is_some() {
            update!(plan {
                next_on: None::<Date>,
                next_at: None::<Timestamp>
            })
            .await?;
        }

        Ok(Started::Started(run))
    })
    .await;

    match started {
        Ok(started) => Ok(started),
        // The same press arrived twice at once.
        Err(error) if db::is_unique_violation(&error) => match run_of_key(user, key).await? {
            Some(run) => Ok(Started::Repeated(run)),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}
