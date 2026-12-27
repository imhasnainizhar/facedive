//! Refusals: a sentence for a model, or an answer the browser reads by its `code`, as in `409 { code, message }`
//! (docs/architecture/agent.md, "Routes"; docs/architecture/billing.md, "Types and routes").

use laravel::errors::Errors;
use laravel::prelude::*;
use serde_json::json;

use crate::billing::refusal as billing;

/// A refusal the model reads as a sentence.
pub fn refuse(message: impl Into<String>) -> laravel::Error {
    laravel::abort_with(422, message)
}

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
struct Refusal {
    code: &'static str,
    message: String,
}

/// A 409 whose JSON body is `{ code, message }`; `message` is what the person reads.
pub fn conflict(code: &'static str, message: impl Into<String>) -> laravel::Error {
    coded(StatusCode::CONFLICT, code, message)
}

/// 403: a Basic person asked for something that is part of Pro (BR-PLN-07).
pub fn pro_only() -> laravel::Error {
    billing::pro_only("This is part of Pro.")
}

/// 402: the allowance and the credits cannot pay for this (BR-PLN-13, 14).
pub fn no_money() -> laravel::Error {
    coded(
        StatusCode::PAYMENT_REQUIRED,
        "no_money",
        "There is not enough AI usage or credit left for this.",
    )
}

fn coded(status: StatusCode, code: &'static str, message: impl Into<String>) -> laravel::Error {
    laravel::Error::new(
        status,
        Refusal {
            code,
            message: message.into(),
        },
    )
}

/// Registers the body of these refusals with the error handler (`with_errors` in `app.rs`).
pub fn render(errors: &mut Errors) {
    errors.render(|error: &Refusal, _request, status| {
        Some((status, Json(json!({ "code": error.code, "message": error.message }))))
    });
}
