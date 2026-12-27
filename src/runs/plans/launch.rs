//! Runs started by hand: Run now and Again (BR-RUN-12, BH-RUN-21). The driver moves them on like any other run.

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::{Snapshot, has_live_run, no_app, still_running};
use crate::agent::refusal;
use crate::models::{Connection, PowerKind, Repeats, Run, RunPlan, User};
use crate::runs::reason::Reason;
use crate::runs::{driver, money, now, power};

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

/// Run now. 409 `still_running` while an earlier run of the plan is going, `no_app` for a run in the person's own app
/// while none is connected (BR-CON-24), `model_gone`; 402 `no_money` when its spending limit does not fit in what is left
/// (BR-PLN-14). For a plan that does not repeat and has not started, this is the planned run itself: its slot is used up
/// and it does not run again at its time (BR-RUN-12).
pub async fn start_now(user: &User, id: &str, key: Uuid) -> laravel::Result<Started> {
    let plan = RunPlan::find_live(user, id).await?;

    launch(user, plan.id, key, None).await
}

/// Starts a new run from a run that has ended. Refused as Run now is.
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

        if has_live_run(&plan).await? {
            return Err(still_running());
        }

        // Again takes the plan as it is now, so a fix made in the plan is what runs; a cancelled plan has only the run.
        let snapshot = match (&earlier, plan.deleted_at) {
            (Some(run), Some(_)) => Snapshot::from(run),
            _ => Snapshot::from(&plan),
        };
        // Nobody could take it.
        if snapshot.power == PowerKind::OwnApp && Connection::live_of(user).await?.is_empty() {
            return Err(no_app());
        }
        if !power::offers(snapshot.power, snapshot.model.as_deref().unwrap_or_default()) {
            return Err(refusal::conflict("model_gone", Reason::ModelGone.message()));
        }
        // The run takes the plan's own slot, which has no row yet. It keeps the key too, so a retry finds it.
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
            idempotency_key: Some(key),
            starts_at,
            state,
            check_at,
            ..snapshot
        })
        .await?;
        if !money::hold(&run).await? {
            return Err(refusal::no_money());
        }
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
