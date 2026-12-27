//! The tools the model sees. The person comes from the running agent, never from an argument (BR-AGT-05).
//! Dates are `YYYY-MM-DD` and times `HH:MM` on the person's clock; an invalid value comes back to the model as a
//! refused call with the reason the person would have read.
//!
//! The tools that write are `sequential`: two at once could lock the person and the turn in opposite order.

use laravel::ai::{self, Agent, PendingStep, Tools};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::Value;

use crate::agent::actions::{self, AddEvent, AddTask, ChangeEvent, ChangeTask, Source};
use crate::agent::refusal::refuse;
use crate::memory::suggest::{self, MAX_PROPOSED, ProposedTime};
use crate::models::{Tag, User};

pub use crate::agent::actions::{Clearable, ItemRef, TaskState};

/// All a drafted week is offered: it looks and suggests, and nothing is kept until the person accepts (BH-MEM-16).
const DRAFT_TOOLS: [&str; 3] = ["get_schedule", "find_tasks", "suggest_times"];

/// The running agent: whose tasks and events it may touch, and the turn its changes belong to.
pub struct PlannerAgent {
    pub user_id: Uuid,
    pub turn_id: Uuid,
}

// The step limit is `run::MAX_STEPS`, set on each call.
#[ai::agent]
impl Agent for PlannerAgent {
    fn instructions(&self) -> String {
        super::prompt::instructions()
    }

    fn tools(&self) -> Tools<Self> {
        // A tool added here also needs its sentence in `notice::activity_of`, or the panel says "Thinking" while it runs.
        ai::tools![
            get_schedule,
            find_tasks,
            add_task,
            edit_task,
            add_event,
            edit_event,
            ask_to_delete,
            suggest_times
        ]
    }

    async fn prepare_step(&self, step: PendingStep) -> laravel::Result<PendingStep> {
        Ok(match suggest::draft_of(self.turn_id).await? {
            Some(draft) => step.only_tools(DRAFT_TOOLS).with_instructions(format!(
                "{}\n\n{}",
                self.instructions(),
                draft.instructions()
            )),
            None => step.without_tools(["suggest_times"]),
        })
    }
}

impl PlannerAgent {
    fn source(&self) -> Source {
        Source::Turn(self.turn_id)
    }

    async fn person(&self) -> laravel::Result<User> {
        User::query()
            .filter(User::id.eq(self.user_id))
            .first()
            .await?
            .or_abort(404)
    }

    /// The framework runs a call of a tool that was not offered, so each tool that writes asks first.
    async fn may_change(&self) -> laravel::Result<()> {
        if suggest::draft_of(self.turn_id).await?.is_some() {
            return Err(refuse(
                "Only suggest times now. Nothing is changed until the person accepts.",
            ));
        }

        Ok(())
    }
}

/// The person's tasks and events from one day to another, with ids and whether each task is done. Tasks without a
/// date are not listed here: use find_tasks for them.
#[ai::tool]
pub async fn get_schedule(
    agent: &PlannerAgent,
    /// First day, `YYYY-MM-DD`.
    from: String,
    /// Last day, `YYYY-MM-DD`: at most 31 days in all, counting the first and the last.
    to: String,
) -> laravel::Result<Value> {
    actions::get_schedule(&agent.person().await?, &from, &to).await
}

/// Finds the person's tasks, at most 50.
#[ai::tool]
pub async fn find_tasks(
    agent: &PlannerAgent,
    /// A piece of the title, matched as one phrase: "call bank" does not find "Call the bank". Capitals do not matter.
    words: Option<String>,
    /// `open`: every task that is not done, also overdue ones and ones without a date. `done`: finished tasks, latest
    /// first. `overdue`: not done and dated before today. `no_date`: not done and without a date.
    state: TaskState,
) -> laravel::Result<Value> {
    actions::find_tasks(&agent.person().await?, words.as_deref(), state).await
}

/// Adds a task. Every change can be undone by the person.
#[ai::tool(sequential)]
pub async fn add_task(
    agent: &PlannerAgent,
    /// What to do, at most 200 characters.
    title: String,
    /// Day, `YYYY-MM-DD`.
    date: Option<String>,
    /// Start time, `HH:MM`; needs a date.
    start: Option<String>,
    /// Length in minutes, 5 to 1440; needs a start time, and the task must end by midnight. Leave it out and a task
    /// with a start time lasts 60 minutes.
    minutes: Option<i16>,
    tag: Option<Tag>,
) -> laravel::Result<Value> {
    agent.may_change().await?;
    let input = AddTask {
        title,
        date,
        start,
        minutes,
        tag,
    };

    actions::add_task(&agent.person().await?, agent.source(), input)
        .await
        .map(|added| added.reply)
}

/// Changes a task: only the fields given are changed.
#[ai::tool(sequential)]
#[allow(clippy::too_many_arguments, reason = "the arguments are the tool's schema")]
pub async fn edit_task(
    agent: &PlannerAgent,
    /// The id from get_schedule or find_tasks.
    id: String,
    title: Option<String>,
    /// Day, `YYYY-MM-DD`.
    date: Option<String>,
    /// Start time, `HH:MM`; needs a date.
    start: Option<String>,
    /// Length in minutes, 5 to 1440; needs a start time, and the task must end by midnight. Leave it out and the
    /// length stays as it is, or is 60 minutes when the task had no start time before.
    minutes: Option<i16>,
    tag: Option<Tag>,
    /// Mark the task done or open again.
    done: Option<bool>,
    /// Fields to empty: `date`, `start` or `tag`. Clearing the date also clears the start time and the length; clearing
    /// the start time also clears the length.
    clear: Option<Vec<Clearable>>,
) -> laravel::Result<Value> {
    agent.may_change().await?;
    let input = ChangeTask {
        id,
        title,
        date,
        start,
        minutes,
        tag,
        done,
        clear,
    };

    actions::edit_task(&agent.person().await?, agent.source(), input).await
}

/// Adds an event. Every change can be undone by the person.
#[ai::tool(sequential)]
pub async fn add_event(
    agent: &PlannerAgent,
    /// At most 200 characters.
    title: String,
    /// Day it starts, `YYYY-MM-DD`.
    date: String,
    /// Start time, `HH:MM`.
    start: String,
    /// Day it ends, `YYYY-MM-DD`; the start day when omitted.
    end_date: Option<String>,
    /// End time, `HH:MM`.
    end: String,
) -> laravel::Result<Value> {
    agent.may_change().await?;
    let input = AddEvent {
        title,
        date,
        start,
        end_date,
        end,
    };

    actions::add_event(&agent.person().await?, agent.source(), input)
        .await
        .map(|added| added.reply)
}

/// Changes an event: only the fields given are changed. Giving only a day or a start time moves the whole event and
/// keeps its length. Events that came from Google Calendar cannot be changed.
#[ai::tool(sequential)]
pub async fn edit_event(
    agent: &PlannerAgent,
    /// The id from get_schedule.
    id: String,
    title: Option<String>,
    /// Day it starts, `YYYY-MM-DD`.
    date: Option<String>,
    /// Start time, `HH:MM`.
    start: Option<String>,
    /// Day it ends, `YYYY-MM-DD`; with an end time and no end day, the day it starts.
    end_date: Option<String>,
    /// End time, `HH:MM`.
    end: Option<String>,
) -> laravel::Result<Value> {
    agent.may_change().await?;
    let input = ChangeEvent {
        id,
        title,
        date,
        start,
        end_date,
        end,
    };

    actions::edit_event(&agent.person().await?, agent.source(), input).await
}

/// Asks the person whether to delete these items. Nothing is deleted by this call: the person decides.
#[ai::tool(sequential)]
pub async fn ask_to_delete(
    agent: &PlannerAgent,
    // `max_items` takes only a literal: keep it, and the line below, equal to `MAX_ASKED_ITEMS`.
    /// At most 50 items.
    #[validate(max_items = 50)]
    items: Vec<ItemRef>,
) -> laravel::Result<Value> {
    agent.may_change().await?;
    actions::ask_to_delete(&agent.person().await?, agent.source(), &items).await
}

/// Suggests times for the days being planned. Nothing goes on the calendar until the person accepts. The blocks that
/// fit are kept and the others come back with the reason: call again with corrected ones only.
#[ai::tool(sequential)]
pub async fn suggest_times(
    agent: &PlannerAgent,
    // `max_items` takes only a literal: keep it, and the line below, equal to `MAX_PROPOSED`.
    /// At most 50 blocks.
    #[validate(max_items = 50)]
    times: Vec<ProposedTime>,
) -> laravel::Result<Value> {
    if times.len() > MAX_PROPOSED {
        return Err(refuse(format!("Suggest at most {MAX_PROPOSED} blocks at a time.")));
    }

    suggest::suggest_times(&agent.person().await?, agent.turn_id, times).await
}
