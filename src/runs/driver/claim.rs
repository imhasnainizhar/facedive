//! From a plan's slot to its run. A slot that cannot start gets its row too, with the reason (BR-RUN-02).

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::{LATE_MINUTES, opening, step, time_limit_of};
use crate::models::{Feature, Run, RunPlan, RunState, User};
use crate::planner;
use crate::runs::clock::{self, Schedule, Slot};
use crate::runs::plans::Snapshot;
use crate::runs::reason::Reason;
use crate::runs::{money, now, power};

/// Claims every slot that has come. A plan that cannot be claimed is reported and does not hold up the others.
pub async fn claim_due() -> laravel::Result<()> {
    let now = now();
    let due: Vec<RunPlan> = RunPlan::query()
        .filter(RunPlan::next_at.le(now) & RunPlan::deleted_at.is_null())
        .order_by(RunPlan::next_at)
        .get()
        .await?;

    for plan in due {
        // Boxed, as the hold below: a claim nests transactions, and a debug build builds the whole of it on the stack.
        if let Err(error) = Box::pin(claim(plan.id)).await {
            laravel::report(error);
        }
    }

    Ok(())
}

/// The rows of the slots and the new `next_at` are stored together, with the plan locked, so two servers cannot both
/// claim (BR-RUN-03).
async fn claim(plan_id: Uuid) -> laravel::Result<()> {
    db::transaction(async |_| {
        let now = now();
        let Some(mut plan) = RunPlan::query()
            .filter(RunPlan::id.eq(plan_id) & RunPlan::next_at.le(now) & RunPlan::deleted_at.is_null())
            .lock_for_update()
            .skip_locked()
            .first()
            .await?
        else {
            return Ok(());
        };
        let owner = User::find(plan.user_id).await?.or_abort(404)?;
        let zone = planner::zone(&owner);
        let schedule = Schedule::from(&plan);

        let mut next = plan.next_on.zip(plan.next_at).map(|(on, at)| Slot { on, at });
        while let Some(slot) = next.filter(|slot| slot.at <= now) {
            if !take(&plan, &owner, slot, now).await? {
                break;
            }
            next = clock::next_slot_after(&schedule, &zone, slot.at)?;
            // After a move to a zone further west, the day just claimed has a second, later moment.
            while let Some(same_day) = next.filter(|next| next.on <= slot.on) {
                next = clock::next_slot_after(&schedule, &zone, same_day.at)?;
            }
        }

        update!(plan {
            next_on: next.map(|slot| slot.on),
            next_at: next.map(|slot| slot.at),
        })
        .await
    })
    .await
}

/// Stores the run of a slot, or nothing when the slot is taken, as a cancelled day is. `false` when the slot must wait.
async fn take(plan: &RunPlan, owner: &User, slot: Slot, now: Timestamp) -> laravel::Result<bool> {
    let refused = if !owner.can(Feature::Runs) {
        Some(Reason::NeedsPro)
    } else if slot.at + LATE_MINUTES.minutes() < now {
        Some(Reason::Missed)
    } else {
        match newest_live_run(plan).await? {
            // Left over from before the server was off. The next steps end it, which is not worth failing this slot for,
            // unless the provider does not confirm the stop: then it may be going for a long time yet.
            Some(run) if time_limit_of(&run) <= now && !step::stop_drags_on(&run, now) => return Ok(false),
            Some(_) => Some(Reason::Overlap),
            None if !power::offers(plan.power, plan.model.as_deref().unwrap_or_default()) => Some(Reason::ModelGone),
            None => None,
        }
    };

    let (state, check_at) = match refused {
        Some(_) => (RunState::Failed, None),
        None => {
            let (state, check_at) = opening(plan.power, slot.at);
            (state, Some(check_at))
        }
    };

    let stored = db::transaction(async |_| {
        let mut run = create!(Run {
            user_id: plan.user_id,
            plan_id: plan.id,
            slot_on: Some(slot.on),
            starts_at: slot.at,
            state,
            reason: refused,
            finished_at: refused.map(|_| now),
            check_at,
            ..Snapshot::from(plan)
        })
        .await?;
        if refused.is_none() && !Box::pin(money::hold(&run)).await? {
            update!(run {
                state: RunState::Failed,
                reason: Some(Reason::NoMoney),
                finished_at: Some(now),
                check_at: None::<Timestamp>,
            })
            .await?;
        }

        laravel::Result::Ok(())
    })
    .await;

    match stored {
        Err(error) if !db::is_unique_violation(&error) => Err(error),
        _ => Ok(true),
    }
}

async fn newest_live_run(plan: &RunPlan) -> laravel::Result<Option<Run>> {
    Run::query()
        .filter(Run::plan_id.eq(plan.id) & Run::check_at.is_not_null())
        .latest(Run::created_at)
        .first()
        .await
}
