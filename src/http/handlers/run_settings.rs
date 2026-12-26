//! Settings > Agent runs (docs/architecture/runs.md, "Routes").

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::http::payloads::{RoutineEnvelope, RoutinePayload, RunSettingsPayload};
use crate::models::{ClaudeRoutine, User};
use crate::runs::routines::{self, SaveRoutine};

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let run_settings = RunSettingsPayload {
        routines: ClaudeRoutine::of(&user)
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
    let routine = routines::save(&user, &input).await?;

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
    routines::remove(&user, &id).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}
