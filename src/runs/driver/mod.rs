//! Claims the slots that have come and moves every live run on, one step at a time, until its end is known
//! (BR-RUN-31). Runs started by hand get their row in `runs::plans` and are moved on from here too. Everything the
//! driver knows is in the database, so a server that is killed at any point goes on from there
//! (docs/architecture/runs.md, "Decisions").

mod claim;
mod step;

pub use claim::claim_due;
pub use step::{follow, hand_over, lease_next};

use laravel::model::update;
use laravel::prelude::*;
use laravel::task;
use laravel::time::Timestamp;
use tokio::sync::{Semaphore, SemaphorePermit};

use crate::config::facedive::Facedive;
use crate::models::{Run, RunState, User};
use crate::runs::now;
use crate::runs::power::{self, Way};

/// How late a slot may still start (BR-RUN-16).
const LATE_MINUTES: i64 = 60;
/// How long the start is tried, and how long we ask whether the work arrived (BR-RUN-03).
const START_MINUTES: i64 = 10;
/// How long a run may take (BR-RUN-18).
const TIME_LIMIT_MINUTES: i64 = 60;
/// How long the provider may take to confirm a stop (BR-RUN-31).
const STOP_MINUTES: i64 = 2;

const STEP_SECONDS: i64 = 55;

/// How many runs this process moves at once.
static WORKERS: Semaphore = Semaphore::const_new(8);
/// How many of them may be runs whose work was sent, so a provider that hangs never holds up every start (NF-RUN-15).
static FOLLOWING: Semaphore = Semaphore::const_new(5);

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
        let Some(turn) = next_turn().await? else {
            break;
        };

        task::background(async move {
            let _worker = worker;
            let mut next = Some(turn);
            while let Some((run, following)) = next {
                task::timeout(STEP_SECONDS.seconds(), step(run)).await??;
                drop(following);
                next = next_turn().await?;
            }

            Ok(())
        })?;
    }

    Ok(())
}

/// The run that has waited longest, with its place among the followed ones when it needs one. Without a free place, only
/// a run that has yet to start.
async fn next_turn() -> laravel::Result<Option<(Run, Option<SemaphorePermit<'static>>)>> {
    let Ok(place) = FOLLOWING.try_acquire() else {
        return Ok(step::lease_next_start().await?.map(|run| (run, None)));
    };

    Ok(lease_next().await?.map(|run| {
        let place = run.sent_at.is_some().then_some(place);

        (run, place)
    }))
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

    update!(Run::query().filter(
        Run::id.eq(run.id)
            & Run::state.is_in(RunState::LIVE)
            & Run::stop_requested_at.is_null()
    ) {
        stop_requested_at: Some(now()),
        check_at: Some(now()),
        tries: 0,
    })
    .await?;

    Run::find_own(user, id).await
}

fn time_limit_of(run: &Run) -> Timestamp {
    run.started_at.unwrap_or(run.created_at) + TIME_LIMIT_MINUTES.minutes()
}
