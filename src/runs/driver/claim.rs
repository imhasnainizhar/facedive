//! From a plan's slot to its run. A slot that cannot start gets its row too, with the reason (BR-RUN-02).

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::time_limit_of;
use crate::models::{Run, RunPlan, RunState, User};
use crate::planner;
use crate::runs::clock::{self, Schedule, Slot};
use crate::runs::reason::Reason;

/// How late a slot may still start (BR-RUN-16).
pub(super) const LATE_MINUTES: i64 = 60;

/// Claims every slot that has come. A plan that cannot be claimed is reported and does not hold up the others.
pub async fn claim_due() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let due: Vec<RunPlan> = RunPlan::query()
        .filter(RunPlan::next_at.le(now) & RunPlan::deleted_at.is_null())
        .order_by(RunPlan::next_at)
        .get()
        .await?;

    for plan in due {
        if let Err(error) = claim(plan.id).await {
            laravel::report(error);
        }
    }

    Ok(())
}

/// The rows of the slots and the new `next_at` are stored together, with the plan locked, so two servers cannot both
/// claim (BR-RUN-03).
async fn claim(plan_id: Uuid) -> laravel::Result<()> {
    db::transaction(async |_| {
        let now = laravel::now().timestamp();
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
        let schedule = Schedule {
            first_on: plan.first_on,
            start_minute: plan.start_minute,
            repeats: plan.repeats,
        };

        let mut next = plan.next_on.zip(plan.next_at).map(|(on, at)| Slot { on, at });
        while let Some(slot) = next.filter(|slot| slot.at <= now) {
            if !take(&plan, slot, now).await? {
                break;
            }
            next = clock::next_slot_after(&schedule, &zone, slot.at)?;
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
async fn take(plan: &RunPlan, slot: Slot, now: Timestamp) -> laravel::Result<bool> {
    let refused = if slot.at + LATE_MINUTES.minutes() < now {
        Some(Reason::Missed)
    } else {
        match newest_live_run(plan).await? {
            // Left over from before the server was off. The next steps end it, which is not worth failing this slot for.
            Some(run) if time_limit_of(&run) <= now => return Ok(false),
            Some(_) => Some(Reason::Overlap),
            None => None,
        }
    };

    let stored = db::transaction(async |_| {
        create!(Run {
            user_id: plan.user_id,
            plan_id: plan.id,
            slot_on: Some(slot.on),
            starts_at: slot.at,
            title: &plan.title,
            instructions: &plan.instructions,
            power: plan.power,
            model: plan.model.clone(),
            routine_id: plan.routine_id,
            spend_limit_cents: plan.spend_limit_cents,
            state: if refused.is_some() {
                RunState::Failed
            } else {
                RunState::Starting
            },
            reason: refused,
            finished_at: refused.map(|_| now),
            check_at: refused.is_none().then_some(now),
        })
        .await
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
