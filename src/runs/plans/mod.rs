//! The only code that creates, changes, cancels and restores what a person planned, and that starts a run by hand.
//! Handlers call it, so a plan changes by the same rules whoever asks.
//!
//! A plan's `next_on` and `next_at` are its next slot that has no row yet. A slot that has fallen due and is not yet
//! claimed stays that slot through every change except cancelling its day or giving the plan a new time (BR-RUN-02).

mod fields;
mod launch;
mod list;
mod snapshot;

use std::collections::HashSet;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{InvalidInput, Sometimes, Validate};

use crate::agent::refusal::conflict;
use crate::models::{PowerKind, Repeats, Run, RunPlan, RunState, User};
use crate::planner::{self, parse_id};
use crate::runs::clock::{self, Schedule, Slot};
use crate::runs::driver::{LATE_MINUTES, own_app};
use crate::runs::now;
use fields::Fields;
pub use fields::{EditRunPlan, NewRunPlan, RunKey};
pub use launch::{Started, again, start_now};
pub use list::{Entry, list};
pub use snapshot::Snapshot;

const PASSED: &str = "That time has passed. Choose a time that is still to come.";

pub enum Creation {
    Created(RunPlan),
    /// The key was used before with the same content: the plan it made, unchanged.
    Repeated(RunPlan),
    /// The key was used before with other content: the plan it made, so the person can turn the save into an edit.
    Differs(RunPlan),
}

/// For an Undo that comes too late: the slot can no longer start (BR-RUN-16), or its offer is over (BR-CON-19).
fn time_passed() -> laravel::Error {
    conflict(
        "time_passed",
        "The time of this run has passed, so it cannot be brought back. Plan it again for a later time.",
    )
}

fn still_running() -> laravel::Error {
    conflict(
        "still_running",
        "An earlier run of this plan is still going. Try again when it has ended.",
    )
}

fn no_app() -> laravel::Error {
    conflict("no_app", "Connect an app first, in Settings > Connected apps.")
}

/// Whether a slot at `at` may no longer start (BR-RUN-16).
fn too_late(at: Timestamp) -> bool {
    at + LATE_MINUTES.minutes() < now()
}

/// Whether work withdrawn from the person's own app would no longer be on offer.
fn offer_over(run: &Run) -> bool {
    own_app::offer_ends(run.starts_at) <= now()
}

fn past_error() -> laravel::Error {
    let mut errors = InvalidInput::new();
    errors.add("firstOn", PASSED);

    errors.into()
}

/// The slot the plan points at: the first one without a row when it was last worked out.
fn held_slot(plan: &RunPlan) -> Option<Slot> {
    plan.next_on.zip(plan.next_at).map(|(on, at)| Slot { on, at })
}

/// The first slot of the plan that has no row in `runs` (a claimed day or a cancelled one) and is still to come, or is
/// `held`: a slot that is due and not yet claimed, or one whose new moment in a changed time zone has already passed
/// and so keeps its old one (BR-RUN-11). A held slot whose moment is still to come follows the person's clock.
async fn next_unclaimed(
    plan: &RunPlan,
    schedule: &Schedule,
    zone: &TimeZone,
    held: Option<Slot>,
) -> laravel::Result<Option<Slot>> {
    let present = now();
    let first_day = present.to_zoned_datetime(zone.clone()).date().checked_sub(2.days())?;
    let first_day = held.map_or(first_day, |slot| first_day.min(slot.on));
    let taken: HashSet<Date> = Run::query()
        .filter(Run::plan_id.eq(plan.id) & Run::slot_on.ge(first_day))
        .get()
        .await?
        .into_iter()
        .filter_map(|run| run.slot_on)
        .collect();

    let mut after = present;
    let mut coming = None;
    while let Some(slot) = clock::next_slot_after(schedule, zone, after)? {
        if !taken.contains(&slot.on) {
            coming = Some(slot);
            break;
        }
        after = slot.at;
    }

    let held =
        match held.filter(|slot| !taken.contains(&slot.on) && clock::falls_on(schedule, slot.on).unwrap_or(false)) {
            Some(slot) => {
                let fresh = clock::moment(slot.on, schedule.start_minute, zone)?;
                let at = if slot.at <= present || fresh <= present {
                    slot.at
                } else {
                    fresh
                };

                Some(Slot { on: slot.on, at })
            }
            None => None,
        };

    Ok([held, coming].into_iter().flatten().min_by_key(|slot| slot.at))
}

/// Points the plan at its next free slot again. Call it after anything that could move or take a slot.
async fn settle_next(user: &User, plan: &mut RunPlan, held: Option<Slot>) -> laravel::Result<()> {
    let next = next_unclaimed(plan, &Schedule::from(&*plan), &planner::zone(user), held).await?;
    let (next_on, next_at) = (next.map(|slot| slot.on), next.map(|slot| slot.at));

    update!(plan { next_on, next_at }).await
}

/// The plan, locked until the transaction ends, so an edit, a cancel and a claim cannot cross.
async fn lock(user: &User, id: &str, live_only: bool) -> laravel::Result<RunPlan> {
    let query = RunPlan::query().filter(RunPlan::user_id.eq(user.id) & RunPlan::id.eq(parse_id(id)?));
    let query = if live_only {
        query.filter(RunPlan::deleted_at.is_null())
    } else {
        query
    };

    query.lock_for_update().first().await?.or_abort(404)
}

pub async fn create(user: &User, input: &NewRunPlan) -> laravel::Result<Creation> {
    input.validate().await?;
    let fields = Fields {
        title: input.title.clone(),
        instructions: input.instructions.clone(),
        power: input.power,
        model: input.model.clone(),
        routine_id: input.routine_id,
        spend_limit_cents: input.spend_limit_cents,
        first_on: input.first_on,
        start_minute: input.start_minute,
        repeats: input.repeats,
    }
    .normalized();

    // The key comes first: a save whose answer was lost may be sent again after its time has passed or its routine is gone.
    if let Some(known) = known_key(user, input.key, &fields).await? {
        return Ok(known);
    }
    let fields = fields.checked(user).await?;

    let zone = planner::zone(user);
    let first = clock::first_slot(&fields.schedule(), &zone)?;
    if first.at <= now() {
        return Err(past_error());
    }

    // Its own savepoint inside a caller's transaction: a repeated key must not spoil the caller's.
    let plan = db::transaction(async |_| {
        create!(RunPlan {
            user: user,
            idempotency_key: input.key,
            title: &fields.title,
            instructions: &fields.instructions,
            power: fields.power,
            model: fields.model.clone(),
            routine_id: fields.routine_id,
            spend_limit_cents: fields.spend_limit_cents,
            first_on: fields.first_on,
            start_minute: fields.start_minute,
            repeats: fields.repeats,
            next_on: Some(first.on),
            next_at: Some(first.at),
        })
        .await
    })
    .await;

    match plan {
        Ok(plan) => Ok(Creation::Created(plan)),
        // The key was used after the look above: the same request arrived twice at once.
        Err(error) if db::is_unique_violation(&error) => match known_key(user, input.key, &fields).await? {
            Some(known) => Ok(known),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// The plan a key made, also when it was cancelled since: its key is used up all the same.
async fn plan_of_key(user: &User, key: Uuid) -> laravel::Result<Option<RunPlan>> {
    RunPlan::query()
        .filter(RunPlan::user_id.eq(user.id) & RunPlan::idempotency_key.eq(key))
        .first()
        .await
}

/// Whether a save whose answer was lost was stored. 404 for a key that made nothing.
pub async fn made_with(user: &User, key: &str) -> laravel::Result<RunPlan> {
    plan_of_key(user, parse_id(key)?).await?.or_abort(404)
}

/// What an earlier save with this key made: `None` for a key not seen. 404 for a plan that was cancelled since.
async fn known_key(user: &User, key: Uuid, fields: &Fields) -> laravel::Result<Option<Creation>> {
    let Some(plan) = plan_of_key(user, key).await? else {
        return Ok(None);
    };
    if plan.deleted_at.is_some() {
        return Err(laravel::abort(404));
    }

    Ok(Some(if fields.matches(&plan) {
        Creation::Repeated(plan)
    } else {
        Creation::Differs(plan)
    }))
}

/// 409 `already_started` for a run that does not repeat and has started.
pub async fn edit(user: &User, id: &str, input: &EditRunPlan) -> laravel::Result<RunPlan> {
    input.validate().await?;

    db::transaction(async |_| {
        let mut plan = lock(user, id, true).await?;

        if plan.repeats == Repeats::Never && slot_was_claimed(&plan).await? {
            return Err(conflict(
                "already_started",
                "This run has already started, so it can no longer be changed.",
            ));
        }

        let power = input.power.present().copied().unwrap_or(plan.power);
        let power_changed = power != plan.power;
        // What a power used to need does not carry over to another: the person chooses it again.
        let model = match &input.model {
            Sometimes::Present(model) => model.clone(),
            Sometimes::Missing if power_changed => None,
            Sometimes::Missing => plan.model.clone(),
        };
        let routine_id = match input.routine_id {
            Sometimes::Present(routine_id) => routine_id,
            Sometimes::Missing if power_changed => None,
            Sometimes::Missing => plan.routine_id,
        };
        let spend_limit_cents = match input.spend_limit_cents {
            Sometimes::Present(limit) => limit,
            Sometimes::Missing if power.uses_key() => plan.spend_limit_cents,
            Sometimes::Missing => None,
        };

        let fields = Fields {
            title: input.title.present().cloned().unwrap_or_else(|| plan.title.clone()),
            instructions: input
                .instructions
                .present()
                .cloned()
                .unwrap_or_else(|| plan.instructions.clone()),
            power,
            model,
            routine_id,
            spend_limit_cents,
            first_on: input.first_on.present().copied().unwrap_or(plan.first_on),
            start_minute: input.start_minute.present().copied().unwrap_or(plan.start_minute),
            repeats: input.repeats.present().copied().unwrap_or(plan.repeats),
        }
        .checked(user)
        .await?;

        let time_changed = Schedule::from(&plan) != fields.schedule();
        // Another minute takes the due slot away, and so does a schedule that no longer falls on its day.
        let held = held_slot(&plan).filter(|_| fields.start_minute == plan.start_minute);
        let next = next_unclaimed(&plan, &fields.schedule(), &planner::zone(user), held).await?;
        if next.is_none() && time_changed {
            return Err(past_error());
        }

        update!(plan {
            title: fields.title,
            instructions: fields.instructions,
            power: fields.power,
            model: fields.model,
            routine_id: fields.routine_id,
            spend_limit_cents: fields.spend_limit_cents,
            first_on: fields.first_on,
            start_minute: fields.start_minute,
            repeats: fields.repeats,
            next_on: next.map(|slot| slot.on),
            next_at: next.map(|slot| slot.at),
        })
        .await?;

        Ok(plan)
    })
    .await
}

/// Also takes back work of the plan that still waits for the person's own app.
pub async fn cancel(user: &User, id: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut plan = lock(user, id, true).await?;
        let now = now();
        own_app::withdraw_offers(&plan, None, now).await?;

        update!(plan { deleted_at: Some(now) }).await
    })
    .await
}

/// Also answers with a plan that is not cancelled, so a double click on Undo is harmless. A slot that passed less than
/// an hour ago comes back and starts late (BR-RUN-16). Work that was taken back from the person's own app is on offer
/// again until its two hours are over, unless they started another run meanwhile. 409 `time_passed` when an older one
/// was all the plan had.
pub async fn restore(user: &User, id: &str) -> laravel::Result<RunPlan> {
    db::transaction(async |_| {
        let mut plan = lock(user, id, false).await?;
        let held = held_slot(&plan);
        let mut lost = plan.deleted_at.is_some() && held.is_some_and(|slot| too_late(slot.at));
        let withdrawn = withdrawn_with(&plan).await?;

        update!(plan {
            deleted_at: None::<Timestamp>
        })
        .await?;
        settle_next(user, &mut plan, held.filter(|_| !lost)).await?;
        if let Some(run) = withdrawn {
            if offer_over(&run) {
                lost = true;
            } else if !has_live_run(&plan).await? {
                own_app::offer_again(run).await?;
            }
        }
        if lost && plan.next_at.is_none() {
            return Err(time_passed());
        }

        Ok(plan)
    })
    .await
}

/// The moment of one of the plan's days when a person may still act on it: in the future, or the plan's own slot that
/// the driver has not claimed yet. 404 for any other day.
fn actionable_at(plan: &RunPlan, day: Date, zone: &TimeZone) -> laravel::Result<Timestamp> {
    if !clock::falls_on(&Schedule::from(plan), day)? {
        return Err(laravel::abort(404));
    }
    let own = held_slot(plan).filter(|slot| slot.on == day);
    let at = match own {
        Some(slot) => slot.at,
        None => clock::moment(day, plan.start_minute, zone)?,
    };
    if at <= now() && own.is_none() {
        return Err(laravel::abort(404));
    }

    Ok(at)
}

/// 404 when `day` is neither a coming day of the plan nor one whose work still waits for an app, which is taken back. A
/// day that is already cancelled answers as done.
pub async fn cancel_day(user: &User, id: &str, day: &str) -> laravel::Result<()> {
    let day = parse_day(day)?;

    db::transaction(async |_| {
        let mut plan = lock(user, id, true).await?;
        if own_app::withdraw_offers(&plan, Some(day), now()).await? {
            return Ok(());
        }
        let at = actionable_at(&plan, day, &planner::zone(user))?;

        match run_of_slot(&plan, day).await? {
            Some(run) if run.state == RunState::Cancelled => return Ok(()),
            Some(_) => return Err(laravel::abort(404)),
            None => {}
        }

        create!(Run {
            user_id: plan.user_id,
            plan_id: plan.id,
            slot_on: Some(day),
            starts_at: at,
            state: RunState::Cancelled,
            finished_at: now(),
            ..Snapshot::from(&plan)
        })
        .await?;

        let held = held_slot(&plan);
        settle_next(user, &mut plan, held).await
    })
    .await
}

/// Also answers for a coming day that is not cancelled. 404 for a day that is not coming or already has a run. A day
/// that passed less than an hour ago comes back as due (BR-RUN-16); work that was taken back from the person's own app
/// is on offer again until its two hours are over. 409 `time_passed` for an older one, 409 `still_running` when another
/// run was started meanwhile.
pub async fn restore_day(user: &User, id: &str, day: &str) -> laravel::Result<RunPlan> {
    let day = parse_day(day)?;

    db::transaction(async |_| {
        let mut plan = lock(user, id, true).await?;
        let mut held = held_slot(&plan);

        match run_of_slot(&plan, day).await? {
            Some(run) if run.state == RunState::Cancelled => {
                if too_late(run.starts_at) {
                    return Err(time_passed());
                }
                if run.starts_at <= now() {
                    held = Some(Slot {
                        on: day,
                        at: run.starts_at,
                    });
                }
                run.delete().await?;
            }
            Some(run) if was_withdrawn(&run) => {
                if offer_over(&run) {
                    return Err(time_passed());
                }
                if has_live_run(&plan).await? {
                    return Err(still_running());
                }
                own_app::offer_again(run).await?;
            }
            Some(_) => return Err(laravel::abort(404)),
            None => {
                actionable_at(&plan, day, &planner::zone(user))?;
            }
        }

        settle_next(user, &mut plan, held).await?;

        Ok(plan)
    })
    .await
}

/// Locks the person's plans until the transaction ends. Whoever changes the person's row and their plans together takes
/// this first: a claim holds a plan and waits for the wallet, and a change of the subscription holds the wallet and
/// waits for the person's row.
pub async fn hold_all(user: &User) -> laravel::Result<Vec<RunPlan>> {
    RunPlan::query()
        .filter(RunPlan::user_id.eq(user.id) & RunPlan::deleted_at.is_null())
        .order_by(RunPlan::id)
        .lock_for_update()
        .get()
        .await
}

/// Works `next_at` of the person's plans out again after a change of time zone; a slot already claimed stays claimed,
/// and a coming slot whose new time has already passed keeps its old moment (BR-RUN-11).
pub async fn rezone(user: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        for mut plan in hold_all(user).await? {
            let held = held_slot(&plan);
            settle_next(user, &mut plan, held).await?;
        }

        Ok(())
    })
    .await
}

fn parse_day(day: &str) -> laravel::Result<Date> {
    day.parse().map_err(|_| laravel::abort(404))
}

async fn run_of_slot(plan: &RunPlan, day: Date) -> laravel::Result<Option<Run>> {
    Run::query()
        .filter(Run::plan_id.eq(plan.id) & Run::slot_on.eq(day))
        .first()
        .await
}

/// Whether the work was taken back before the person's own app took it.
fn was_withdrawn(run: &Run) -> bool {
    run.power == PowerKind::OwnApp && run.state == RunState::Stopped && run.started_at.is_none()
}

/// The work that was taken back when `plan` was cancelled, and not by a Stop before it.
async fn withdrawn_with(plan: &RunPlan) -> laravel::Result<Option<Run>> {
    let Some(cancelled_at) = plan.deleted_at else {
        return Ok(None);
    };
    let stopped_then = Run::query()
        .filter(Run::plan_id.eq(plan.id) & Run::stop_requested_at.eq(cancelled_at))
        .first()
        .await?;

    Ok(stopped_then.filter(was_withdrawn))
}

async fn has_live_run(plan: &RunPlan) -> laravel::Result<bool> {
    Run::query()
        .filter(Run::plan_id.eq(plan.id) & Run::state.is_in(RunState::LIVE))
        .exists()
        .await
}

/// Whether the slot of the plan's `first_on`, the only one a plan that does not repeat has, was claimed and not cancelled.
async fn slot_was_claimed(plan: &RunPlan) -> laravel::Result<bool> {
    Run::query()
        .filter(Run::plan_id.eq(plan.id) & Run::slot_on.eq(plan.first_on) & Run::state.ne(RunState::Cancelled))
        .exists()
        .await
}
