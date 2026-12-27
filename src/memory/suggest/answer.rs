use laravel::db::{self, Builder};
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::Sometimes;

use super::fit::{Calendar, fits, placeable};
use crate::agent::actions::Source;
use crate::agent::changes;
use crate::agent::item::Item;
use crate::http::payloads::{ChangePayload, UndoAllPayload};
use crate::memory::store;
use crate::models::{AiChange, AiTurn, Suggestion, SuggestionState, Task, TurnStatus, User};
use crate::planner;
use crate::planner::tasks::{self, Creation, EditTask, NewTask};

/// The query of GET /suggestions.
#[laravel::query]
pub struct SuggestionRange {
    pub from: Date,
    pub to: Date,
}

/// The body of POST /suggestions/accept and /dismiss.
#[laravel::input]
#[validate(authenticated)]
pub struct SuggestionIds {
    #[validate(required)]
    pub ids: Vec<Uuid>,
}

/// The person's open suggestions in the order of the week. A finished draft ends those of earlier ones, also when it
/// suggested nothing and so never called the tool that deletes them (BR-MEM-21).
async fn still_open(user: &User) -> laravel::Result<Builder<Suggestion>> {
    let finished: Option<Timestamp> = AiTurn::query()
        .filter(AiTurn::user_id.eq(user.id) & AiTurn::draft_first.is_not_null())
        .filter(AiTurn::status.eq(TurnStatus::Done))
        .max(AiTurn::created_at)
        .await?;

    let mut open = Suggestion::query()
        .filter(Suggestion::user_id.eq(user.id) & Suggestion::state.eq(SuggestionState::Open))
        .order_by(Suggestion::due_on.asc())
        .order_by(Suggestion::start_minute.asc());
    if let Some(finished) = finished {
        let since = AiTurn::query()
            .filter(AiTurn::user_id.eq(user.id) & AiTurn::created_at.ge(finished))
            .select_column(AiTurn::id);
        open = open.filter(Suggestion::turn_id.is_in(since));
    }

    Ok(open)
}

/// Those that could still be accepted. A blocker that goes away brings its suggestion back.
pub async fn open_between(user: &User, from: Date, to: Date) -> laravel::Result<Vec<Suggestion>> {
    let from = from.max(planner::local_now(user).date());
    if to < from || !planner::in_calendar(from) || !planner::in_calendar(to) {
        return Ok(Vec::new());
    }

    let open = still_open(user)
        .await?
        .filter(Suggestion::due_on.between(from, to))
        .get()
        .await?;
    let (Some(first), Some(last)) = (open.first(), open.last()) else {
        return Ok(open);
    };
    let calendar = Calendar::load(user, first.due_on, last.due_on).await?;
    let tasks = placeable(user, tasks_of(&open)).get().await?;

    let mut fitting = Vec::new();
    for suggestion in open {
        if fits(user, &calendar, &tasks, &suggestion)? {
            fitting.push(suggestion);
        }
    }

    Ok(fitting)
}

fn tasks_of(suggestions: &[Suggestion]) -> Vec<Uuid> {
    suggestions.iter().filter_map(|suggestion| suggestion.task_id).collect()
}

/// The person first, so that a second press waits and then finds nothing open. Then every task before the first write:
/// adding a block locks the person against every insert, also that of an edit that holds one of these tasks.
pub async fn accept(user: &User, ids: &[Uuid]) -> laravel::Result<UndoAllPayload> {
    db::transaction(async |_| {
        store::hold(user.id).await?;
        let open = still_open(user)
            .await?
            .filter(Suggestion::id.is_in(ids.to_vec()))
            .get()
            .await?;
        let tasks = placeable(user, tasks_of(&open))
            .order_by(Task::id.asc())
            .lock_for_update()
            .get()
            .await?;

        let (mut made, mut left) = (Vec::new(), 0);
        for mut suggestion in open {
            let Some((change, item)) = place(user, &tasks, &suggestion).await? else {
                left += 1;
                continue;
            };
            update!(suggestion {
                state: SuggestionState::Accepted,
                change_id: Some(change.id),
            })
            .await?;
            made.push(ChangePayload::new(&change, Some(item.payload())));
        }

        Ok(UndoAllPayload { changes: made, left })
    })
    .await
}

/// `None` when it no longer fits. The calendar is read again for each, because the one before may have filled it.
async fn place(user: &User, tasks: &[Task], suggestion: &Suggestion) -> laravel::Result<Option<(AiChange, Item)>> {
    let calendar = Calendar::load(user, suggestion.due_on, suggestion.due_on).await?;
    if !fits(user, &calendar, tasks, suggestion)? {
        return Ok(None);
    }

    let source = Source::Turn(suggestion.turn_id);
    let (day, start, minutes) = (suggestion.due_on, suggestion.start_minute, suggestion.duration_minutes);
    let (change, task) = match suggestion.task_id {
        Some(id) => {
            let input = EditTask {
                title: Sometimes::Missing,
                status: Sometimes::Missing,
                due_on: Sometimes::Present(Some(day)),
                start_minute: Sometimes::Present(Some(start)),
                duration_minutes: Sometimes::Present(Some(minutes)),
                tag: Sometimes::Missing,
            };
            let edited = tasks::edit(user, &id.to_string(), &input).await?;
            let change = changes::record_edit(
                user,
                source,
                &Item::Task(edited.before),
                &Item::Task(edited.after.clone()),
            )
            .await?
            // A task without a time that gets one has changed.
            .or_abort(500)?;

            (change, edited.after)
        }
        None => {
            let input = NewTask {
                key: uuid7(),
                title: suggestion.title.clone(),
                due_on: Some(day),
                start_minute: Some(start),
                duration_minutes: Some(minutes),
                tag: suggestion.tag,
            };
            let task = match tasks::create(user, &input).await? {
                Creation::Created(task) | Creation::Repeated(task) => task,
                Creation::AtLimit => return Ok(None),
            };
            let change = changes::record_add(user, source, &Item::Task(task.clone())).await?;

            (change, task)
        }
    };

    Ok(Some((change, Item::Task(task))))
}

pub async fn dismiss(user: &User, ids: &[Uuid]) -> laravel::Result<()> {
    db::transaction(async |_| {
        store::hold(user.id).await?;
        update!(Suggestion::query()
            .filter(Suggestion::user_id.eq(user.id) & Suggestion::id.is_in(ids.to_vec()))
            .filter(Suggestion::state.eq(SuggestionState::Open))
        {
            state: SuggestionState::Dismissed,
        })
        .await?;

        Ok(())
    })
    .await
}
