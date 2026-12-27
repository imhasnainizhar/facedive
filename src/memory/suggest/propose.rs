use laravel::ai::Schema;
use laravel::db::{self, Builder};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::draft::{Draft, draft_of};
use super::fit::{Calendar, day_of, placeable};
use crate::agent::input::{day, minute_of_day};
use crate::agent::refusal::refuse;
use crate::memory::store;
use crate::models::{Suggestion, SuggestionState, Tag, User};
use crate::planner;
use crate::planner::TITLE_MAX;
use crate::planner::tasks::{LAST_START, MIN_LENGTH, MINUTES_PER_DAY};

pub const MAX_PROPOSED: usize = 50;

const MAX_WHY: usize = 120;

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

/// Replaces the open suggestions with those that are free, in the future and the person's to place, and answers the
/// model with the refused ones and why. The calls of one turn add up, so a refused block can be sent again alone.
pub async fn suggest_times(user: &User, turn_id: Uuid, proposed: Vec<ProposedTime>) -> laravel::Result<Value> {
    let Some(draft) = draft_of(turn_id).await? else {
        return Err(refuse(
            "Times are suggested only after the person presses Plan my week.",
        ));
    };

    db::transaction(async |_| {
        store::hold(user.id).await?;
        replace_earlier(user.id, turn_id).await?;
        let mut kept = open_of(user.id).filter(Suggestion::turn_id.eq(turn_id)).get().await?;
        let calendar = Calendar::load(user, draft.first, draft.last).await?;
        let mut refused = Vec::new();

        for proposal in &proposed {
            match checked(user, draft, &calendar, &kept, proposal).await {
                Ok(block) => {
                    let suggestion = create!(Suggestion {
                        user: user,
                        turn_id,
                        task_id: block.task_id,
                        title: block.title,
                        due_on: block.due_on,
                        start_minute: block.start_minute,
                        duration_minutes: block.duration_minutes,
                        tag: block.tag,
                        why: block.why,
                    })
                    .await?;
                    kept.push(suggestion);
                }
                Err(error) if error.status() == StatusCode::UNPROCESSABLE_ENTITY => {
                    refused.push(json!({ "block": proposal, "reason": error.to_string() }));
                }
                Err(error) => return Err(error),
            }
        }

        Ok(json!({
            "suggested": kept.len(),
            "refused": refused,
            "result": "The person sees the suggestions and decides. None is on the calendar yet.",
        }))
    })
    .await
}

/// Ends the open suggestions of earlier drafts (BR-MEM-21). The caller holds the person.
pub async fn replace_earlier(user_id: Uuid, turn_id: Uuid) -> laravel::Result<()> {
    open_of(user_id)
        .filter(Suggestion::turn_id.ne(turn_id))
        .delete()
        .await?;

    Ok(())
}

fn open_of(user_id: Uuid) -> Builder<Suggestion> {
    Suggestion::query().filter(Suggestion::user_id.eq(user_id) & Suggestion::state.eq(SuggestionState::Open))
}

struct Block {
    task_id: Option<Uuid>,
    title: String,
    due_on: Date,
    start_minute: i16,
    duration_minutes: i16,
    tag: Option<Tag>,
    why: String,
}

/// The proposal as it would be stored, or a 422 with what the model is told.
async fn checked(
    user: &User,
    draft: Draft,
    calendar: &Calendar,
    kept: &[Suggestion],
    proposal: &ProposedTime,
) -> laravel::Result<Block> {
    let due_on = day(&proposal.date)?;
    let start_minute = minute_of_day(&proposal.start)?;
    if due_on < draft.first || due_on > draft.last {
        return Err(refuse("That day is not one of the days being planned."));
    }
    let duration_minutes = i16::try_from(proposal.minutes)
        .ok()
        .filter(|minutes| (MIN_LENGTH..=MINUTES_PER_DAY).contains(minutes))
        .ok_or_else(|| refuse(format!("A block lasts {MIN_LENGTH} to {MINUTES_PER_DAY} minutes.")))?;
    if start_minute > LAST_START || start_minute + duration_minutes > MINUTES_PER_DAY {
        return Err(refuse("A block starts by 23:55 and ends by midnight."));
    }
    let why = text(&proposal.why, MAX_WHY).ok_or_else(|| refuse(format!("Say why in 1 to {MAX_WHY} characters.")))?;

    let (task_id, title, tag) = match proposal.task_id.as_deref().filter(|id| !id.is_empty()) {
        Some(id) => {
            let task = match id.parse::<Uuid>() {
                Ok(id) => placeable(user, vec![id]).first().await?,
                Err(_) => None,
            };
            let task = task.ok_or_else(|| refuse("There is no unfinished task without a time with that id."))?;
            if kept.iter().any(|other| other.task_id == Some(task.id)) {
                return Err(refuse("That task already has a time in this draft."));
            }
            if let Some(planned) = day_of(&task, planner::local_now(user).date()).filter(|planned| *planned != due_on) {
                return Err(refuse(format!(
                    "The person planned that task for {planned}. Suggest a time on that day, or leave it out."
                )));
            }

            (Some(task.id), task.title, task.tag)
        }
        None => {
            let title = text(proposal.title.as_deref().unwrap_or_default(), TITLE_MAX)
                .ok_or_else(|| refuse(format!("A new block needs a title of 1 to {TITLE_MAX} characters.")))?;

            (None, title, proposal.tag)
        }
    };

    calendar.free(user, due_on, start_minute, duration_minutes)?;
    if kept
        .iter()
        .any(|other| overlap(due_on, start_minute, duration_minutes, other))
    {
        return Err(refuse("That overlaps another suggestion."));
    }

    Ok(Block {
        task_id,
        title,
        due_on,
        start_minute,
        duration_minutes,
        tag,
        why,
    })
}

/// Trimmed, without the NUL PostgreSQL cannot store; `None` when nothing or too much is left.
fn text(value: &str, max: usize) -> Option<String> {
    let value = value.replace('\0', "");
    let value = value.trim();

    (1..=max).contains(&value.chars().count()).then(|| value.to_owned())
}

fn overlap(day: Date, start: i16, minutes: i16, other: &Suggestion) -> bool {
    other.due_on == day && start < other.start_minute + other.duration_minutes && other.start_minute < start + minutes
}
