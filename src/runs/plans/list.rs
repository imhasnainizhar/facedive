//! The calendar read (BH-RUN-22).

use std::collections::HashSet;

use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::ToSpan;
use laravel::time::civil::Date;

use super::held_slot;
use crate::models::{Run, RunPlan, RunState, User};
use crate::planner;
use crate::runs::clock::{self, Schedule};

/// One line of the calendar: a run that is stored, or a slot that is coming and has no row yet.
pub enum Entry {
    Stored(Box<Run>),
    Coming {
        plan: Box<RunPlan>,
        on: Date,
        at: Timestamp,
    },
}

/// The runs of `from..=to` (the person's local days) by start: stored ones, and the slots coming from their plans.
pub async fn list(user: &User, from: Date, to: Date) -> laravel::Result<Vec<Entry>> {
    let zone = planner::zone(user);
    let first = clock::moment(from, 0, &zone)?;
    let end = clock::moment(to.checked_add(1.days())?, 0, &zone)?;

    let stored = Run::query()
        .filter(
            Run::user_id.eq(user.id)
                & Run::state.ne(RunState::Cancelled)
                & Run::starts_at.ge(first)
                & Run::starts_at.lt(end),
        )
        .order_by(Run::starts_at)
        .get()
        .await?;
    // A slot that has a row is not coming; a cancelled one is not shown at all.
    let taken: HashSet<(Uuid, Date)> = Run::query()
        .filter(Run::user_id.eq(user.id) & Run::slot_on.between(from, to))
        .get()
        .await?
        .into_iter()
        .filter_map(|run| run.slot_on.map(|day| (run.plan_id, day)))
        .collect();

    let mut entries: Vec<(Timestamp, Entry)> = stored
        .into_iter()
        .map(|run| (run.starts_at, Entry::Stored(Box::new(run))))
        .collect();

    let plans = RunPlan::query()
        .filter(RunPlan::user_id.eq(user.id) & RunPlan::deleted_at.is_null())
        .get()
        .await?;
    let present = crate::runs::now();
    for plan in plans {
        let held = held_slot(&plan);
        for slot in clock::slots_between(&Schedule::from(&plan), &zone, from, to)? {
            if taken.contains(&(plan.id, slot.on)) {
                continue;
            }
            // The plan's own next slot stays listed at its stored moment until the driver claims it: it may be due
            // already, or keep its old moment after a change of time zone.
            let at = match held.filter(|held| held.on == slot.on) {
                Some(held) => held.at,
                None if slot.at > present => slot.at,
                None => continue,
            };
            entries.push((
                at,
                Entry::Coming {
                    plan: Box::new(plan.clone()),
                    on: slot.on,
                    at,
                },
            ));
        }
    }

    entries.sort_by_key(|(at, _)| *at);

    Ok(entries.into_iter().map(|(_, entry)| entry).collect())
}
