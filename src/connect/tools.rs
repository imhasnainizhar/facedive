//! The tools an app sees: names, descriptions, hints and dispatch. Each one calls an action of `agent::actions` with
//! `Source::Connection`; a refusal of the planner comes back as a tool error the model can read, not as an HTTP error
//! (docs/architecture/connector.md).

use serde::Serialize;
use serde_json::Value;

use crate::connect::grants::Caller;
use crate::connect::not_built;

/// One tool in the answer to `tools/list`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
    pub annotations: Hints,
}

/// The hints every tool carries; `open_world_hint` is always false.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hints {
    pub read_only_hint: bool,
    pub destructive_hint: bool,
    pub idempotent_hint: bool,
    pub open_world_hint: bool,
}

/// What `tools/call` answers: the text for the model, and whether it is a refusal.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub text: String,
    pub is_error: bool,
}

/// The tools, in the order they are listed.
pub fn list() -> Vec<Tool> {
    Vec::new()
}

/// Runs the tool `name` for `caller`. An unknown name is the protocol's error, so the answer is `None`. The same tool
/// with the same arguments from one connection within ten minutes returns the first item (BR-CON-15).
pub async fn call(_caller: &Caller, _name: &str, _arguments: Value) -> laravel::Result<Option<Outcome>> {
    not_built()
}
