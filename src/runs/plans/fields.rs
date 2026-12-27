//! What a person sends to plan or change a run, and the checks on the whole result (BR-RUN-09, BR-RUN-10).

use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::validation::{InvalidInput, Sometimes};

use crate::models::{ClaudeRoutine, PowerKind, Repeats, RunPlan, User};
use crate::planner::TITLE_MAX;
use crate::planner::{self, OUTSIDE_CALENDAR};
use crate::runs::clock::Schedule;
use crate::runs::power;
use crate::runs::{DEFAULT_SPEND_LIMIT_CENTS, INSTRUCTIONS_MAX};

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewRunPlan {
    #[validate(required)]
    pub key: Uuid,
    pub title: String,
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
    pub title: Sometimes<String>,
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

/// What a plan holds, whole: a create or an edit builds one and `checked` settles it before anything is stored.
pub(super) struct Fields {
    pub title: String,
    pub instructions: String,
    pub power: PowerKind,
    pub model: Option<String>,
    pub routine_id: Option<Uuid>,
    pub spend_limit_cents: Option<i32>,
    pub first_on: Date,
    pub start_minute: i16,
    pub repeats: Repeats,
}

impl Fields {
    pub fn schedule(&self) -> Schedule {
        Schedule {
            first_on: self.first_on,
            start_minute: self.start_minute,
            repeats: self.repeats,
        }
    }

    /// Spaces trimmed and the default limit filled in: the form a plan is stored in.
    pub fn normalized(mut self) -> Fields {
        self.title = self.title.trim().to_owned();
        self.instructions = self.instructions.trim().to_owned();
        self.model = self.model.map(|model| model.trim().to_owned());
        if self.power.uses_key() {
            self.spend_limit_cents.get_or_insert(DEFAULT_SPEND_LIMIT_CENTS);
        }

        self
    }

    /// Whether `plan` holds exactly these fields. Both sides are normalized.
    pub fn matches(&self, plan: &RunPlan) -> bool {
        self.title == plan.title
            && self.instructions == plan.instructions
            && self.power == plan.power
            && self.model == plan.model
            && self.routine_id == plan.routine_id
            && self.spend_limit_cents == plan.spend_limit_cents
            && self.first_on == plan.first_on
            && self.start_minute == plan.start_minute
            && self.repeats == plan.repeats
    }

    /// Checks the whole result, not only the fields that were sent (BR-RUN-09), and settles what a power needs. A power
    /// that is not ready may still be planned: only its own fields must be in order.
    pub async fn checked(self, user: &User) -> laravel::Result<Fields> {
        let fields = self.normalized();
        let mut errors = InvalidInput::new();

        if !(1..=TITLE_MAX).contains(&fields.title.chars().count()) {
            errors.add("title", format!("Give the run a title of 1 to {TITLE_MAX} characters."));
        }
        if !(1..=INSTRUCTIONS_MAX).contains(&fields.instructions.chars().count()) {
            errors.add(
                "instructions",
                format!("Say what to do, in 1 to {INSTRUCTIONS_MAX} characters."),
            );
        }
        if !planner::in_calendar(fields.first_on) {
            errors.add("firstOn", OUTSIDE_CALENDAR);
        }

        if fields.power.uses_key() {
            match fields.model.as_deref() {
                None | Some("") => {
                    errors.add("model", "Choose a model.");
                }
                Some(model) if model.chars().count() > 100 => {
                    errors.add("model", "Use at most 100 characters.");
                }
                Some(model) if !power::offers(fields.power, model) => {
                    errors.add("model", "Choose one of the models on the list.");
                }
                Some(_) => {}
            }
        } else {
            if fields.model.is_some() {
                errors.add("model", "A run in your own app has no model to choose.");
            }
            if fields.spend_limit_cents.is_some() {
                errors.add("spendLimitCents", "A run in your own app has no spending limit to set.");
            }
        }

        if fields.power == PowerKind::ClaudeApp {
            let theirs = match fields.routine_id {
                Some(id) => ClaudeRoutine::owned(user.id, id).await?.is_some(),
                None => false,
            };
            if !theirs {
                errors.add("routineId", "Choose one of your routines.");
            }
        } else if fields.routine_id.is_some() {
            errors.add("routineId", "Only a run through a routine of your Claude app uses one.");
        }

        if !errors.is_empty() {
            return Err(errors.into());
        }

        Ok(fields)
    }
}
