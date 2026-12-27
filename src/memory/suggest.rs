//! The drafted week: the agent's turn, the check of what it suggests, and the person's answer (BR-MEM-17 to 21).

use laravel::ai::Schema;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::agent::Sent;
use crate::http::payloads::UndoAllPayload;
use crate::models::{Suggestion, Tag, User};

/// The body of POST /week-draft.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct DraftWeek {
    pub week_start: Date,
}

/// The query of GET /suggestions.
#[laravel::query]
pub struct SuggestionRange {
    pub from: Date,
    pub to: Date,
}

/// The body of POST /suggestions/accept and /dismiss.
#[laravel::input]
#[validate(authenticated)]
pub struct SuggestionIds {
    #[validate(required)]
    pub ids: Vec<Uuid>,
}

/// One block as the tool `suggest_times` gets it from the model: `date` is `YYYY-MM-DD` and `start` is `HH:MM` on the
/// person's clock.
#[derive(Debug, Clone, Serialize, Deserialize, Schema)]
pub struct ProposedTime {
    /// The unfinished task it places; leave out to propose a new block.
    pub task_id: Option<String>,
    /// Only for a new block.
    pub title: Option<String>,
    pub date: String,
    pub start: String,
    pub minutes: i32,
    pub tag: Option<Tag>,
    /// A few words on why it is there, at most 120 characters.
    pub why: String,
}

/// Starts the agent turn "Plan my week" for the days left of that week. Fails as POST /agent/turns does.
pub async fn draft_week(_user: &User, _week_start: Date) -> laravel::Result<Sent> {
    todo!()
}

/// Replaces the open suggestions with those that are free, in the future and the person's to place, and answers the
/// model with the refused ones and why.
pub async fn suggest_times(_user: &User, _proposed: Vec<ProposedTime>) -> laravel::Result<serde_json::Value> {
    todo!()
}

pub async fn open_between(_user: &User, _from: Date, _to: Date) -> laravel::Result<Vec<Suggestion>> {
    todo!()
}

/// Puts them on the calendar through the planner and records each as a change that can be undone.
pub async fn accept(_user: &User, _ids: &[Uuid]) -> laravel::Result<UndoAllPayload> {
    todo!()
}

pub async fn dismiss(_user: &User, _ids: &[Uuid]) -> laravel::Result<()> {
    todo!()
}
