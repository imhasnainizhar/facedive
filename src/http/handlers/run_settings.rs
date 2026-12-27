//! Settings > Agent runs (docs/architecture/runs.md, "Routes").

use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::payloads::{RoutineEnvelope, RoutinePayload, RunSettingsPayload};
use crate::models::{ClaudeRoutine, User};
use crate::runs;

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

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let run_settings = RunSettingsPayload {
        routines: runs::routines_of(&user)
            .await?
            .iter()
            .map(RoutinePayload::from)
            .collect(),
    };

    Ok(inertia::render("Settings", props! { runSettings => run_settings }))
}

pub async fn save_routine(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<SaveRoutine>,
) -> laravel::Result<Response> {
    let name = input.name.trim();
    if name.is_empty() {
        invalid!(name => "Give the routine a name.");
    }
    let Some(routine_id) = routine_id_in(&input.routine_id) else {
        invalid!(routine_id => "This is not a routine id. It starts with trig_.");
    };
    let token = input.token.trim();
    if token.is_empty() {
        invalid!(token => "Paste the token.");
    }
    let last_four: String = token.chars().skip(token.chars().count().saturating_sub(4)).collect();

    let saved = create!(ClaudeRoutine {
        user: &user,
        name,
        routine_id,
        token,
        last_four,
    })
    .await;
    let routine = match saved {
        Err(error) if db::is_unique_violation(&error) => {
            invalid!(routine_id => "You already added this routine.");
        }
        saved => saved?,
    };

    Ok((
        StatusCode::CREATED,
        Json(RoutineEnvelope {
            routine: RoutinePayload::from(&routine),
        }),
    )
        .into_response())
}

pub async fn remove_routine(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    ClaudeRoutine::find_own(&user, &id).await?.delete().await?;

    Ok(StatusCode::NO_CONTENT.into_response())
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
