//! The only code that creates, changes, cancels and restores what a person planned, and that starts a run by hand.
//! Handlers call it, so a plan changes by the same rules whoever asks.

use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::Sometimes;

use crate::models::{PowerKind, Repeats, Run, RunPlan, User};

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

pub async fn create(user: &User, input: &NewRunPlan) -> laravel::Result<Creation> {
    let _ = (user, input);
    super::not_built()
}

/// 409 `already_started` for a run that does not repeat and has started.
pub async fn edit(user: &User, id: &str, input: &EditRunPlan) -> laravel::Result<RunPlan> {
    let _ = (user, id, input);
    super::not_built()
}

pub async fn cancel(user: &User, id: &str) -> laravel::Result<()> {
    let _ = (user, id);
    super::not_built()
}

pub async fn restore(user: &User, id: &str) -> laravel::Result<RunPlan> {
    let _ = (user, id);
    super::not_built()
}

/// 404 when `day` is not a coming day of the plan.
pub async fn cancel_day(user: &User, id: &str, day: &str) -> laravel::Result<()> {
    let _ = (user, id, day);
    super::not_built()
}

pub async fn restore_day(user: &User, id: &str, day: &str) -> laravel::Result<RunPlan> {
    let _ = (user, id, day);
    super::not_built()
}

/// Run now. 409 `still_running` while an earlier run of the plan is going.
pub async fn start_now(user: &User, id: &str, key: Uuid) -> laravel::Result<Started> {
    let _ = (user, id, key);
    super::not_built()
}

/// Starts a new run from a run that has ended. 409 `still_running` while an earlier run of the plan is going.
pub async fn again(user: &User, run_id: &str, key: Uuid) -> laravel::Result<Started> {
    let _ = (user, run_id, key);
    super::not_built()
}

/// Works `next_at` of the person's plans out again after a change of time zone; a slot already claimed stays claimed.
pub async fn rezone(user: &User) -> laravel::Result<()> {
    let _ = user;
    super::not_built()
}

/// The runs of `from..=to` (the person's local days) by start: stored ones, and the slots coming from their plans.
pub async fn list(user: &User, from: Date, to: Date) -> laravel::Result<Vec<Entry>> {
    let _ = (user, from, to);
    super::not_built()
}
