//! The only code that creates, changes, cancels and restores what a person planned, and that starts a run by hand.
//! Handlers call it, so a plan changes by the same rules whoever asks.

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
use crate::models::{ClaudeRoutine, PowerKind, Repeats, Run, RunPlan, RunState, User};
use crate::planner::{self, OUTSIDE_CALENDAR, parse_id};
use crate::runs::clock::{self, Schedule, Slot};

/// What a run through an API key may spend unless the person sets another limit (BR-RUN-30).
const DEFAULT_SPEND_LIMIT_CENTS: i32 = 200;
const STILL_RUNNING: &str = "An earlier run of this plan is still going. Try again when it has ended.";
const PASSED: &str = "That time has passed. Choose a time that is still to come.";

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewRunPlan {
    #[validate(required)]
    pub key: Uuid,
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(required, max_length(10000))]
    pub instructions: String,
    pub power: PowerKind,
    pub model: Option<String>,
    pub routine_id: Option<Uuid>,
    #[validate(min_value(10), max_value(5000))]
    pub spend_limit_cents: Option<i32>,
    pub first_on: Date,
    #[validate(min_value(0), max_value(1439))]
    pub start_minute: i16,
    pub repeats: Repeats,
}

/// An absent field is unchanged; an explicit `null` clears it.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct EditRunPlan {
    #[validate(required, max_length(200))]
    pub title: Sometimes<String>,
    #[validate(required, max_length(10000))]
    pub instructions: Sometimes<String>,
    pub power: Sometimes<PowerKind>,
    pub model: Sometimes<Option<String>>,
    pub routine_id: Sometimes<Option<Uuid>>,
    #[validate(min_value(10), max_value(5000))]
    pub spend_limit_cents: Sometimes<Option<i32>>,
    pub first_on: Sometimes<Date>,
    #[validate(min_value(0), max_value(1439))]
    pub start_minute: Sometimes<i16>,
    pub repeats: Sometimes<Repeats>,
}

/// The body of Run now and Again: the key makes a double click start one run (BR-RUN-14).
#[laravel::input]
#[validate(authenticated)]
pub struct RunKey {
    #[validate(required)]
    pub key: Uuid,
}

pub enum Creation {
    Created(RunPlan),
    /// The key was used before: the plan it made, unchanged.
    Repeated(RunPlan),
}

pub enum Started {
    Started(Run),
    /// The key was used before: the run it started.
    Repeated(Run),
}

/// One line of the calendar: a run that is stored, or a slot that is coming and has no row yet.
pub enum Entry {
    Stored(Box<Run>),
    Coming {
        plan: Box<RunPlan>,
        on: Date,
        at: Timestamp,
    },
}

/// What a plan holds, whole: a create or an edit builds one and `checked` settles it before anything is stored.
struct Fields {
    title: String,
    instructions: String,
    power: PowerKind,
    model: Option<String>,
    routine_id: Option<Uuid>,
    spend_limit_cents: Option<i32>,
    first_on: Date,
    start_minute: i16,
    repeats: Repeats,
}

impl Fields {
    fn schedule(&self) -> Schedule {
        Schedule {
            first_on: self.first_on,
            start_minute: self.start_minute,
            repeats: self.repeats,
        }
    }

    /// Checks the whole result, not only the fields that were sent (BR-RUN-09), and settles what a power needs. A power
    /// that is not ready may still be planned: only its own fields must be in order.
    async fn checked(mut self, user: &User) -> laravel::Result<Fields> {
        let mut errors = InvalidInput::new();

        self.title = self.title.trim().to_owned();
        self.instructions = self.instructions.trim().to_owned();
        if !(1..=200).contains(&self.title.chars().count()) {
            errors.add("title", "Give the run a title of 1 to 200 characters.");
        }
        if !(1..=10000).contains(&self.instructions.chars().count()) {
            errors.add("instructions", "Say what to do, in 1 to 10,000 characters.");
        }
        if !planner::in_calendar(self.first_on) {
            errors.add("firstOn", OUTSIDE_CALENDAR);
        }

        if self.power.uses_key() {
            self.model = self.model.map(|model| model.trim().to_owned());
            match self.model.as_deref() {
                None | Some("") => {
                    errors.add("model", "Choose a model.");
                }
                Some(model) if model.chars().count() > 100 => {
                    errors.add("model", "Use at most 100 characters.");
                }
                Some(_) => {}
            }
            if self.routine_id.is_some() {
                errors.add("routineId", "Only a run in your own Claude app uses a routine.");
            }
            self.spend_limit_cents.get_or_insert(DEFAULT_SPEND_LIMIT_CENTS);
        } else {
            if self.model.is_some() {
                errors.add("model", "A run in your own Claude app has no model to choose.");
            }
            if self.spend_limit_cents.is_some() {
                errors.add(
                    "spendLimitCents",
                    "A run in your own Claude app has no spending limit to set.",
                );
            }
            let theirs = match self.routine_id {
                Some(id) => routine_is_theirs(user, id).await?,
                None => false,
            };
            if !theirs {
                errors.add("routineId", "Choose one of your routines.");
            }
        }

        if !errors.is_empty() {
            return Err(errors.into());
        }

        Ok(self)
    }
}

async fn routine_is_theirs(user: &User, id: Uuid) -> laravel::Result<bool> {
    ClaudeRoutine::query()
        .filter(ClaudeRoutine::user_id.eq(user.id) & ClaudeRoutine::id.eq(id))
        .exists()
        .await
}

fn past_error() -> laravel::Error {
    let mut errors = InvalidInput::new();
    errors.add("firstOn", PASSED);

    errors.into()
}

fn now() -> Timestamp {
    laravel::now().timestamp()
}

fn schedule_of(plan: &RunPlan) -> Schedule {
    Schedule {
        first_on: plan.first_on,
        start_minute: plan.start_minute,
        repeats: plan.repeats,
    }
}

/// The first slot of the plan that is still to come and has no row in `runs` (a claimed day or a cancelled one).
async fn next_unclaimed(plan: &RunPlan, schedule: &Schedule, zone: &TimeZone) -> laravel::Result<Option<Slot>> {
    let mut after = now();
    let first_day = after.to_zoned_datetime(zone.clone()).date().checked_sub(2.days())?;
    let taken: HashSet<Date> = Run::query()
        .filter(Run::plan_id.eq(plan.id) & Run::slot_on.ge(first_day))
        .get()
        .await?
        .into_iter()
        .filter_map(|run| run.slot_on)
        .collect();

    while let Some(slot) = clock::next_slot_after(schedule, zone, after)? {
        if !taken.contains(&slot.on) {
            return Ok(Some(slot));
        }
        after = slot.at;
    }

    Ok(None)
}

/// Points the plan at its next free slot again. Call it after anything that could move or take a slot.
async fn settle_next(user: &User, plan: &mut RunPlan) -> laravel::Result<()> {
    let next = next_unclaimed(plan, &schedule_of(plan), &planner::zone(user)).await?;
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
    .checked(user)
    .await?;

    let zone = planner::zone(user);
    let first = clock::first_slot(&fields.schedule(), &zone)?;
    if first.at <= now() {
        return Err(past_error());
    }

    if let Some(plan) = repeat_of(user, input.key).await? {
        return Ok(Creation::Repeated(plan));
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
        Err(error) if db::is_unique_violation(&error) => match repeat_of(user, input.key).await? {
            Some(plan) => Ok(Creation::Repeated(plan)),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// 409 `already_started` for a run that does not repeat and has started.
pub async fn edit(user: &User, id: &str, input: &EditRunPlan) -> laravel::Result<RunPlan> {
    input.validate().await?;

    db::transaction(async |_| {
        let mut plan = lock(user, id, true).await?;

        if plan.repeats == Repeats::Never && slot_has_run(&plan).await? {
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

        let time_changed =
            (fields.first_on, fields.start_minute, fields.repeats) != (plan.first_on, plan.start_minute, plan.repeats);
        let next = next_unclaimed(&plan, &fields.schedule(), &planner::zone(user)).await?;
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

pub async fn cancel(user: &User, id: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut plan = lock(user, id, true).await?;

        update!(plan {
            deleted_at: Some(now())
        })
        .await
    })
    .await
}

/// Also answers with a plan that is not cancelled, so a double click on Undo is harmless. A single run whose time has
/// passed comes back without a next slot.
pub async fn restore(user: &User, id: &str) -> laravel::Result<RunPlan> {
    db::transaction(async |_| {
        let mut plan = lock(user, id, false).await?;

        update!(plan {
            deleted_at: None::<Timestamp>
        })
        .await?;
        settle_next(user, &mut plan).await?;

        Ok(plan)
    })
    .await
}

/// 404 when `day` is not a coming day of the plan. A day that is already cancelled answers as done.
pub async fn cancel_day(user: &User, id: &str, day: &str) -> laravel::Result<()> {
    let day = parse_day(day)?;

    db::transaction(async |_| {
        let mut plan = lock(user, id, true).await?;
        let zone = planner::zone(user);
        let schedule = schedule_of(&plan);
        let at = clock::moment(day, plan.start_minute, &zone)?;

        if !clock::falls_on(&schedule, day)? || at <= now() {
            return Err(laravel::abort(404));
        }
        match run_of_slot(&plan, day).await? {
            Some(run) if run.state == RunState::Cancelled => return Ok(()),
            Some(_) => return Err(laravel::abort(404)),
            None => {}
        }

        create!(Run {
            user_id: plan.user_id,
            plan_id: plan.id,
            slot_on: Some(day),
            idempotency_key: None::<Uuid>,
            starts_at: at,
            title: &plan.title,
            instructions: &plan.instructions,
            power: plan.power,
            model: plan.model.clone(),
            routine_id: plan.routine_id,
            spend_limit_cents: plan.spend_limit_cents,
            state: RunState::Cancelled,
            finished_at: now(),
        })
        .await?;

        settle_next(user, &mut plan).await
    })
    .await
}

/// Also answers for a coming day that is not cancelled. 404 for a day that is not coming or already has a run.
pub async fn restore_day(user: &User, id: &str, day: &str) -> laravel::Result<RunPlan> {
    let day = parse_day(day)?;

    db::transaction(async |_| {
        let mut plan = lock(user, id, true).await?;
        let zone = planner::zone(user);
        let at = clock::moment(day, plan.start_minute, &zone)?;

        if !clock::falls_on(&schedule_of(&plan), day)? || at <= now() {
            return Err(laravel::abort(404));
        }
        match run_of_slot(&plan, day).await? {
            Some(run) if run.state == RunState::Cancelled => run.delete().await?,
            Some(_) => return Err(laravel::abort(404)),
            None => {}
        }

        settle_next(user, &mut plan).await?;

        Ok(plan)
    })
    .await
}

/// Run now. 409 `still_running` while an earlier run of the plan is going.
pub async fn start_now(user: &User, id: &str, key: Uuid) -> laravel::Result<Started> {
    let plan = RunPlan::find_live(user, id).await?;

    launch(user, plan.id, key, None).await
}

/// Starts a new run from a run that has ended. 409 `still_running` while an earlier run of the plan is going.
pub async fn again(user: &User, run_id: &str, key: Uuid) -> laravel::Result<Started> {
    let run = Run::find_own(user, run_id).await?;

    launch(user, run.plan_id, key, Some(run)).await
}

/// Works `next_at` of the person's plans out again after a change of time zone; a slot already claimed stays claimed.
pub async fn rezone(user: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        let plans = RunPlan::query()
            .filter(RunPlan::user_id.eq(user.id) & RunPlan::deleted_at.is_null())
            .lock_for_update()
            .get()
            .await?;

        for mut plan in plans {
            settle_next(user, &mut plan).await?;
        }

        Ok(())
    })
    .await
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
    // A slot that has a row, cancelled or not, is not coming: it is shown once, as the row.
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
    let present = now();
    for plan in plans {
        for slot in clock::slots_between(&schedule_of(&plan), &zone, from, to)? {
            if slot.at > present && !taken.contains(&(plan.id, slot.on)) {
                entries.push((
                    slot.at,
                    Entry::Coming {
                        plan: Box::new(plan.clone()),
                        on: slot.on,
                        at: slot.at,
                    },
                ));
            }
        }
    }

    entries.sort_by_key(|(at, _)| *at);

    Ok(entries.into_iter().map(|(_, entry)| entry).collect())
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

/// Whether one of the plan's slots has a run that was not cancelled.
async fn slot_has_run(plan: &RunPlan) -> laravel::Result<bool> {
    Run::query()
        .filter(Run::plan_id.eq(plan.id) & Run::slot_on.is_not_null() & Run::state.ne(RunState::Cancelled))
        .exists()
        .await
}

async fn repeat_of(user: &User, key: Uuid) -> laravel::Result<Option<RunPlan>> {
    let prior = RunPlan::query()
        .filter(RunPlan::user_id.eq(user.id) & RunPlan::idempotency_key.eq(key))
        .first()
        .await?;

    if prior.as_ref().is_some_and(|plan| plan.deleted_at.is_some()) {
        return Err(laravel::abort(404));
    }

    Ok(prior)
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
        let plan = RunPlan::query()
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

        let going = Run::query()
            .filter(
                Run::plan_id.eq(plan.id) & Run::state.is_in([RunState::Starting, RunState::Running, RunState::Waiting]),
            )
            .exists()
            .await?;
        if going {
            return Err(conflict("still_running", STILL_RUNNING));
        }

        // Again takes the plan as it is now, so a fix made in the plan is what runs; a cancelled plan has only the run.
        let (title, instructions, power, model, routine_id, spend_limit_cents) = match (&earlier, plan.deleted_at) {
            (Some(run), Some(_)) => (
                run.title.clone(),
                run.instructions.clone(),
                run.power,
                run.model.clone(),
                run.routine_id,
                run.spend_limit_cents,
            ),
            _ => (
                plan.title.clone(),
                plan.instructions.clone(),
                plan.power,
                plan.model.clone(),
                plan.routine_id,
                plan.spend_limit_cents,
            ),
        };

        let run = create!(Run {
            user_id: plan.user_id,
            plan_id: plan.id,
            slot_on: None::<Date>,
            idempotency_key: Some(key),
            starts_at: now(),
            title: title,
            instructions: instructions,
            power: power,
            model: model,
            routine_id: routine_id,
            spend_limit_cents: spend_limit_cents,
            state: RunState::Starting,
            check_at: now(),
        })
        .await?;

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
