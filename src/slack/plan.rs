//! The plan for the day, sent to one person at the time they chose (BR-SLK-03).

use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::{db, task};
use serde_json::json;

use super::{AT_ONCE, Trouble, address, call, escape, link};
use crate::config::integrations::Integrations;
use crate::models::{
    ConnectionTrouble, Event, Repeats, SlackLink, SlackReceipt, SlackWorkspace, Task, TaskStatus, User,
};
use crate::outbound::client;
use crate::planner;
use crate::runs::clock::{self, Schedule};

/// How late a plan may still arrive.
const LATE_MINUTES: i64 = 60;
const RETRY_MINUTES: i64 = 2;
const MAX_LINES: usize = 50;

/// One tick: every person whose plan is due, a few at once, then the daily look at access. One that fails does not hold
/// up the others.
pub async fn tick() -> laravel::Result<()> {
    if laravel::config().section::<Integrations>().slack().is_none() {
        return Ok(());
    }

    let now = laravel::now().timestamp();
    SlackReceipt::query()
        .filter(SlackReceipt::created_at.lt(now - 24.hours()))
        .delete()
        .await?;

    let due: Vec<SlackLink> = SlackLink::query()
        .filter(SlackLink::plan_next_at.le(now) & SlackLink::trouble.is_null())
        .order_by(SlackLink::plan_next_at)
        .get()
        .await?;
    task::map(due, AT_ONCE, async |link| {
        if let Err(error) = send_due(link.user_id).await {
            laravel::report(error);
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;

    link::check_access().await
}

pub fn next_after_now(user: &User, minute: i16) -> laravel::Result<Timestamp> {
    next_from(user, minute, planner::local_now(user).date())
}

pub fn next_from(user: &User, minute: i16, first_day: Date) -> laravel::Result<Timestamp> {
    next_after(&planner::zone(user), minute, first_day, laravel::now().timestamp())
}

fn next_after(zone: &TimeZone, minute: i16, first_day: Date, after: Timestamp) -> laravel::Result<Timestamp> {
    let daily = Schedule {
        first_on: first_day,
        start_minute: minute,
        repeats: Repeats::Daily,
    };

    Ok(clock::next_slot_after(&daily, zone, after)?.or_abort(500)?.at)
}

struct Claim {
    link: SlackLink,
    user: User,
    day: Date,
    next_at: Timestamp,
}

async fn send_due(user_id: Uuid) -> laravel::Result<()> {
    let Some(claim) = claim(user_id).await? else {
        return Ok(());
    };
    let Claim { link, user, day, .. } = &claim;
    let workspace = SlackWorkspace::find(link.workspace_id).await?.or_abort(404)?;
    let message = message(user, *day).await?;

    let sent = match workspace.bot_token() {
        Some(token) => {
            call(
                client()
                    .post(address("/api/chat.postMessage"))
                    .token(token)
                    .json(json!({
                        "channel": link.slack_user_id,
                        "text": message,
                        "mrkdwn": false,
                        "unfurl_links": false,
                        "unfurl_media": false,
                    })),
            )
            .await
        }
        None => Err(Trouble::TokenLost),
    };

    let own = SlackLink::query().filter(SlackLink::user_id.eq(user_id));
    let lost = match sent {
        Ok(_) => return Ok(()),
        Err(Trouble::Later) => {
            update!(own.filter(SlackLink::plan_next_at.eq(claim.next_at)) {
                plan_next_at: Some(laravel::now().timestamp() + RETRY_MINUTES.minutes()),
            })
            .await?;
            return Ok(());
        }
        Err(Trouble::Unknown) => {
            tracing::warn!("Slack did not say whether a plan arrived; it is not sent again");
            return Ok(());
        }
        Err(Trouble::TokenLost) => SlackLink::query().filter(SlackLink::workspace_id.eq(workspace.id)),
        Err(Trouble::Refused) => own,
    };
    update!(lost {
        trouble: Some(ConnectionTrouble::AccessLost)
    })
    .await?;

    Ok(())
}

/// Moves the plan on to its next day before anything is sent, with the link locked: neither two servers nor a crash can
/// make a second message. `None` when nothing is to be sent: another server has it, it is not the time, or the person is
/// on Basic.
async fn claim(user_id: Uuid) -> laravel::Result<Option<Claim>> {
    db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let Some(mut link) = SlackLink::query()
            .filter(SlackLink::user_id.eq(user_id) & SlackLink::plan_next_at.le(now) & SlackLink::trouble.is_null())
            .lock_for_update()
            .skip_locked()
            .first()
            .await?
        else {
            return Ok(None);
        };
        let minute = link.plan_minute.or_abort(500)?;
        let user = User::find(user_id).await?.or_abort(404)?;
        let zone = planner::zone(&user);
        let day = now.to_zoned_datetime(zone.clone()).date();

        let due_at = clock::moment(day, minute, &zone)?;
        let next_at = next_after(&zone, minute, day, now)?;
        update!(link {
            plan_next_at: Some(next_at)
        })
        .await?;

        // Slack is part of Pro and waits while a person is on Basic (BR-PLN-07).
        let send = due_at <= now && now <= due_at + LATE_MINUTES.minutes() && !user.limits_on();
        Ok(send.then_some(Claim {
            link,
            user,
            day,
            next_at,
        }))
    })
    .await
}

/// The unfinished tasks and the events of `day`, as one message.
async fn message(user: &User, day: Date) -> laravel::Result<String> {
    let zone = planner::zone(user);
    let starts = day.to_zoned_datetime(zone.clone())?.timestamp();
    let ends = day.checked_add(1.days())?.to_zoned_datetime(zone.clone())?.timestamp();
    let clock_time = |at: Timestamp| at.to_zoned_datetime(zone.clone()).format("%H:%M");

    let tasks = Task::query()
        .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null())
        .filter(Task::due_on.eq(day) & Task::status.eq(TaskStatus::Todo))
        .order_by(Task::created_at)
        .get()
        .await?;
    let events = Event::query()
        .filter(Event::user_id.eq(user.id) & Event::deleted_at.is_null())
        .filter(Event::starts_at.lt(ends) & Event::ends_at.gt(starts))
        .order_by(Event::starts_at)
        .get()
        .await?;

    let mut lines: Vec<(String, String)> = Vec::new();
    for event in events {
        let label = match (event.starts_at >= starts, event.ends_at >= ends) {
            (false, false) => format!("until {}", clock_time(event.ends_at)),
            (false, true) => String::new(),
            _ if event.all_day => String::new(),
            _ => clock_time(event.starts_at),
        };
        lines.push((label, event.title));
    }
    for task in tasks {
        let label = task
            .start_minute
            .map(|start| format!("{:02}:{:02}", start / 60, start % 60))
            .unwrap_or_default();
        lines.push((label, task.title));
    }
    // Lines that do not start with a time come first: untimed, then "until ...".
    lines.sort_by_key(|(label, _)| (label.starts_with(|first: char| first.is_ascii_digit()), label.clone()));

    let day = day.format("%A %-d %B");
    if lines.is_empty() {
        return Ok(format!("Nothing is planned for {day}."));
    }

    let more = lines.len().saturating_sub(MAX_LINES);
    let mut message = format!("Your plan for {day}");
    for (label, title) in lines.iter().take(MAX_LINES) {
        let space = if label.is_empty() { "" } else { " " };
        message.push_str(&format!("\n- {label}{space}{}", escape(title)));
    }
    if more > 0 {
        message.push_str(&format!("\nand {more} more in Facedive"));
    }

    Ok(message)
}
