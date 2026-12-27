//! One step of a run: take the lease, ask the provider a little, store what it said if the lease still holds.

use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::task;
use laravel::time::Timestamp;

use super::{LATE_MINUTES, PROMPT_STOP_MINUTES, START_MINUTES, STEP_SECONDS, STOP_MINUTES, time_limit_of};
use crate::agent::meter;
use crate::models::{PowerKind, Run, RunState};
use crate::runs::power::{Power, Seen, Trouble};
use crate::runs::reason::Reason;
use crate::runs::{money, now};

const LEASE_SECONDS: i64 = 60;
const ASK_SECONDS: i64 = 25;
/// How long the provider may take to show work whose answer was lost.
const ARRIVAL_SECONDS: i64 = 30;

// A step asks the provider for two things at most, and no call may still be under way when the lease runs out.
const _: () = assert!(2 * ASK_SECONDS <= STEP_SECONDS && STEP_SECONDS < LEASE_SECONDS);
const _: () = assert!(ASK_SECONDS < ARRIVAL_SECONDS);

/// Whatever the clock says, a provider is asked this often before we give up: after a night asleep, a computer has
/// the time before it has the network.
const LEAST_TRIES: i16 = 5;
const RETRY_SECONDS: [i64; 4] = [5, 10, 20, 30];
const FAST_POLL_SECONDS: i64 = 5;
const SLOW_POLL_SECONDS: i64 = 15;
const FAST_POLL_MINUTES: i64 = 5;
const SLOW_STOP_SECONDS: i64 = 30;

/// Takes the lease of the run that has waited longest, or `None` when nothing is due.
pub async fn lease_next() -> laravel::Result<Option<Run>> {
    lease_among(&[PowerKind::Claude, PowerKind::Openai]).await
}

/// Like `lease_next`, but passes over the runs whose work was sent to a provider that is not in `followable`.
pub(super) async fn lease_among(followable: &[PowerKind]) -> laravel::Result<Option<Run>> {
    // A routine that was fired is not followed: its last step asks nobody.
    let leasable: Vec<PowerKind> = followable.iter().copied().chain([PowerKind::ClaudeApp]).collect();

    db::transaction(async |_| {
        let now = now();
        let due = Run::query().filter(
            Run::check_at.le(now)
                & (Run::lease_until.is_null() | Run::lease_until.le(now))
                & (Run::sent_at.is_null() | Run::power.is_in(leasable.clone())),
        );

        let Some(mut run) = due
            .order_by(Run::check_at)
            .lock_for_update()
            .skip_locked()
            .first()
            .await?
        else {
            return Ok(None);
        };

        update!(run {
            lease_until: Some(now + LEASE_SECONDS.seconds())
        })
        .await?;

        Ok(Some(run))
    })
    .await
}

/// A provider that takes too long has not told us how it went.
async fn in_time<T>(asked: impl Future<Output = Result<T, Trouble>>) -> Result<T, Trouble> {
    task::timeout(ASK_SECONDS.seconds(), asked)
        .await
        .unwrap_or(Err(Trouble::Unknown))
}

/// Moves a run that is carried out in a session one step on, from making the session to its end.
pub async fn follow(run: Run, power: &impl Power) -> laravel::Result<()> {
    if let Some((state, reason)) = ends_unasked(&run) {
        return end(&run, state, reason).await;
    }

    match (run.state, &run.session_id, run.sent_at) {
        (RunState::Starting, None, _) => prepare(&run, power).await,
        (RunState::Starting, Some(_), None) => send(&run, power).await,
        (RunState::Starting, Some(_), Some(sent_at)) => confirm(&run, sent_at, power).await,
        _ => look(&run, power).await,
    }
}

/// Fires a routine, once. After an answer that leaves doubt it is never fired again (BR-RUN-03).
pub async fn hand_over(
    run: Run,
    fire: impl AsyncFnOnce(&Run) -> Result<Option<String>, Trouble>,
) -> laravel::Result<()> {
    if let Some((state, reason)) = ends_unasked(&run) {
        return end(&run, state, reason).await;
    }
    let Some(run) = about_to_send(&run).await? else {
        return Ok(());
    };

    match in_time(fire(&run)).await {
        Ok(url) => {
            release(&run, |run| {
                run.url = url;
                run.started_at = run.sent_at;
                finish(run, RunState::HandedOver, None);
            })
            .await
        }
        Err(Trouble::No(reason)) => fail(&run, reason).await,
        Err(Trouble::Later) => try_later(&run).await,
        Err(Trouble::Unknown) => fail(&run, Reason::UnknownStart).await,
    }
}

/// Stands in for a power that could not be built, so such a run fails, waits and gives up by the same rules.
pub(super) struct NoPower(pub Trouble);

impl Power for NoPower {
    async fn find(&self, _: &Run) -> Result<Option<String>, Trouble> {
        Err(self.0)
    }

    async fn prepare(&self, _: &Run) -> Result<String, Trouble> {
        Err(self.0)
    }

    async fn was_sent(&self, _: &Run) -> Result<bool, Trouble> {
        Err(self.0)
    }

    async fn send(&self, _: &Run) -> Result<(), Trouble> {
        Err(self.0)
    }

    async fn look(&self, _: &Run) -> Result<Seen, Trouble> {
        Err(self.0)
    }

    async fn stop(&self, _: &Run) -> Result<(), Trouble> {
        Err(self.0)
    }
}

/// The end of a starting run that no provider needs to be asked about.
fn ends_unasked(run: &Run) -> Option<(RunState, Option<Reason>)> {
    if run.state != RunState::Starting {
        return None;
    }
    if run.sent_at.is_some() {
        // The step that fired this routine never told how it went.
        return (run.power == PowerKind::ClaudeApp).then_some((RunState::Failed, Some(Reason::UnknownStart)));
    }
    if run.stop_requested_at.is_some() {
        return Some((RunState::Stopped, None));
    }
    if run.starts_at + LATE_MINUTES.minutes() < now() {
        return Some((RunState::Failed, Some(Reason::Missed)));
    }

    None
}

/// An empty session does no work, so when an answer was lost and `find` sees nothing, making another does no harm.
async fn prepare(run: &Run, power: &impl Power) -> laravel::Result<()> {
    let session = match in_time(power.find(run)).await {
        Ok(Some(id)) => Ok(id),
        Ok(None) => in_time(power.prepare(run)).await,
        Err(trouble) => Err(trouble),
    };

    match session {
        Ok(id) => {
            release(run, |run| {
                run.url = page_of(run.power, &id);
                run.session_id = Some(id);
                run.check_at = Some(now());
            })
            .await
        }
        Err(Trouble::No(reason)) => fail(run, reason).await,
        Err(Trouble::Later | Trouble::Unknown) => try_later(run).await,
    }
}

async fn send(run: &Run, power: &impl Power) -> laravel::Result<()> {
    let Some(run) = about_to_send(run).await? else {
        return Ok(());
    };

    match in_time(power.send(&run)).await {
        Ok(()) => release(&run, set_running).await,
        Err(Trouble::No(reason)) => end_unsent(&run, RunState::Failed, Some(reason)).await,
        Err(Trouble::Later) => try_later(&run).await,
        Err(Trouble::Unknown) => release(&run, ask_again).await,
    }
}

/// Stores that the work is about to leave. `None` when it must not: the lease was lost, or a stop was asked for after it
/// was taken, which the next step then deals with.
async fn about_to_send(run: &Run) -> laravel::Result<Option<Run>> {
    let noted = note(run, |run| {
        if run.stop_requested_at.is_none() {
            run.sent_at = Some(now());
        }
    });
    let Some(run) = noted.await? else {
        return Ok(None);
    };

    if run.stop_requested_at.is_some() {
        release(&run, |run| run.check_at = Some(now())).await?;
        return Ok(None);
    }

    Ok(Some(run))
}

/// The work was sent but its answer never came: the provider says whether it arrived. A refusal to say so, as with a
/// key that no longer works, tells nothing about the work, so it counts as no answer (BR-RUN-31).
async fn confirm(run: &Run, sent_at: Timestamp, power: &impl Power) -> laravel::Result<()> {
    match in_time(power.was_sent(run)).await {
        Ok(true) => release(run, set_running).await,
        Ok(false) if sent_at + ARRIVAL_SECONDS.seconds() <= now() => {
            if run.stop_requested_at.is_some() {
                end_unsent(run, RunState::Stopped, None).await
            } else if gave_up(run, run.created_at, START_MINUTES) {
                end_unsent(run, RunState::Failed, Some(Reason::Unavailable)).await
            } else {
                send(run, power).await
            }
        }
        Err(_) if run.stop_requested_at.is_some() => interrupt(run, run.state, power).await,
        Err(_) if gave_up(run, sent_at, START_MINUTES) => fail(run, Reason::UnknownStart).await,
        _ => release(run, ask_again).await,
    }
}

/// A refusal to show the session counts as no answer, so it does not end the run (BR-RUN-31).
async fn look(run: &Run, power: &impl Power) -> laravel::Result<()> {
    let seen = in_time(power.look(run)).await;
    // An interrupted session can end like one that finished, so what we did decides.
    let interrupted = run.interrupts > 0;

    let (state, answered) = match seen {
        Ok(Seen::Done { result, cost_cents }) => {
            let (state, reason) = if interrupted {
                stopped(run)
            } else {
                (RunState::Done, None)
            };
            return close(run, state, reason, Some(result), cost_cents).await;
        }
        Ok(Seen::Failed {
            reason,
            result,
            cost_cents,
        }) => {
            let (state, reason) = if interrupted {
                stopped(run)
            } else {
                (RunState::Failed, Some(reason))
            };
            return close(run, state, reason, result, cost_cents).await;
        }
        Ok(Seen::Stopped { result, cost_cents }) => {
            let (state, reason) = stopped(run);
            return close(run, state, reason, result, cost_cents).await;
        }
        Ok(Seen::Working) => (RunState::Running, true),
        Ok(Seen::Waiting) => (RunState::Waiting, true),
        Err(_) => (run.state, false),
    };

    if run.stop_requested_at.is_some() {
        return interrupt(run, state, power).await;
    }

    let now = now();
    let too_long = time_limit_of(run) <= now;
    release(run, |run| {
        run.state = state;
        if too_long && (answered || run.tries >= LEAST_TRIES) {
            // The person may have pressed Stop during this step: then it is their stop.
            if run.stop_requested_at.is_none() {
                run.stop_requested_at = Some(now);
                run.timed_out = true;
            }
            run.check_at = Some(now);
            run.tries = 0;
        } else {
            run.check_at = Some(next_look(run, pace(run, now)));
            run.tries = if answered { 0 } else { run.tries.saturating_add(1) };
        }
    })
    .await
}

/// Sent again at every step until the provider shows an end: one interrupt can be lost, and more do no harm.
async fn interrupt(run: &Run, state: RunState, power: &impl Power) -> laravel::Result<()> {
    if stop_gave_up(run, now()) {
        return fail(run, Reason::StopUnconfirmed).await;
    }

    let noted = note(run, |run| {
        run.state = state;
        run.interrupts = run.interrupts.saturating_add(1);
    });
    let Some(run) = noted.await? else {
        return Ok(());
    };
    // Whether it worked shows at the next look, not in this answer.
    let _ = in_time(power.stop(&run)).await;

    release(&run, |run| {
        let wait = if stop_drags_on(run, now()) {
            SLOW_STOP_SECONDS
        } else {
            FAST_POLL_SECONDS
        };
        run.check_at = Some(next_look(run, wait));
    })
    .await
}

/// How a stopped run ends: by itself when the person asked, with the reason when its hour was over.
fn stopped(run: &Run) -> (RunState, Option<Reason>) {
    (RunState::Stopped, run.timed_out.then_some(Reason::TimeLimit))
}

/// `seconds` after this step began, less a second. Counted from its end, the moment would fall just behind the tick that
/// should look, and the run would wait for the one after it. After a slow step it is still a second away, so the provider
/// is not asked again at once. Only for a run whose lease this step still holds.
fn next_look(run: &Run, seconds: i64) -> Timestamp {
    let began = run
        .lease_until
        .map_or_else(now, |until| until - LEASE_SECONDS.seconds());

    (began + (seconds - 1).seconds()).max(now() + 1.second())
}

fn pace(run: &Run, now: Timestamp) -> i64 {
    let fresh = run
        .started_at
        .is_some_and(|started| now < started + FAST_POLL_MINUTES.minutes());

    if fresh || run.stop_requested_at.is_some() {
        FAST_POLL_SECONDS
    } else {
        SLOW_POLL_SECONDS
    }
}

fn gave_up(run: &Run, since: Timestamp, minutes: i64) -> bool {
    run.tries >= LEAST_TRIES && since + minutes.minutes() <= now()
}

fn stop_gave_up(run: &Run, now: Timestamp) -> bool {
    stop_is_older_than(run, STOP_MINUTES, now)
}

/// Whether the provider has not confirmed a stop in good time, and is still being asked.
pub(super) fn stop_drags_on(run: &Run, now: Timestamp) -> bool {
    stop_is_older_than(run, PROMPT_STOP_MINUTES, now) && !stop_gave_up(run, now)
}

fn stop_is_older_than(run: &Run, minutes: i64, now: Timestamp) -> bool {
    run.interrupts >= LEAST_TRIES
        && run
            .stop_requested_at
            .is_some_and(|asked_at| asked_at + minutes.minutes() <= now)
}

/// For a run without work under way: the work was put off, or the answer about an empty session was.
async fn try_later(run: &Run) -> laravel::Result<()> {
    if gave_up(run, run.created_at, START_MINUTES) {
        return end_unsent(run, RunState::Failed, Some(Reason::Unavailable)).await;
    }

    release(run, |run| {
        run.sent_at = None;
        ask_again(run);
    })
    .await
}

fn ask_again(run: &mut Run) {
    let waits = usize::try_from(run.tries)
        .unwrap_or_default()
        .min(RETRY_SECONDS.len() - 1);
    let seconds = if run.stop_requested_at.is_some() {
        FAST_POLL_SECONDS
    } else {
        RETRY_SECONDS[waits]
    };

    run.check_at = Some(now() + seconds.seconds());
    run.tries = run.tries.saturating_add(1);
}

fn set_running(run: &mut Run) {
    run.state = RunState::Running;
    run.started_at = run.sent_at;
    run.check_at = Some(next_look(run, FAST_POLL_SECONDS));
    run.tries = 0;
}

fn finish(run: &mut Run, state: RunState, reason: Option<Reason>) {
    run.state = state;
    run.reason = reason;
    run.finished_at = Some(now());
    run.check_at = None;
}

async fn fail(run: &Run, reason: Reason) -> laravel::Result<()> {
    end(run, RunState::Failed, Some(reason)).await
}

pub(super) async fn end(run: &Run, state: RunState, reason: Option<Reason>) -> laravel::Result<()> {
    release(run, |run| finish(run, state, reason)).await
}

/// The end of a run whose work certainly never arrived, although it was about to be sent: it costs nothing.
async fn end_unsent(run: &Run, state: RunState, reason: Option<Reason>) -> laravel::Result<()> {
    release(run, |run| {
        run.sent_at = None;
        finish(run, state, reason);
    })
    .await
}

async fn close(
    run: &Run,
    state: RunState,
    reason: Option<Reason>,
    result: Option<String>,
    cost_cents: Option<i32>,
) -> laravel::Result<()> {
    release(run, |run| {
        run.result = result;
        run.cost_cents = cost_cents;
        finish(run, state, reason);
    })
    .await
}

/// Stores a change in the middle of a step and keeps the lease. `None` when the lease was lost: the step must end.
async fn note(held: &Run, change: impl FnOnce(&mut Run) + Send) -> laravel::Result<Option<Run>> {
    store(held, change).await
}

/// Stores what a step found and gives the lease back.
async fn release(held: &Run, change: impl FnOnce(&mut Run) + Send) -> laravel::Result<()> {
    store(held, |run| {
        change(run);
        run.lease_until = None;
    })
    .await?;

    Ok(())
}

/// Changes the row as it is now, and only while `held` still has its lease: a step that was away for too long must not
/// overwrite what the next one found, nor forget a stop asked for meanwhile.
async fn store(held: &Run, change: impl FnOnce(&mut Run) + Send) -> laravel::Result<Option<Run>> {
    db::transaction(async |_| {
        let Some(mut run) = Run::query()
            .filter(Run::id.eq(held.id) & Run::lease_until.eq(held.lease_until))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(None);
        };

        let mut next = run.clone();
        change(&mut next);
        let has_ended = run.state.is_live() && !next.state.is_live();
        if has_ended {
            next.reason = next.reason.map(|reason| money::reason_shown(next.power, reason));
        }
        update!(run {
            state: next.state,
            session_id: next.session_id,
            url: next.url,
            sent_at: next.sent_at,
            stop_requested_at: next.stop_requested_at,
            timed_out: next.timed_out,
            interrupts: next.interrupts,
            result: next.result,
            reason: next.reason,
            cost_cents: next.cost_cents,
            started_at: next.started_at,
            finished_at: next.finished_at,
            check_at: next.check_at,
            lease_until: next.lease_until,
            tries: next.tries,
        })
        .await?;
        if has_ended {
            // Boxed: every step of a run carries the size of this future.
            Box::pin(money::settle(&run)).await?;
        }

        Ok(Some(run))
    })
    .await
}

/// The provider's own page of a session, where it has one. A run on Facedive's keys gets none: the person cannot sign in
/// to that account.
fn page_of(power: PowerKind, session_id: &str) -> Option<String> {
    (power == PowerKind::Claude && !meter::is_on())
        .then(|| format!("https://platform.claude.com/workspaces/default/agents/sessions/{session_id}"))
}
