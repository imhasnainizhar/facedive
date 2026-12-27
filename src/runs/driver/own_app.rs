//! Work in the person's own app: every change of state of an `own_app` run (docs/architecture/connector.md). The app
//! comes for the work and sends its result, so no provider is called.

use std::collections::HashMap;

use laravel::db::{self, Builder, Transaction};
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use super::{opening, step};
use crate::models::{Connection, PowerKind, Run, RunPlan, RunState, User};
use crate::runs::now;
use crate::runs::reason::Reason;

/// How long work is offered, from the run's time (BR-CON-19).
const OFFER_MINUTES: i64 = 120;
/// How long the app has to send its result before the run counts as handed over (BR-CON-19).
const REPLY_MINUTES: i64 = 60;

/// What became of a result that an app sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Saved,
    /// The same result again, as after a lost answer.
    AlreadySaved,
    /// Refused: the run keeps its first result.
    HasAnother,
    /// Refused: the person stopped the run.
    Stopped,
    /// Refused: this connection did not take such a run.
    NotTaken,
}

/// When the offer of a run planned for `starts_at` ends.
pub fn offer_ends(starts_at: Timestamp) -> Timestamp {
    starts_at + OFFER_MINUTES.minutes()
}

fn offered_to(user: &User, now: Timestamp) -> Builder<Run> {
    Run::query().filter(
        Run::user_id.eq(user.id)
            & Run::power.eq(PowerKind::OwnApp)
            & Run::state.eq(RunState::Offered)
            & Run::check_at.gt(now),
    )
}

/// How many runs an app of the person could take now.
pub async fn waiting_for(user: &User) -> laravel::Result<u64> {
    offered_to(user, now()).count().await
}

/// Gives the connection the person's oldest offered run, once: a row that another app is taking is passed over. A
/// connection that has ended meanwhile gets nothing.
pub async fn take_offered(user: &User, connection_id: Uuid) -> laravel::Result<Option<Run>> {
    db::transaction(async |_| {
        // Held until the run is taken, so that `hand_over` finds it when the connection ends at this moment.
        let live = Connection::query()
            .filter(Connection::id.eq(connection_id) & Connection::ended_at.is_null())
            .lock_for_update()
            .first()
            .await?;
        if live.is_none() {
            return Ok(None);
        }

        let now = now();
        let Some(mut run) = offered_to(user, now)
            .order_by(Run::starts_at)
            .order_by(Run::id)
            .lock_for_update()
            .skip_locked()
            .first()
            .await?
        else {
            return Ok(None);
        };

        update!(run {
            state: RunState::Running,
            connection_id: Some(connection_id),
            started_at: Some(now),
            check_at: Some(now + REPLY_MINUTES.minutes()),
            lease_until: None::<Timestamp>,
        })
        .await?;

        Ok(Some(run))
    })
    .await
}

/// Keeps the result of a run that this connection took, also after the run was shown as handed over (BR-CON-21).
/// `reason` is set when the work failed.
pub async fn finish(
    user: &User,
    connection_id: Uuid,
    run_id: Uuid,
    result: &str,
    reason: Option<Reason>,
) -> laravel::Result<Finish> {
    let state = if reason.is_some() {
        RunState::Failed
    } else {
        RunState::Done
    };

    db::transaction(async |_| {
        let Some(mut run) = Run::query()
            .filter(Run::id.eq(run_id) & Run::user_id.eq(user.id) & Run::connection_id.eq(connection_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Finish::NotTaken);
        };

        match run.state {
            RunState::Running | RunState::HandedOver => {}
            RunState::Stopped => return Ok(Finish::Stopped),
            _ if run.state == state && run.result.as_deref() == Some(result) => return Ok(Finish::AlreadySaved),
            _ => return Ok(Finish::HasAnother),
        }

        update!(run {
            state,
            reason,
            result: Some(result.to_owned()),
            finished_at: Some(now()),
            check_at: None::<Timestamp>,
            lease_until: None::<Timestamp>,
        })
        .await?;

        Ok(Finish::Saved)
    })
    .await
}

/// Shows the unfinished runs of a connection as handed over, because no result can come any more (BR-CON-24). Call it
/// in the transaction that ends the connection, after `ended_at` is written: that holds back an app taking work.
pub async fn hand_over(_tx: &mut Transaction<'_>, connection_id: Uuid) -> laravel::Result<()> {
    update!(Run::query().filter(Run::connection_id.eq(connection_id) & Run::state.is_in(RunState::LIVE)) {
        state: RunState::HandedOver,
        finished_at: Some(now()),
        check_at: None::<Timestamp>,
        lease_until: None::<Timestamp>,
    })
    .await?;

    Ok(())
}

/// How many runs each of these connections has taken and not finished; one without any is left out.
pub async fn under_way(connections: &[Connection]) -> laravel::Result<HashMap<Uuid, u64>> {
    let ids: Vec<Uuid> = connections.iter().map(|connection| connection.id).collect();
    let runs = Run::query()
        .filter(Run::connection_id.is_in(ids) & Run::state.is_in(RunState::LIVE))
        .get()
        .await?;

    let mut counts = HashMap::new();
    for connection_id in runs.iter().filter_map(|run| run.connection_id) {
        *counts.entry(connection_id).or_default() += 1;
    }

    Ok(counts)
}

/// Whether the app that took the run is disconnected, so that no result can come (BR-CON-24).
pub async fn app_gone(run: &Run) -> laravel::Result<bool> {
    let Some(connection_id) = run.connection_id else {
        return Ok(false);
    };

    let live = Connection::query()
        .filter(Connection::id.eq(connection_id) & Connection::ended_at.is_null())
        .exists()
        .await?;

    Ok(!live)
}

/// Ends work whose time ran out: offered and never taken, or taken and never answered (BR-CON-19). Nobody is asked,
/// because only the app knows how it went.
pub(super) async fn expire(run: Run) -> laravel::Result<()> {
    if run.state == RunState::Offered {
        step::end(&run, RunState::Failed, Some(Reason::NotPickedUp)).await
    } else {
        step::end(&run, RunState::HandedOver, None).await
    }
}

/// Takes back the work of a plan that waits for the person's own app, on `day` or altogether. `false` when none waits:
/// work an app has taken goes on. An app taking it at this moment holds the row, so one of the two happens. `at` is
/// kept as the moment of the stop, by which `plans` knows for an Undo what a cancelled plan took back.
pub async fn withdraw_offers(plan: &RunPlan, day: Option<Date>, at: Timestamp) -> laravel::Result<bool> {
    let mut offers = Run::query().filter(Run::plan_id.eq(plan.id) & Run::state.eq(RunState::Offered));
    if let Some(day) = day {
        offers = offers.filter(Run::slot_on.eq(day));
    }

    Ok(stop_at_once(offers, at).await? > 0)
}

/// Undoes `withdraw_offers` for one run: it is on offer again until the time it would have been.
pub async fn offer_again(mut run: Run) -> laravel::Result<()> {
    let (state, check_at) = opening(run.power, run.starts_at);

    update!(run {
        state,
        stop_requested_at: None::<Timestamp>,
        finished_at: None::<Timestamp>,
        check_at: Some(check_at),
    })
    .await
}

/// Stops a run without asking anybody, because nobody can be asked to stop the app (BR-CON-22).
pub(super) async fn stop(run: &Run) -> laravel::Result<()> {
    stop_at_once(
        Run::query().filter(Run::id.eq(run.id) & Run::state.is_in(RunState::LIVE)),
        now(),
    )
    .await
    .map(drop)
}

async fn stop_at_once(runs: Builder<Run>, at: Timestamp) -> laravel::Result<u64> {
    update!(runs {
        state: RunState::Stopped,
        stop_requested_at: Some(at),
        finished_at: Some(at),
        check_at: None::<Timestamp>,
        lease_until: None::<Timestamp>,
    })
    .await
}
