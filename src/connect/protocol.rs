//! JSON-RPC and both eras of MCP: `server/discover` of 2026-07-28 and the older `initialize` handshake, back to
//! 2025-03-26. It knows no tools: it asks `tools` (docs/architecture/connector.md, "Decisions").

use serde::Deserialize;
use serde_json::Value;

use crate::connect::grants::Caller;
use crate::connect::not_built;

/// The protocol versions answered, newest first.
pub const VERSIONS: [&str; 5] = ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// One JSON-RPC message from an app. A message without an `id` is a notification.
#[derive(Debug, Deserialize)]
pub struct Message {
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

/// What POST /mcp answers.
#[derive(Debug)]
pub enum Reply {
    /// 200 with this JSON-RPC response.
    Json(Value),
    /// 202 with no body, for a notification.
    Accepted,
}

/// Answers one message from `caller`. A malformed message is a JSON-RPC error inside a `Reply::Json`, never an HTTP
/// error; the checks of the headers are the handler's.
pub async fn handle(_caller: &Caller, _message: Message) -> laravel::Result<Reply> {
    not_built()
}
