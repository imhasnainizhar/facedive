use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum UsageKind {
    Turn,
    Learning,
    Run,
}

/// One piece of AI work: what it cost at list price and where the money came from. Never updated.
#[model]
pub struct UsageEntry {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: UsageKind,
    /// Unique per kind, so the same work is charged once.
    pub source: String,
    pub model: String,
    pub micros: i64,
    pub from_allowance: i64,
    pub from_credits: i64,
    /// The provider never told the real cost.
    #[default]
    pub estimated: bool,
    pub created_at: Timestamp,
}
