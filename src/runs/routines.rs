//! A person's routines from their own Claude app, and the tokens that fire them (BR-RUN-23, BR-RUN-24, BR-RUN-32).

use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::InvalidInput;

use crate::agent::refusal::conflict;
use crate::models::{ClaudeRoutine, Run, RunPlan, RunState, User};
use crate::planner::parse_id;

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct SaveRoutine {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required)]
    pub routine_id: String,
    #[validate(required)]
    pub token: String,
}

/// What Settings shows of a token that is too short to show any of it.
const HIDDEN: &str = "****";

/// Keeps the token encrypted (BR-RUN-24). The `routine_id` error is the field the person typed in, wrong or already added.
pub async fn save(user: &User, input: &SaveRoutine) -> laravel::Result<ClaudeRoutine> {
    let name = input.name.trim();
    let token = input.token.trim();
    let routine_id = routine_id_in(&input.routine_id);
    let mut errors = InvalidInput::new();
    if name.is_empty() {
        errors.add("name", "Give the routine a name.");
    }
    if routine_id.is_none() {
        errors.add("routine_id", "This is not a routine id. It starts with trig_.");
    }
    if token.is_empty() {
        errors.add("token", "Paste the token.");
    }
    let Some(routine_id) = routine_id.filter(|_| errors.is_empty()) else {
        return Err(errors.into());
    };

    let count = token.chars().count();
    let last_four = if count > 4 {
        token.chars().skip(count - 4).collect()
    } else {
        HIDDEN.to_owned()
    };

    let saved = create!(ClaudeRoutine {
        user: user,
        name,
        routine_id,
        token,
        last_four,
    })
    .await;
    match saved {
        Err(error) if db::is_unique_violation(&error) => {
            errors.add("routine_id", "You already added this routine.");
            Err(errors.into())
        }
        saved => saved,
    }
}

/// 409 `routine_in_use` naming the run while one that is working uses the routine (BR-RUN-32); a run handed over to
/// the person's own app is not working. The routine row is locked, so a run cannot start with it in between.
pub async fn remove(user: &User, id: &str) -> laravel::Result<()> {
    let id = parse_id(id)?;

    db::transaction(async |_| {
        // Whoever starts a run locks its plan and then the routine; the other way round here could deadlock with it.
        RunPlan::query()
            .filter(RunPlan::user_id.eq(user.id) & RunPlan::routine_id.eq(id))
            .order_by(RunPlan::id)
            .lock_for_update()
            .get()
            .await?;
        let routine = ClaudeRoutine::query()
            .filter(ClaudeRoutine::user_id.eq(user.id) & ClaudeRoutine::id.eq(id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;
        let using = Run::query()
            .filter(Run::routine_id.eq(routine.id) & Run::state.is_in(RunState::LIVE))
            .first()
            .await?;
        if let Some(run) = using {
            return Err(conflict(
                "routine_in_use",
                format!(
                    "The run \"{}\" is using this routine. Remove it after that run has ended, or stop the run first.",
                    run.title
                ),
            ));
        }

        routine.delete().await
    })
    .await
}

/// The `trig_` id in what was pasted: the id itself, or the address Claude shows for the routine.
fn routine_id_in(pasted: &str) -> Option<String> {
    let rest = &pasted[pasted.find("trig_")?..];
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\''))
        .unwrap_or(rest.len());
    let id = &rest[..end];
    let body = id.strip_prefix("trig_")?;

    (!body.is_empty() && body.chars().all(|c| c.is_ascii_alphanumeric())).then(|| id.to_owned())
}
