//! Agent runs on the calendar (docs/architecture/runs.md). The driver is the only code that starts, follows and stops
//! a run; plans are the only code that creates and changes what a person planned.

pub mod clock;
pub mod driver;
pub mod plans;
pub mod power;
pub mod powers;
pub mod reason;

use laravel::prelude::*;

use crate::config::facedive::Facedive;
use crate::http::payloads::{PowerStatePayload, RoutineNamePayload, RunsStatePayload};
use crate::models::{AiKey, ClaudeRoutine, PowerKind, Provider, User};

#[derive(Debug, thiserror::Error)]
#[error("this part of agent runs is not built yet")]
struct NotBuilt;

/// What a stub answers until its slice is built.
pub(crate) fn not_built<T>() -> laravel::Result<T> {
    Err(laravel::Error::new(StatusCode::NOT_IMPLEMENTED, NotBuilt))
}

/// The shared prop `runs`: `None` on the platform, where runs are not shown (BR-RUN-29).
pub async fn shared(user: &User) -> laravel::Result<Option<RunsStatePayload>> {
    // Runs and the agent are shown together, in self-host only, until plans and the AI allowance exist.
    if !laravel::config().section::<Facedive>().agent_on() {
        return Ok(None);
    }

    let routines = routines_of(user).await?;
    let powers = vec![
        PowerStatePayload {
            id: PowerKind::Claude,
            ready: AiKey::of(user.id, Provider::Anthropic).await?.is_some(),
        },
        PowerStatePayload {
            id: PowerKind::Openai,
            ready: AiKey::of(user.id, Provider::Openai).await?.is_some(),
        },
        PowerStatePayload {
            id: PowerKind::ClaudeApp,
            ready: !routines.is_empty(),
        },
    ];

    Ok(Some(RunsStatePayload {
        powers,
        routines: routines.iter().map(RoutineNamePayload::from).collect(),
    }))
}

/// The person's routines, by name.
pub async fn routines_of(user: &User) -> laravel::Result<Vec<ClaudeRoutine>> {
    ClaudeRoutine::query()
        .filter(ClaudeRoutine::user_id.eq(user.id))
        .order_by(ClaudeRoutine::name)
        .get()
        .await
}
