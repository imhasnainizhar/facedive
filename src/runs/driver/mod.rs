//! Claims the slots that have come and moves every live run on, one step at a time, until its end is known
//! (BR-RUN-31). Runs started by hand get their row in `runs::plans` and are moved on from here too. Everything the
//! driver knows is in the database, so a server that is killed at any point goes on from there
//! (docs/architecture/runs.md, "Decisions").

mod claim;
pub mod own_app;
mod step;

pub use claim::claim_due;
pub use step::{follow, hand_over, lease_next};

use laravel::model::update;
use laravel::prelude::*;
use laravel::task;
use laravel::time::Timestamp;
use tokio::sync::{Mutex, Semaphore, SemaphorePermit};

use crate::config::facedive::Facedive;
use crate::models::{PowerKind, Run, RunState, User};
use crate::runs::now;
use crate::runs::power::{self, Way};

/// How late a slot may still start (BR-RUN-16).
pub(super) const LATE_MINUTES: i64 = 60;
/// How long the start is tried, and how long we ask whether the work arrived (BR-RUN-03).
const START_MINUTES: i64 = 10;
/// How long a run may take (BR-RUN-18).
const TIME_LIMIT_MINUTES: i64 = 60;
/// How long a stop is asked for until the provider confirms it (BR-RUN-31).
const STOP_MINUTES: i64 = 60;
/// How long a stop may take before it is asked for less often, and the page says that it is not confirmed yet.
const PROMPT_STOP_MINUTES: i64 = 2;

const STEP_SECONDS: i64 = 55;

/// How many runs this process moves at once.
static WORKERS: Semaphore = Semaphore::const_new(8);
/// How many of them may be runs whose work was sent, so providers that hang never hold up every start (NF-RUN-15).
static FOLLOWING: Semaphore = Semaphore::const_new(5);
/// How many of those may be at one provider, so one that hangs does not hold up the runs at another (BH-RUN-19).
static AT_CLAUDE: Semaphore = Semaphore::const_new(3);
static AT_OPENAI: Semaphore = Semaphore::const_new(3);
/// Held while a run is chosen, so a place that is seen free is still free when it is taken.
static CHOOSING: Mutex<()> = Mutex::const_new(());

/// The places of a followed run: one among all, one at its provider.
type Places = (SemaphorePermit<'static>, SemaphorePermit<'static>);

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
            while let Some((run, places)) = next {
                task::timeout(STEP_SECONDS.seconds(), step(run)).await??;
                drop(places);
                next = next_turn().await?;
            }

            Ok(())
        })?;
    }

    Ok(())
}

/// The run that has waited longest, with its places when it is a followed one. A run at a provider without a free place
/// is passed over.
async fn next_turn() -> laravel::Result<Option<(Run, Option<Places>)>> {
    let _choosing = CHOOSING.lock().await;

    let followable: Vec<PowerKind> = [PowerKind::Claude, PowerKind::Openai]
        .into_iter()
        .filter(|power| {
            let at = places_at(*power).map_or(0, Semaphore::available_permits);
            at.min(FOLLOWING.available_permits()) > 0
        })
        .collect();
    let Some(run) = step::lease_among(&followable).await? else {
        return Ok(None);
    };
    let places = places_at(run.power)
        .filter(|_| run.sent_at.is_some())
        .and_then(|at| FOLLOWING.try_acquire().ok().zip(at.try_acquire().ok()));

    Ok(Some((run, places)))
}

/// `None` for the person's apps: a routine is not followed, and nobody is asked about work in their own app.
fn places_at(power: PowerKind) -> Option<&'static Semaphore> {
    match power {
        PowerKind::Claude => Some(&AT_CLAUDE),
        PowerKind::Openai => Some(&AT_OPENAI),
        PowerKind::ClaudeApp | PowerKind::OwnApp => None,
    }
}

async fn step(run: Run) -> laravel::Result<()> {
    match power::choose(&run).await {
        Ok(Way::Session(session)) => follow(run, &session).await,
        Ok(Way::Routine(routine)) => hand_over(run, async |run| routine.fire(run).await).await,
        Ok(Way::OwnApp) => own_app::expire(run).await,
        Err(trouble) => follow(run, &step::NoPower(trouble)).await,
    }
}

/// The state a run begins in, and when the driver looks at it first. Work for the person's own app is on offer at once
/// and the driver only comes back when the offer ends.
pub fn opening(power: PowerKind, starts_at: Timestamp) -> (RunState, Timestamp) {
    match power {
        PowerKind::OwnApp => (RunState::Offered, own_app::offer_ends(starts_at)),
        PowerKind::Claude | PowerKind::Openai | PowerKind::ClaudeApp => (RunState::Starting, now()),
    }
}

/// Asks for a live run to stop; also answers for a run that already ended. The next steps send the interrupt. A run in
/// the person's own app ends at once, because nobody can be asked to stop it (BR-CON-22).
pub async fn request_stop(user: &User, id: &str) -> laravel::Result<Run> {
    let run = Run::find_own(user, id).await?;

    if run.power == PowerKind::OwnApp {
        own_app::stop(&run).await?;

        return Run::find_own(user, id).await;
    }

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
    if run.state == RunState::Offered {
        return own_app::offer_ends(run.starts_at);
    }

    run.started_at.unwrap_or(run.created_at) + TIME_LIMIT_MINUTES.minutes()
}
