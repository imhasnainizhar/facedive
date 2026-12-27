//! The tools an app sees: names, descriptions, hints and dispatch. Those about tasks and events call an action of
//! `agent::actions` with `Source::Connection`, those about runs and schedules call `work`; a refusal comes back as a
//! tool error the model can read, not as an HTTP error (docs/architecture/connector.md).

use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::ToSpan;
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::agent::actions::{self, AddEvent, AddTask, ChangeEvent, ChangeTask, ItemRef, Source, TaskState};
use crate::agent::item::{self, Item};
use crate::connect::grants::Caller;
use crate::connect::work::{self, Finished, Report};
use crate::models::{AiChange, ChangeState, ConnectCall};
use crate::planner;

/// The most a result may hold; a longer one is cut and says so.
const MAX_RESULT_CHARS: usize = 100_000;
/// How long the same call returns the item it made (BR-CON-15).
const REPEAT_MINUTES: i64 = 10;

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

impl Outcome {
    fn done(value: &Value) -> Self {
        Outcome {
            text: value.to_string(),
            is_error: false,
        }
    }

    fn refused(text: impl Into<String>) -> Self {
        Outcome {
            text: text.into(),
            is_error: true,
        }
    }
}

const READ: Hints = Hints {
    read_only_hint: true,
    destructive_hint: false,
    idempotent_hint: true,
    open_world_hint: false,
};
const ADD: Hints = Hints {
    read_only_hint: false,
    destructive_hint: false,
    idempotent_hint: false,
    open_world_hint: false,
};
// ChatGPT counts overwriting as destructive.
const EDIT: Hints = Hints {
    read_only_hint: false,
    destructive_hint: true,
    idempotent_hint: true,
    open_world_hint: false,
};
const ASK: Hints = Hints {
    read_only_hint: false,
    destructive_hint: false,
    idempotent_hint: true,
    open_world_hint: false,
};

const DATE: &str = "Day as YYYY-MM-DD, like 2026-12-29.";
const TIME: &str = "Time as HH:MM on the person's clock, like 09:30.";
const TAGS: [&str; 4] = ["work", "personal", "admin", "health"];

/// The tools, in the order they are listed.
pub fn list() -> Vec<Tool> {
    vec![
        Tool {
            name: "get_schedule",
            title: "See the schedule",
            description: "Lists the person's tasks and events from one day to another, at most 31 days, with the id \
                          of each and whether each task is done. The answer also gives today's date on the person's \
                          clock. Tasks without a date are not listed: use find_tasks for them.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "from": { "type": "string", "description": format!("First day. {DATE}") },
                    "to": { "type": "string", "description": format!("Last day, at most 31 days after the first. {DATE}") },
                },
                "required": ["from", "to"],
            }),
            annotations: READ,
        },
        Tool {
            name: "find_tasks",
            title: "Find tasks",
            description: "Finds the person's tasks, at most 50, by a piece of the title and by state.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "words": { "type": "string", "description": "A piece of the title, matched as one phrase. Capitals do not matter." },
                    "state": {
                        "type": "string",
                        "enum": ["open", "done", "overdue", "no_date"],
                        "description": "open: not done, also overdue ones and ones without a date (the default). done: finished, latest first. overdue: not done and dated before today. no_date: not done and without a date.",
                    },
                },
            }),
            annotations: READ,
        },
        Tool {
            name: "add_task",
            title: "Add a task",
            description: "Adds a task to the person's list. The person can undo it in Facedive. Sending the same \
                          arguments again within ten minutes returns the task already added.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "maxLength": 200, "description": "What to do." },
                    "date": { "type": "string", "description": DATE },
                    "start": { "type": "string", "description": format!("{TIME} Needs a date.") },
                    "minutes": { "type": "integer", "minimum": 5, "maximum": 1440, "description": "Length in minutes. Needs a start time, and the task must end by midnight. A task with a start time and no length lasts 60 minutes." },
                    "tag": { "type": "string", "enum": TAGS },
                },
                "required": ["title"],
            }),
            annotations: ADD,
        },
        Tool {
            name: "edit_task",
            title: "Change a task",
            description: "Changes a task: only the fields given are changed. The person can undo it in Facedive.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The id from get_schedule or find_tasks." },
                    "title": { "type": "string", "maxLength": 200 },
                    "date": { "type": "string", "description": DATE },
                    "start": { "type": "string", "description": format!("{TIME} Needs a date.") },
                    "minutes": { "type": "integer", "minimum": 5, "maximum": 1440, "description": "Length in minutes." },
                    "tag": { "type": "string", "enum": TAGS },
                    "done": { "type": "boolean", "description": "true marks the task done, false opens it again." },
                    "clear": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["date", "start", "tag"] },
                        "description": "Fields to empty. Clearing the date also clears the start time and the length; clearing the start time also clears the length.",
                    },
                },
                "required": ["id"],
            }),
            annotations: EDIT,
        },
        Tool {
            name: "add_event",
            title: "Add an event",
            description: "Adds an event to the person's calendar. The person can undo it in Facedive. Sending the \
                          same arguments again within ten minutes returns the event already added.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "maxLength": 200 },
                    "date": { "type": "string", "description": format!("Day it starts. {DATE}") },
                    "start": { "type": "string", "description": TIME },
                    "end_date": { "type": "string", "description": format!("Day it ends; the start day when left out. {DATE}") },
                    "end": { "type": "string", "description": TIME },
                },
                "required": ["title", "date", "start", "end"],
            }),
            annotations: ADD,
        },
        Tool {
            name: "edit_event",
            title: "Change an event",
            description: "Changes an event: only the fields given are changed. Giving only a day or a start time \
                          moves the whole event and keeps its length. Events that came from Google Calendar cannot \
                          be changed. The person can undo it in Facedive.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The id from get_schedule." },
                    "title": { "type": "string", "maxLength": 200 },
                    "date": { "type": "string", "description": format!("Day it starts. {DATE}") },
                    "start": { "type": "string", "description": TIME },
                    "end_date": { "type": "string", "description": format!("Day it ends. {DATE}") },
                    "end": { "type": "string", "description": TIME },
                },
                "required": ["id"],
            }),
            annotations: EDIT,
        },
        Tool {
            name: "ask_to_delete",
            title: "Ask to delete",
            description: "Asks the person whether to delete tasks or events. Nothing is deleted by this call: the \
                          person answers inside Facedive.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "items": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 50,
                        "items": {
                            "type": "object",
                            "properties": {
                                "kind": { "type": "string", "enum": ["task", "event"] },
                                "id": { "type": "string", "description": "The id from get_schedule or find_tasks." },
                            },
                            "required": ["kind", "id"],
                        },
                    },
                },
                "required": ["items"],
            }),
            annotations: ASK,
        },
        Tool {
            name: "take_due_work",
            title: "Take due work",
            description: "Gives this app the oldest run the person planned for their own app whose time has come: its \
                          title, their own instructions and the time they planned it for. Each run is given out once, \
                          to one app, and is then shown as running until its result arrives through finish_work. The \
                          answer also says how many more are waiting, or that nothing is due.",
            input_schema: json!({ "type": "object", "properties": {} }),
            annotations: ADD,
        },
        Tool {
            name: "finish_work",
            title: "Send back a result",
            description: "Saves the result of a run that this app got from take_due_work and shows it to the person \
                          in Facedive. A result sent after more than an hour is still saved. A run keeps its first \
                          result, and one that the person stopped takes none.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "run_id": { "type": "string", "description": "The run_id from take_due_work." },
                    "result": { "type": "string", "minLength": 1, "maxLength": 50000, "description": "What came of the work, as text for the person. When it failed, why." },
                    "failed": { "type": "boolean", "description": "true when the work could not be done." },
                },
                "required": ["run_id", "result"],
            }),
            annotations: ASK,
        },
        Tool {
            name: "report_schedules",
            title: "Show this app's schedules",
            description: "Shows the schedules that exist inside this app on the person's Facedive calendar, labelled \
                          as reported by this app. The list replaces the one this app sent before, so it must be \
                          whole; an empty list removes it. It starts and changes nothing in either app.",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "schedules": {
                        "type": "array",
                        "maxItems": 50,
                        "items": {
                            "type": "object",
                            "properties": {
                                "name": { "type": "string", "minLength": 1, "maxLength": 200 },
                                "runs_when": { "type": "string", "minLength": 1, "maxLength": 200, "description": "When it runs, in words, like \"every weekday at 9:00\"." },
                                "next_at": { "type": "string", "description": "When it runs next, with the offset, like 2026-12-29T09:00:00+01:00. Leave it out when unknown: the schedule is then listed but not on the calendar." },
                            },
                            "required": ["name", "runs_when"],
                        },
                    },
                },
                "required": ["schedules"],
            }),
            // It overwrites only what this app reported itself, nothing of the person's.
            annotations: ASK,
        },
    ]
}

#[derive(Deserialize)]
struct Schedule {
    from: String,
    to: String,
}

#[derive(Deserialize)]
struct Search {
    words: Option<String>,
    state: Option<TaskState>,
}

#[derive(Deserialize)]
struct Questions {
    items: Vec<ItemRef>,
}

/// Runs the tool `name` for `caller`. An unknown name is the protocol's error, so the answer is `None`. The same tool
/// with the same arguments from one connection within ten minutes returns the first item (BR-CON-15).
pub async fn call(caller: &Caller, name: &str, arguments: Value) -> laravel::Result<Option<Outcome>> {
    if !list().iter().any(|tool| tool.name == name) {
        return Ok(None);
    }

    let arguments = if arguments.is_null() { json!({}) } else { arguments };
    let outcome = match run(caller, name, arguments).await {
        Ok(outcome) => outcome,
        Err(error) if error.status().is_server_error() => {
            tracing::error!(%error, tool = name, "a connected app's tool call failed");
            Outcome::refused("Facedive could not do this because of a fault on its side. Try again in a moment.")
        }
        Err(error) => Outcome::refused(error.to_string()),
    };

    Ok(Some(Outcome {
        text: cut(outcome.text),
        ..outcome
    }))
}

async fn run(caller: &Caller, name: &str, arguments: Value) -> laravel::Result<Outcome> {
    let user = &caller.user;
    let source = Source::Connection(caller.connection.id);

    match name {
        "get_schedule" => {
            let Schedule { from, to } = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };
            let mut schedule = actions::get_schedule(user, &from, &to).await?;
            schedule["today"] = json!(planner::local_now(user).date().to_string());
            schedule["timezone"] = json!(user.timezone);

            Ok(Outcome::done(&schedule))
        }
        "find_tasks" => {
            let Search { words, state } = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };

            actions::find_tasks(user, words.as_deref(), state.unwrap_or(TaskState::Open))
                .await
                .map(|found| Outcome::done(&found))
        }
        "add_task" => {
            let input: AddTask = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };

            added_once(caller, name, &arguments, New::Task(input)).await
        }
        "add_event" => {
            let input: AddEvent = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };

            added_once(caller, name, &arguments, New::Event(input)).await
        }
        "edit_task" => {
            let input: ChangeTask = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };

            actions::edit_task(user, source, input)
                .await
                .map(|edited| Outcome::done(&edited))
        }
        "edit_event" => {
            let input: ChangeEvent = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };

            actions::edit_event(user, source, input)
                .await
                .map(|edited| Outcome::done(&edited))
        }
        "ask_to_delete" => {
            let Questions { items } = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };

            ask(caller, source, items).await
        }
        "take_due_work" => work::take(caller).await.map(|taken| Outcome::done(&taken)),
        "finish_work" => {
            let input: Finished = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };

            work::finish(caller, input).await.map(|saved| Outcome::done(&saved))
        }
        "report_schedules" => {
            let input: Report = match read(name, &arguments) {
                Ok(input) => input,
                Err(outcome) => return Ok(outcome),
            };

            work::report(caller, input).await.map(|shown| Outcome::done(&shown))
        }
        _ => unreachable!("`call` checked the name against the list"),
    }
}

fn read<T: DeserializeOwned>(tool: &str, arguments: &Value) -> Result<T, Outcome> {
    serde_json::from_value(arguments.clone()).map_err(|error| {
        Outcome::refused(format!(
            "The arguments do not fit {tool}: {error}. Check the tool's input schema and call it again."
        ))
    })
}

/// Where the person answers delete questions.
fn questions_address() -> String {
    format!("{}/settings/apps", laravel::config().app.url)
}

/// Asks about the items that are not already waiting for an answer. A repeat never piles a second question on the
/// first.
async fn ask(caller: &Caller, source: Source, items: Vec<ItemRef>) -> laravel::Result<Outcome> {
    let user = &caller.user;
    let mut new = Vec::new();

    for item in items {
        // A malformed id is left in, so that the action refuses it in words.
        let waiting = match item.id.parse::<Uuid>() {
            Ok(id) => {
                AiChange::query()
                    .filter(
                        AiChange::user_id.eq(user.id)
                            & AiChange::item_id.eq(id)
                            & AiChange::state.eq(ChangeState::Asked),
                    )
                    .count()
                    .await?
                    > 0
            }
            Err(_) => false,
        };
        if !waiting {
            new.push(item);
        }
    }

    let address = questions_address();
    if new.is_empty() {
        return Ok(Outcome::done(&json!({
            "asked": [],
            "result": format!(
                "These are already waiting for the person's answer. Nothing is deleted until the person says yes inside Facedive, at {address}."
            ),
        })));
    }

    let mut asked = actions::ask_to_delete(user, source, &new).await?;
    asked["result"] = json!(format!(
        "The person has been asked. Nothing is deleted: the delete waits for the person's yes inside Facedive, at {address}. Asking again will not change that."
    ));

    Ok(Outcome::done(&asked))
}

/// What an add tool was asked to make.
#[derive(Clone)]
enum New {
    Task(AddTask),
    Event(AddEvent),
}

/// Adds an item once for the same call within ten minutes: the first call makes it and writes `connect_calls`; a repeat
/// finds the row and returns the item. Two calls at once both make an item, and the loser's transaction ends at the
/// primary key, which takes its item back and returns the winner's.
async fn added_once(caller: &Caller, tool: &str, arguments: &Value, new: New) -> laravel::Result<Outcome> {
    let fingerprint = fingerprint(tool, arguments);

    if let Some(first) = earlier(caller, &fingerprint).await? {
        return Ok(repeated(caller, &first));
    }

    let connection_id = caller.connection.id;
    let source = Source::Connection(connection_id);
    let made = db::transaction(async |_| {
        let added = match new.clone() {
            New::Task(input) => actions::add_task(&caller.user, source, input).await?,
            New::Event(input) => actions::add_event(&caller.user, source, input).await?,
        };
        create!(ConnectCall {
            connection_id,
            fingerprint: &fingerprint,
            item_kind: added.item.kind(),
            item_id: added.item.id(),
        })
        .await?;

        Ok(added)
    })
    .await;

    match made {
        Ok(added) => Ok(Outcome::done(&added.reply)),
        Err(error) if db::is_unique_violation(&error) => match earlier(caller, &fingerprint).await? {
            Some(first) => Ok(repeated(caller, &first)),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// The item the same call made within ten minutes. An older row is dropped, and so is one whose item is gone, so
/// neither blocks a new item.
async fn earlier(caller: &Caller, fingerprint: &str) -> laravel::Result<Option<Item>> {
    let same = || ConnectCall::connection_id.eq(caller.connection.id) & ConnectCall::fingerprint.eq(fingerprint);
    let cutoff = laravel::now().minus(REPEAT_MINUTES.minutes()).timestamp();

    ConnectCall::query()
        .filter(same() & ConnectCall::created_at.lt(cutoff))
        .delete()
        .await?;

    let Some(row) = ConnectCall::query().filter(same()).first().await? else {
        return Ok(None);
    };
    let item = Item::live(&caller.user, row.item_kind, row.item_id).await?;
    if item.is_none() {
        ConnectCall::query().filter(same()).delete().await?;
    }

    Ok(item)
}

fn repeated(caller: &Caller, first: &Item) -> Outcome {
    let mut reply = item::added(&caller.user, first);
    let added = reply["result"].as_str().unwrap_or_default().to_owned();
    reply["repeated"] = json!(true);
    reply["result"] = json!(format!(
        "Nothing new was added, because the same call was made a moment ago. It made this: {added} To add a second one, change the title."
    ));

    Outcome::done(&reply)
}

/// The SHA-256 of the tool and its arguments with the keys in order, so the same call is always the same short key.
fn fingerprint(tool: &str, arguments: &Value) -> String {
    hex::encode(Sha256::digest(format!("{tool}\n{}", sorted(arguments))))
}

fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();

            Value::Object(
                keys.into_iter()
                    .map(|key| (key.clone(), sorted(&map[key])))
                    .collect::<Map<_, _>>(),
            )
        }
        Value::Array(values) => Value::Array(values.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

fn cut(text: String) -> String {
    if text.chars().count() <= MAX_RESULT_CHARS {
        return text;
    }

    let mut cut: String = text.chars().take(MAX_RESULT_CHARS - 200).collect();
    cut.push_str("\n[Cut here: the answer was too long. Ask for fewer days or add words to narrow the search.]");

    cut
}
