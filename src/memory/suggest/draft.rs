use laravel::str::{Uuid, uuid7};
use laravel::time::civil::Date;
use laravel::validation::InvalidInput;

use crate::agent::{self, NewTurn, Sent};
use crate::models::{AiTurn, User};
use crate::planner::{self, OUTSIDE_CALENDAR, Week};

const MESSAGE: &str = "Plan my week";

/// The body of POST /week-draft.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct DraftWeek {
    /// Any day of the week to plan.
    pub week_start: Date,
}

/// The days a "Plan my week" turn places blocks on.
#[derive(Clone, Copy)]
pub struct Draft {
    pub first: Date,
    pub last: Date,
}

impl Draft {
    pub fn instructions(&self) -> String {
        let named = |day: Date| format!("{} {day}", day.strftime("%A"));

        format!(
            "The person pressed Plan my week. Draft the days from {} to {}. Look at the schedule and the open tasks, \
             then call suggest_times. A task that has a day stays on that day, unless it has passed. In this answer you \
             only suggest: add and change nothing, and do not say that anything is on the calendar, because the person \
             accepts or dismisses each suggestion.",
            named(self.first),
            named(self.last),
        )
    }
}

/// `None` for a turn that "Plan my week" did not start.
pub async fn draft_of(turn_id: Uuid) -> laravel::Result<Option<Draft>> {
    let turn = AiTurn::find(turn_id).await?;

    Ok(turn.and_then(|turn| {
        Some(Draft {
            first: turn.draft_first?,
            last: turn.draft_last?,
        })
    }))
}

/// Starts the agent turn "Plan my week" for the days left of that week. Fails as POST /agent/turns does.
pub async fn draft_week(user: &User, week_start: Date) -> laravel::Result<Sent> {
    let refused = |message: &str| {
        let mut errors = InvalidInput::new();
        errors.add("weekStart", message);
        laravel::Error::from(errors)
    };

    if !planner::in_calendar(week_start) {
        return Err(refused(OUTSIDE_CALENDAR));
    }
    let week = Week::containing(week_start)?;
    let last = week.end()?;
    let today = planner::local_now(user).date();
    if last < today {
        return Err(refused("That week is over."));
    }

    let input = NewTurn {
        key: uuid7(),
        chat_id: None,
        message: MESSAGE.to_owned(),
        model: None,
    };
    let draft = Draft {
        first: week.start.max(today),
        last,
    };

    agent::send_as(user, &input, Some(draft)).await
}
