use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::{Provider, User};
use crate::planner::parse_id;

/// What powers a run (BR-RUN-07): the person's Anthropic key, their OpenAI key, a routine of their Claude app, or
/// their own app, which comes for the work through the connector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PowerKind {
    Claude,
    Openai,
    ClaudeApp,
    OwnApp,
}

impl PowerKind {
    /// Whether the run goes through an API key, and so has a model and a spending limit.
    pub fn uses_key(self) -> bool {
        self.provider().is_some()
    }

    /// Whose key the run goes through.
    pub fn provider(self) -> Option<Provider> {
        match self {
            PowerKind::Claude => Some(Provider::Anthropic),
            PowerKind::Openai => Some(Provider::Openai),
            PowerKind::ClaudeApp | PowerKind::OwnApp => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Repeats {
    Never,
    Daily,
    Weekdays,
    Weekly,
}

/// A planned run and its repeat. The days it falls on are worked out from `first_on`, `start_minute` and `repeats`
/// (`runs::clock`); `next_at` is the first slot nobody has claimed yet.
#[model]
pub struct RunPlan {
    pub id: Uuid,
    pub user_id: Uuid,
    pub idempotency_key: Uuid,
    pub title: String,
    pub instructions: String,
    pub power: PowerKind,
    pub model: Option<String>,
    pub routine_id: Option<Uuid>,
    pub spend_limit_cents: Option<i32>,
    /// A local calendar date and the minutes after local midnight: a plan follows the person's clock (BR-RUN-11).
    pub first_on: Date,
    pub start_minute: i16,
    pub repeats: Repeats,
    pub next_on: Option<Date>,
    pub next_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl RunPlan {
    /// Another person's plan, a cancelled one and a malformed id all answer the same 404 (BR-ACC-08).
    pub async fn find_live(user: &User, id: &str) -> laravel::Result<RunPlan> {
        RunPlan::query()
            .filter(RunPlan::user_id.eq(user.id) & RunPlan::id.eq(parse_id(id)?) & RunPlan::deleted_at.is_null())
            .first()
            .await?
            .or_abort(404)
    }

    /// A plan that is live or cancelled: what a restore may find.
    pub async fn find_own(user: &User, id: &str) -> laravel::Result<RunPlan> {
        RunPlan::query()
            .filter(RunPlan::user_id.eq(user.id) & RunPlan::id.eq(parse_id(id)?))
            .first()
            .await?
            .or_abort(404)
    }
}
