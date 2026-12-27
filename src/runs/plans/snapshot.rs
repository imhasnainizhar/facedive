use laravel::model::Fill;
use laravel::str::Uuid;

use crate::models::{PowerKind, Run, RunPlan};

/// What a run copies from its plan, so later edits never change the past (BR-RUN-13). Spread into `create!(Run { .. })`.
#[derive(Fill)]
#[fills(Run)]
pub struct Snapshot {
    pub title: String,
    pub instructions: String,
    pub power: PowerKind,
    pub model: Option<String>,
    pub routine_id: Option<Uuid>,
    pub spend_limit_cents: Option<i32>,
}

impl From<&RunPlan> for Snapshot {
    fn from(plan: &RunPlan) -> Self {
        Self {
            title: plan.title.clone(),
            instructions: plan.instructions.clone(),
            power: plan.power,
            model: plan.model.clone(),
            routine_id: plan.routine_id,
            spend_limit_cents: plan.spend_limit_cents,
        }
    }
}

impl From<&Run> for Snapshot {
    fn from(run: &Run) -> Self {
        Self {
            title: run.title.clone(),
            instructions: run.instructions.clone(),
            power: run.power,
            model: run.model.clone(),
            routine_id: run.routine_id,
            spend_limit_cents: run.spend_limit_cents,
        }
    }
}
