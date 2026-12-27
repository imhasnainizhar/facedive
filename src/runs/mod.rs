//! Agent runs on the calendar (docs/architecture/runs.md). The driver claims slots and talks to the providers; `plans`
//! writes what a person planned and starts a run by hand; `routines` holds the tokens of their own Claude app.

pub mod clock;
pub mod driver;
pub mod plans;
pub mod power;
pub mod powers;
pub mod reason;
pub mod routines;

use laravel::time::Timestamp;

use crate::config::facedive::Facedive;
use crate::http::payloads::{PowerStatePayload, RoutineNamePayload, RunsStatePayload};
use crate::models::{AiKey, ClaudeRoutine, Connection, PowerKind, Provider, User};

/// What a run through an API key may spend unless the person sets another limit (BR-RUN-30).
pub const DEFAULT_SPEND_LIMIT_CENTS: i32 = 200;

/// The longest a title may be, and the longest instructions, after surrounding spaces are removed (BR-RUN-09).
pub const TITLE_MAX: usize = 200;
pub const INSTRUCTIONS_MAX: usize = 10_000;

pub fn now() -> Timestamp {
    laravel::now().timestamp()
}

/// The shared prop `runs`: `None` on the platform, where runs are not shown (BR-RUN-29).
pub async fn shared(user: &User) -> laravel::Result<Option<RunsStatePayload>> {
    // Runs and the agent are shown together, in self-host only, until plans and the AI allowance exist.
    if !laravel::config().section::<Facedive>().agent_on() {
        return Ok(None);
    }

    let routines = ClaudeRoutine::of(user).await?;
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
        PowerStatePayload {
            id: PowerKind::OwnApp,
            ready: !Connection::live_of(user).await?.is_empty(),
        },
    ];

    Ok(Some(RunsStatePayload {
        powers,
        routines: routines.iter().map(RoutineNamePayload::from).collect(),
    }))
}
