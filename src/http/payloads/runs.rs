//! The shapes of agent runs (docs/architecture/runs.md, "Types"), mirrored by `resources/js/types.ts`.

use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::agent::meter;
use crate::http::payloads::ReportedPayload;
use crate::models::{ClaudeRoutine, PowerKind, Repeats, Run, RunPlan, RunState};
use crate::runs::plans::Entry;
use crate::runs::reason::Reason;

#[derive(Clone, Debug, Serialize)]
pub struct ReasonPayload {
    pub code: Reason,
    pub message: &'static str,
}

impl ReasonPayload {
    fn of(power: PowerKind, code: Reason) -> Self {
        let message = if meter::is_on() && power.uses_key() {
            code.message_on_facedives_keys()
        } else {
            code.message()
        };

        Self { code, message }
    }
}

/// A run, or a coming slot of a plan: `id` is `None` for a slot, which has no row yet.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPayload {
    pub id: Option<Uuid>,
    pub plan_id: Uuid,
    pub slot_on: Option<Date>,
    pub starts_at: Timestamp,
    pub title: String,
    pub power: PowerKind,
    pub state: RunState,
    pub stopping: bool,
    pub reason: Option<ReasonPayload>,
}

impl From<&Run> for RunPayload {
    fn from(run: &Run) -> Self {
        Self {
            id: Some(run.id),
            plan_id: run.plan_id,
            slot_on: run.slot_on,
            starts_at: run.starts_at,
            title: run.title.clone(),
            power: run.power,
            state: run.state,
            stopping: run.stop_requested_at.is_some() && run.state.is_live(),
            reason: run.reason.map(|reason| ReasonPayload::of(run.power, reason)),
        }
    }
}

impl RunPayload {
    pub fn coming(plan: &RunPlan, on: Date, at: Timestamp) -> Self {
        Self {
            id: None,
            plan_id: plan.id,
            slot_on: Some(on),
            starts_at: at,
            title: plan.title.clone(),
            power: plan.power,
            state: RunState::Planned,
            stopping: false,
            reason: None,
        }
    }
}

impl From<&Entry> for RunPayload {
    fn from(entry: &Entry) -> Self {
        match entry {
            Entry::Stored(run) => Self::from(run.as_ref()),
            Entry::Coming { plan, on, at } => Self::coming(plan.as_ref(), *on, *at),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDetailPayload {
    #[serde(flatten)]
    pub run: RunPayload,
    pub instructions: String,
    pub model: Option<String>,
    pub result: Option<String>,
    pub url: Option<String>,
    pub stop_requested_at: Option<Timestamp>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    pub cost_cents: Option<i32>,
    pub spend_limit_cents: Option<i32>,
    /// The app that took the run is disconnected, so no result can come (BR-CON-24).
    pub app_gone: bool,
}

impl RunDetailPayload {
    pub fn new(run: &Run, app_gone: bool) -> Self {
        Self {
            run: RunPayload::from(run),
            instructions: run.instructions.clone(),
            model: run.model.clone(),
            result: run.result.clone(),
            url: run.url.clone(),
            stop_requested_at: run.stop_requested_at,
            started_at: run.started_at,
            finished_at: run.finished_at,
            cost_cents: run.cost_cents,
            spend_limit_cents: run.spend_limit_cents,
            app_gone,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPlanPayload {
    pub id: Uuid,
    pub title: String,
    pub instructions: String,
    pub power: PowerKind,
    pub model: Option<String>,
    pub routine_id: Option<Uuid>,
    pub spend_limit_cents: Option<i32>,
    pub first_on: Date,
    pub start_minute: i16,
    pub repeats: Repeats,
    pub next_at: Option<Timestamp>,
}

impl From<&RunPlan> for RunPlanPayload {
    fn from(plan: &RunPlan) -> Self {
        Self {
            id: plan.id,
            title: plan.title.clone(),
            instructions: plan.instructions.clone(),
            power: plan.power,
            model: plan.model.clone(),
            routine_id: plan.routine_id,
            spend_limit_cents: plan.spend_limit_cents,
            first_on: plan.first_on,
            start_minute: plan.start_minute,
            repeats: plan.repeats,
            next_at: plan.next_at,
        }
    }
}

/// A routine as Settings shows it: the token is never sent, only its last four characters (BR-RUN-24).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutinePayload {
    pub id: Uuid,
    pub name: String,
    pub routine_id: String,
    pub last_four: String,
}

impl From<&ClaudeRoutine> for RoutinePayload {
    fn from(routine: &ClaudeRoutine) -> Self {
        Self {
            id: routine.id,
            name: routine.name.clone(),
            routine_id: routine.routine_id.clone(),
            last_four: routine.last_four.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RunsEnvelope {
    pub runs: Vec<RunPayload>,
    pub reported: Vec<ReportedPayload>,
}

#[derive(Debug, Serialize)]
pub struct RunEnvelope {
    pub run: RunDetailPayload,
}

#[derive(Debug, Serialize)]
pub struct RunPlanEnvelope {
    pub plan: RunPlanPayload,
}

impl From<&RunPlan> for RunPlanEnvelope {
    fn from(plan: &RunPlan) -> Self {
        Self {
            plan: RunPlanPayload::from(plan),
        }
    }
}

/// The 409 for a save whose key was used before with other content: `plan` is what the key made, so the form can turn
/// the save into an edit of it (BR-RUN-14).
#[derive(Debug, Serialize)]
pub struct KeyUsedPayload {
    pub code: &'static str,
    pub message: &'static str,
    pub plan: RunPlanPayload,
}

impl From<&RunPlan> for KeyUsedPayload {
    fn from(plan: &RunPlan) -> Self {
        Self {
            code: "key_used",
            message: "This run was already saved, with other content. What is saved is in plan.",
            plan: RunPlanPayload::from(plan),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct RoutineEnvelope {
    pub routine: RoutinePayload,
}

/// The page props of Settings > Agent runs.
#[derive(Debug, Serialize)]
pub struct RunSettingsPayload {
    pub routines: Vec<RoutinePayload>,
}

#[derive(Debug, Serialize)]
pub struct PowerStatePayload {
    pub id: PowerKind,
    pub ready: bool,
}

#[derive(Debug, Serialize)]
pub struct RoutineNamePayload {
    pub id: Uuid,
    pub name: String,
}

impl From<&ClaudeRoutine> for RoutineNamePayload {
    fn from(routine: &ClaudeRoutine) -> Self {
        Self {
            id: routine.id,
            name: routine.name.clone(),
        }
    }
}

/// The shared prop `runs`: which powers can be chosen now, and the routines to choose from.
#[derive(Debug, Serialize)]
pub struct RunsStatePayload {
    pub powers: Vec<PowerStatePayload>,
    pub routines: Vec<RoutineNamePayload>,
}
