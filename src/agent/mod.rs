//! The AI agent: a chat that plans a person's time by changing their tasks and events (docs/architecture/agent.md).
//!
//! | Module | Owns |
//! |---|---|
//! | `changes` | `ai_changes`: record, undo, undo all, answer a delete question |
//! | `tools` | the tools the model sees; each takes the person from the running agent, never from an argument |
//! | `run` | one turn from start to end: stream, checkpoints, stop, failure |
//! | `providers` | keys, key check, model lists, the provider object for a turn |
//!
//! A body that is not written yet answers 501 through [`not_built`] instead of panicking.

pub mod changes;
pub mod providers;
pub mod run;
pub mod tools;

use crate::config::facedive::Facedive;
use crate::http::payloads::{AgentStatePayload, ModelPayload};
use crate::models::{AiKey, User};

/// The error of a body that is not built yet: a 501 that names it.
pub fn not_built<T>(what: &str) -> laravel::Result<T> {
    Err(laravel::abort_with(501, format!("{what} is not built yet")))
}

/// The shared prop `agent`: `None` on the platform, where nothing about the agent is shown (BR-AGT-34).
pub async fn shared(user: &User) -> laravel::Result<Option<AgentStatePayload>> {
    let config = laravel::config();
    let facedive = config.section::<Facedive>();
    if !facedive.agent_on() {
        return Ok(None);
    }

    let has_key = AiKey::query().filter(AiKey::user_id.eq(user.id)).count().await? > 0;

    Ok(Some(AgentStatePayload {
        ready: has_key || facedive.local_ai_url.is_some(),
        model: ModelPayload::default_of(user),
    }))
}
