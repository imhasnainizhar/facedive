//! Refusals about plans and money, which the browser reads by their `code`: `{ code, message }`.

use laravel::errors::Errors;
use laravel::prelude::*;
use serde_json::json;

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
struct Refusal {
    code: &'static str,
    message: String,
}

/// `message` is what the person reads.
pub fn refusal(status: StatusCode, code: &'static str, message: impl Into<String>) -> laravel::Error {
    laravel::Error::new(
        status,
        Refusal {
            code,
            message: message.into(),
        },
    )
}

/// Registers the body of [`refusal`] with the error handler (`with_errors` in `app.rs`).
pub fn render(errors: &mut Errors) {
    errors.render(|refusal: &Refusal, _request, status| {
        Some((
            status,
            Json(json!({ "code": refusal.code, "message": refusal.message })),
        ))
    });
}
