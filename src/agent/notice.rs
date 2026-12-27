//! What the person reads about a turn: what the agent is doing now, and what went wrong (BH-AGT-17, 35).

use laravel::ai::{InsufficientCredits, Overloaded, ProviderError, RateLimited};
use laravel::http::client::{ConnectionError, Error as HttpError};
use laravel::task;

use crate::agent::providers;
use crate::config::facedive::Facedive;
use crate::models::{NoticeCode, Provider};

/// What the panel says until the first words arrive.
pub const THINKING: &str = "Thinking";

/// What the panel says while a tool runs. A tool that is not listed here shows as `THINKING`.
pub fn activity_of(tool: &str) -> &'static str {
    match tool {
        "get_schedule" => "Looking at your schedule",
        "find_tasks" => "Looking through your tasks",
        "add_task" => "Adding a task",
        "edit_task" => "Changing a task",
        "add_event" => "Adding an event",
        "edit_event" => "Changing an event",
        "ask_to_delete" => "Preparing a question for you",
        "suggest_times" => "Suggesting times",
        _ => THINKING,
    }
}

/// Which sentence of BH-AGT-35 an error of the provider is. On the platform the key is Facedive's, so the person cannot
/// mend it: they read that the provider is not answering, and whoever runs the platform gets a report.
pub fn classify_error(error: &laravel::Error, provider: Provider) -> NoticeCode {
    let notice = what_went_wrong(error, provider);
    let about_the_key = matches!(notice, NoticeCode::KeyRefused | NoticeCode::NoCredit);
    if about_the_key && laravel::config().section::<Facedive>().pays_for_ai() {
        providers::report_own_key(provider, "was refused or is out of credit");

        return NoticeCode::Unavailable;
    }

    notice
}

fn what_went_wrong(error: &laravel::Error, provider: Provider) -> NoticeCode {
    if error.is::<InsufficientCredits>() {
        return NoticeCode::NoCredit;
    }
    if let Some(limited) = error.downcast_ref::<RateLimited>() {
        // OpenAI says "out of credit" with the status of "too many requests".
        return if provider == Provider::Openai && limited.message.contains("exceeded your current quota") {
            NoticeCode::NoCredit
        } else {
            NoticeCode::RateLimited
        };
    }
    // A stream cut in the middle, and one that stays silent too long, come as the client's own error, not as its parts.
    let connection = error.is::<ConnectionError>()
        || error
            .downcast_ref::<HttpError>()
            .is_some_and(|error| matches!(error, HttpError::Connection(_)));
    if error.is::<Overloaded>() || connection || error.is::<task::TimedOut>() {
        return NoticeCode::Unavailable;
    }
    let Some(error) = error.downcast_ref::<ProviderError>() else {
        return NoticeCode::Other;
    };

    let code = error.code.as_deref().unwrap_or_default();
    let message = error.message.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|words| message.contains(words));

    // The status alone does not tell these apart: they all come as a 400, or without one from inside a stream.
    if code == "context_length_exceeded"
        || says(&[
            "prompt is too long",
            "context window",
            "maximum context length",
            "maximum number of tokens",
        ])
    {
        return NoticeCode::TooLong;
    }
    if code == "invalid_api_key" || says(&["api key not valid", "incorrect api key"]) {
        return NoticeCode::KeyRefused;
    }
    if code == "model_not_found" || (says(&["model"]) && says(&["does not exist"])) {
        return NoticeCode::ModelGone;
    }
    if code == "insufficient_quota" || says(&["exceeded your current quota"]) {
        return NoticeCode::NoCredit;
    }
    if says(&["rate limit"]) {
        return NoticeCode::RateLimited;
    }
    if says(&["had an error while processing"]) {
        return NoticeCode::Unavailable;
    }

    match error.status {
        Some(401 | 403) => NoticeCode::KeyRefused,
        Some(402) => NoticeCode::NoCredit,
        Some(404) => NoticeCode::ModelGone,
        Some(413) => NoticeCode::TooLong,
        Some(429) => NoticeCode::RateLimited,
        Some(408 | 500..=599) => NoticeCode::Unavailable,
        _ => NoticeCode::Other,
    }
}
