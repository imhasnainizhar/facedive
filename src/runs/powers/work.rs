//! The words that go to a provider and the ones that come back. What comes back is untrusted.

use laravel::prelude::*;

use crate::models::{Run, User};
use crate::planner;
use crate::runs::power::{Trouble, later};
use crate::runs::reason::Reason;

const RESULT_LIMIT: usize = 200_000;
const CUT_NOTE: &str = "\n\n[Cut here: the answer is longer than 200,000 characters.]";
pub const NO_ANSWER: &str = "The agent finished without writing an answer.";

/// What the agent is told about its job, at either provider (BR-RUN-28).
pub const AGENT_INSTRUCTIONS: &str = "You carry out one piece of scheduled work for a person, alone. Nobody can answer \
questions while you work, so never ask any: make reasonable choices and say which ones you made. You have no access \
to Facedive or to the person's tasks, events or other data; if the work needs them, say what is missing and do what \
you can without them. When the work is done, end with one final message that holds the complete answer, because only \
that message is kept.";

/// What a run sends: one line with the date, time and zone of the person, then their own instructions (BR-RUN-28).
pub async fn work_of(run: &Run) -> Result<String, Trouble> {
    let person = User::query()
        .filter(User::id.eq(run.user_id))
        .first()
        .await
        .map_err(later)?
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
