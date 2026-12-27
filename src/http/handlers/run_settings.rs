//! Settings > Agent runs (docs/architecture/runs.md, "Routes").

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::http::payloads::{RoutinePayload, RunSettingsPayload};
use crate::models::User;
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
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<SaveRoutine>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn remove_routine(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
