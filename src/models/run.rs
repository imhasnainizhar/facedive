use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::{PowerKind, RunPlan, User};
use crate::planner::parse_id;
use crate::runs::reason::Reason;

/// `Planned` is a coming slot that has no row yet: the database refuses it, so it is never stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Planned,
    Starting,
    Running,
    Waiting,
    HandedOver,
    Done,
    Failed,
    Stopped,
    /// A day the person cancelled. Never sent to the browser.
    Cancelled,
}

impl RunState {
    /// A live run is followed by the driver: it has a `check_at` and no `finished_at`.
    pub fn is_live(self) -> bool {
        matches!(self, Self::Starting | Self::Running | Self::Waiting)
    }
}

/// One slot of a plan, or one press of Run now or Again, with what it needs copied from the plan (BR-RUN-13).
#[model]
pub struct Run {
    pub id: Uuid,
    pub user_id: Uuid,
    pub plan_id: Uuid,
    /// Set for a slot of the plan; the unique (plan_id, slot_on) lets a slot start one run (BR-RUN-03).
    pub slot_on: Option<Date>,
    /// Set for Run now and Again, so a double click starts one run (BR-RUN-14).
    pub idempotency_key: Option<Uuid>,
    pub starts_at: Timestamp,
    pub title: String,
    pub instructions: String,
    pub power: PowerKind,
    pub model: Option<String>,
    pub routine_id: Option<Uuid>,
    pub spend_limit_cents: Option<i32>,
    pub state: RunState,
    pub session_id: Option<String>,
    pub url: Option<String>,
    /// Written before the work is sent, so a lost answer is never taken for "not sent".
    pub sent_at: Option<Timestamp>,
    #[default]
    pub stop_requested: bool,
    pub result: Option<String>,
    pub reason: Option<Reason>,
    pub cost_cents: Option<i32>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    /// When the driver looks at the run next; set exactly while the run is live.
    pub check_at: Option<Timestamp>,
    pub lease_until: Option<Timestamp>,
    #[default]
    pub tries: i16,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub plan: BelongsTo<RunPlan>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Run {
    /// Another person's run, a day that was cancelled and a malformed id all answer the same 404 (BR-ACC-08).
    pub async fn find_own(user: &User, id: &str) -> laravel::Result<Run> {
        Run::query()
            .filter(Run::user_id.eq(user.id) & Run::id.eq(parse_id(id)?) & Run::state.ne(RunState::Cancelled))
            .first()
            .await?
            .or_abort(404)
    }
}
