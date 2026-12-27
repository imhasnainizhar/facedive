use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::{PowerKind, Provider, RunPlan, User};
use crate::planner::parse_id;
use crate::runs::reason::Reason;

/// `Planned` is a coming slot that has no row yet: the database refuses it, so it is never stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Planned,
    Starting,
    /// Waits for the person's own app to take the work (BR-CON-18).
    Offered,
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
    /// The driver follows a run in these states: it has a `check_at` and no `finished_at`.
    pub const LIVE: [RunState; 4] = [Self::Starting, Self::Offered, Self::Running, Self::Waiting];

    pub fn is_live(self) -> bool {
        Self::LIVE.contains(&self)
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
    /// Set for Run now and Again, so a double click or a retry starts one run (BR-RUN-03, BR-RUN-14).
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
    /// The connected app that took the work: the only one that can send its result (BR-CON-21).
    pub connection_id: Option<Uuid>,
    /// Written before the work is sent, so a lost answer is never taken for "not sent".
    pub sent_at: Option<Timestamp>,
    /// When the person pressed Stop or the time limit was reached; the time to confirm it counts from here.
    pub stop_requested_at: Option<Timestamp>,
    /// Whether the time limit asked for the stop, and not the person.
    #[default]
    pub timed_out: bool,
    /// How many times the provider was asked to stop. An interrupted session can end like one that finished.
    #[default]
    pub interrupts: i16,
    pub result: Option<String>,
    pub reason: Option<Reason>,
    pub cost_cents: Option<i32>,
    pub started_at: Option<Timestamp>,
    pub finished_at: Option<Timestamp>,
    /// When the driver looks at the run next; set exactly while the run is live.
    pub check_at: Option<Timestamp>,
    pub lease_until: Option<Timestamp>,
    /// How often in a row the provider gave no usable answer.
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

    /// The live runs of this person that need their key for `provider` to be followed and stopped (BR-RUN-32).
    pub async fn live_with_key(user: &User, provider: Provider) -> laravel::Result<Vec<Run>> {
        let power = match provider {
            Provider::Anthropic => PowerKind::Claude,
            Provider::Openai => PowerKind::Openai,
            Provider::Google | Provider::Local => return Ok(Vec::new()),
        };

        Run::query()
            .filter(Run::user_id.eq(user.id) & Run::power.eq(power) & Run::state.is_in(RunState::LIVE))
            .order_by(Run::starts_at)
            .get()
            .await
    }
}
