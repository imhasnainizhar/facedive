//! What the three adapters share: sending a request and reading its answer, what each failure means for a run, and
//! the words that go to and come back from a provider. The provider's answer is untrusted.

use std::error::Error as StdError;
use std::io::ErrorKind;

use laravel::http::client::{Error as HttpError, PendingRequest};
use laravel::prelude::*;
use serde_json::Value;

use crate::models::{Run, User};
use crate::planner;
use crate::runs::power::Trouble;
use crate::runs::reason::Reason;

/// What a run may spend when the plan names no limit (BR-RUN-30).
pub const DEFAULT_SPEND_CENTS: i32 = 200;

/// How many pages of a list an adapter reads before it gives up looking.
pub const MAX_PAGES: usize = 20;

const RESULT_LIMIT: usize = 200_000;
const CUT_NOTE: &str = "\n\n[Cut here: the answer is longer than 200,000 characters.]";
pub const NO_ANSWER: &str = "The agent finished without writing an answer.";

/// What the agent is told about its job, at either provider (BR-RUN-28).
pub const AGENT_INSTRUCTIONS: &str = "You carry out one piece of scheduled work for a person, alone. Nobody can answer \
questions while you work, so never ask any: make reasonable choices and say which ones you made. You have no access \
to Facedive or to the person's tasks, events or other data; if the work needs them, say what is missing and do what \
you can without them. When the work is done, end with one final message that holds the complete answer, because only \
that message is kept.";

/// What a call came back with. `body` is `Null` when the answer was not JSON.
pub struct Reply {
    pub status: u16,
    pub body: Value,
}

/// What a failed answer means, which depends on the call.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    /// The call that names the model: a 404 means the model is gone.
    Model,
    /// The routine's one call, which is never repeated: a 5xx is not a certain "no".
    Routine,
    /// The call that hands over the work: a 5xx may have been acted on, so it is not a certain "no".
    Send,
}

/// Sends `request` with the time limit of 15 seconds. A failure to get an answer is `Later` only when nothing can
/// have left; a timeout or a dropped connection may have reached the provider, so it is `Unknown`.
pub async fn call(request: PendingRequest) -> Result<Reply, Trouble> {
    match request.timeout(15.seconds()).await {
        Ok(response) => Ok(Reply {
            status: response.status().as_u16(),
            body: response.json().unwrap_or(Value::Null),
        }),
        Err(HttpError::Connection(error)) if !error.is_timeout() && never_left(&error) => Err(Trouble::Later),
        Err(HttpError::Connection(_)) => Err(Trouble::Unknown),
        Err(_) => Err(Trouble::No(Reason::Other)),
    }
}

/// Whether the connection was refused or the host not found, so the request cannot have reached the provider.
fn never_left(error: &(dyn StdError + 'static)) -> bool {
    let mut cause = Some(error);
    while let Some(error) = cause {
        let refused = error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == ErrorKind::ConnectionRefused);
        if refused || error.to_string().starts_with("dns error") {
            return true;
        }
        cause = error.source();
    }

    false
}

impl Reply {
    /// The body of a 2xx answer, or what the failure means.
    pub fn into_body(self, kind: Kind) -> Result<Value, Trouble> {
        if (200..300).contains(&self.status) {
            Ok(self.body)
        } else {
            Err(trouble_of(self.status, &self.body, kind))
        }
    }
}

fn trouble_of(status: u16, body: &Value, kind: Kind) -> Trouble {
    let routine_limited = kind == Kind::Routine && status == 429;

    match status {
        400 | 402 | 429 if !routine_limited && says_out_of_credit(body) => Trouble::No(Reason::NoCredit),
        401 | 403 => Trouble::No(Reason::KeyRefused),
        402 => Trouble::No(Reason::NoCredit),
        404 if kind == Kind::Model => Trouble::No(Reason::ModelGone),
        404 if kind == Kind::Routine => Trouble::No(Reason::NoRoutine),
        429 if routine_limited => Trouble::No(Reason::RateLimited),
        429 => Trouble::Later,
        500..=599 if matches!(kind, Kind::Routine | Kind::Send) => Trouble::Unknown,
        500..=599 => Trouble::Later,
        400..=499 => Trouble::No(Reason::Other),
        _ => Trouble::Unknown,
    }
}

/// Providers say "out of credit" with the status of a bad request or of too many requests.
fn says_out_of_credit(body: &Value) -> bool {
    let text = body.to_string().to_lowercase();

    ["quota", "credit balance", "credit_balance", "billing", "out of credit"]
        .iter()
        .any(|words| text.contains(words))
}

/// `token` as one value of a query string.
pub fn encode(token: &str) -> String {
    token
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(byte).to_string(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// An id a provider gave, if it is safe to put in a path.
pub fn safe_id(id: &Value) -> Result<String, Trouble> {
    match id.as_str() {
        Some(id)
            if !id.is_empty()
                && id.len() <= 200
                && id.chars().all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)) =>
        {
            Ok(id.to_owned())
        }
        _ => Err(Trouble::Unknown),
    }
}

/// A cost the provider gave in cents, kept inside what a row holds.
pub fn cents(value: i64) -> i32 {
    value.clamp(0, i64::from(i32::MAX)) as i32
}

/// What a run sends: one line with the date, time and zone of the person, then their own instructions (BR-RUN-28).
pub async fn work_of(run: &Run) -> Result<String, Trouble> {
    let person = User::query()
        .filter(User::id.eq(run.user_id))
        .first()
        .await
        .map_err(|_| Trouble::Later)?
        .ok_or(Trouble::No(Reason::Other))?;
    let when = run
        .starts_at
        .to_zoned_datetime(planner::zone(&person))
        .format("%A %-d %B %Y, %H:%M");

    Ok(format!(
        "For the person you work for it is {when} ({}).\n\n{}",
        person.timezone, run.instructions
    ))
}

/// The pieces of an answer as one text: without NUL, which the database refuses, and cut at 200,000 characters.
pub fn answer_of(pieces: &[String]) -> String {
    let text = pieces.join("\n\n").replace('\0', "");
    let text = text.trim();

    match text.char_indices().nth(RESULT_LIMIT) {
        Some((end, _)) => format!("{}{CUT_NOTE}", &text[..end]),
        None => text.to_owned(),
    }
}

/// What a run that did not finish leaves behind, if the agent wrote anything.
pub fn partial(pieces: &[String]) -> Option<String> {
    Some(answer_of(pieces)).filter(|text| !text.is_empty())
}

/// The answer of a run that finished.
pub fn finished(pieces: &[String]) -> String {
    partial(pieces).unwrap_or_else(|| NO_ANSWER.to_owned())
}
