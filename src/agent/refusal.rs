//! Refusals: a sentence for a model, or a 409 the browser reads by its `code`, as in `409 { code, message }`
//! (docs/architecture/agent.md, "Routes").

use laravel::errors::Errors;
use laravel::prelude::*;
use serde_json::json;

/// A refusal the model reads as a sentence.
pub fn refuse(message: impl Into<String>) -> laravel::Error {
    laravel::abort_with(422, message)
}

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
struct Conflict {
    code: &'static str,
    message: String,
}

/// A 409 whose JSON body is `{ code, message }`; `message` is what the person reads.
pub fn conflict(code: &'static str, message: impl Into<String>) -> laravel::Error {
    laravel::Error::new(
        StatusCode::CONFLICT,
        Conflict {
            code,
            message: message.into(),
        },
    )
}

/// Registers the body of [`conflict`] with the error handler (`with_errors` in `app.rs`).
pub fn render(errors: &mut Errors) {
    errors.render(|error: &Conflict, _request, status| {
        Some((status, Json(json!({ "code": error.code, "message": error.message }))))
    });
}
