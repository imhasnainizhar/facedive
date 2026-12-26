//! Claim and step: the only code that starts, follows and stops a run. Everything it knows is in the database, so a
//! server that is killed at any point goes on from there (docs/architecture/runs.md, "Decisions").

mod claim;
mod step;

pub use claim::claim_due;
pub use step::{follow, hand_over, lease_next};

use laravel::model::update;
use laravel::prelude::*;
use laravel::task;
use laravel::time::Timestamp;
use tokio::sync::Semaphore;

use crate::config::facedive::Facedive;
use crate::models::{Run, RunState, User};
use crate::runs::power::{self, Way};

/// Shorter than a lease, so no call of a step is still under way when another step may take the run over.
const STEP_SECONDS: i64 = 55;
const TIME_LIMIT_MINUTES: i64 = 60;

/// How many runs this process moves at once.
static WORKERS: Semaphore = Semaphore::const_new(8);

/// One tick: claims the plans whose `next_at` has passed, then moves every live run whose `check_at` has passed. The
/// steps run in the background, so a slow provider does not hold up the next claim.
pub async fn tick() -> laravel::Result<()> {
    if !laravel::config().section::<Facedive>().agent_on() {
        return Ok(());
    }

    // A failed claim must not keep the runs that are going from being followed.
    if let Err(error) = claim_due().await {
        laravel::report(error);
    }

    while let Ok(worker) = WORKERS.try_acquire() {
        let Some(run) = lease_next().await? else {
            break;
        };

        task::background(async move {
            let _worker = worker;
            let mut next = Some(run);
            while let Some(run) = next {
                task::timeout(STEP_SECONDS.seconds(), step(run)).await??;
                next = lease_next().await?;
            }

            Ok(())
        })?;
    }

    Ok(())
}

async fn step(run: Run) -> laravel::Result<()> {
    match power::choose(&run).await {
        Ok(Way::Session(session)) => follow(run, &session).await,
        Ok(Way::Routine(routine)) => hand_over(run, async |run| routine.fire(run).await).await,
        Err(trouble) => follow(run, &step::NoPower(trouble)).await,
    }
}

/// Asks for a live run to stop; also answers for a run that already ended. The next steps send the interrupt.
pub async fn request_stop(user: &User, id: &str) -> laravel::Result<Run> {
    let run = Run::find_own(user, id).await?;

    // While a run is being stopped, `check_at` stays the moment that was asked for (see `step::release`).
    update!(Run::query().filter(
        Run::id.eq(run.id)
            & Run::state.is_in([RunState::Starting, RunState::Running, RunState::Waiting])
            & Run::stop_requested.eq(false)
    ) {
        stop_requested: true,
        check_at: Some(laravel::now().timestamp()),
        tries: 0,
    })
    .await?;

    Run::find_own(user, id).await
}

/// When a run has taken its hour (BR-RUN-18).
fn time_limit_of(run: &Run) -> Timestamp {
    run.started_at.unwrap_or(run.created_at) + TIME_LIMIT_MINUTES.minutes()
}
