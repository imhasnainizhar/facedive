//! Habits, counted from the last 56 days of tasks, events and hours online when asked for and never stored (BR-MEM-03,
//! 08).

use laravel::db;
use laravel::prelude::*;
use laravel::time::civil::Date;

use crate::http::payloads::HabitPayload;
use crate::models::User;
use crate::planner;

const WINDOW_DAYS: i64 = 56;
const LEAST_DAYS_OF_USE: i64 = 14;
/// Fewer than this are not a habit yet.
const LEAST_TIMES: i64 = 5;

const WEEKDAYS: [&str; 7] = [
    "Mondays",
    "Tuesdays",
    "Wednesdays",
    "Thursdays",
    "Fridays",
    "Saturdays",
    "Sundays",
];

/// One count over what has a time: of everything, of one kind, or of one weekday.
#[derive(db::FromRow)]
struct Planned {
    /// A tag, `event`, or `untagged`.
    kind: Option<String>,
    /// 1 is Monday.
    weekday: Option<i32>,
    items: i64,
    usual_minutes: i32,
    work_items: i64,
    work_starts: Option<i32>,
    work_ends: Option<i32>,
}

/// The part of the day in which most tasks with a tag were finished.
#[derive(db::FromRow)]
struct Finished {
    tag: String,
    part: String,
    times: i64,
    total: i64,
}

/// The hours between which Facedive is usually in use.
#[derive(db::FromRow)]
struct Here {
    days: i64,
    first_day: Option<Date>,
    comes: Option<i32>,
    leaves: Option<i32>,
}

/// Nothing is said about tasks and events, or about the hours online, until there are two weeks of them.
pub async fn of(user: &User) -> laravel::Result<Vec<HabitPayload>> {
    let mut habits = Vec::new();
    habits.extend(usually_here(user).await?);
    if !used_long_enough(user).await? {
        return Ok(habits);
    }

    let planned = planned(user).await?;
    habits.extend(usual_hours(&planned));
    habits.extend(busiest_day(&planned));
    habits.extend(finished(user).await?.iter().map(|finished| {
        let Finished {
            tag,
            part,
            times,
            total,
        } = finished;

        HabitPayload {
            text: format!("Usually finishes {tag} tasks {part}"),
            basis: format!("{times} of {total} finished {tag} tasks"),
        }
    }));
    habits.extend(planned.iter().filter_map(usual_length));

    Ok(habits)
}

/// Only a hint, and worded as one: being here is not working (BR-MEM-03). Today is left out, because it is not over.
async fn usually_here(user: &User) -> laravel::Result<Option<HabitPayload>> {
    let today = planner::local_now(user).date();
    let (user_id, since) = (user.id, today.checked_sub(WINDOW_DAYS.days())?);

    let here = db::query!(
        "WITH here AS (
            SELECT day, min(hour) AS comes, max(hour) + 1 AS leaves
            FROM online_hours, generate_series(0, 23) AS hour
            WHERE user_id = {user_id} AND day >= {since} AND day < {today} AND hours & (1 << hour) <> 0
            GROUP BY day
        )
        SELECT count(*) AS days, min(day) AS first_day,
            percentile_disc(0.5) WITHIN GROUP (ORDER BY comes) AS comes,
            percentile_disc(0.5) WITHIN GROUP (ORDER BY leaves) AS leaves
        FROM here"
    )
    .select_one_as::<Here>()
    .await?;

    let two_weeks_ago = today.checked_sub(LEAST_DAYS_OF_USE.days())?;
    Ok(here.and_then(|here| {
        let (comes, leaves) = (here.comes?, here.leaves?);

        (here.days >= LEAST_TIMES && here.first_day? <= two_weeks_ago).then(|| HabitPayload {
            text: format!("Usually here from {} to {}", clock(comes * 60), clock(leaves * 60)),
            basis: format!("from {} days on which Facedive was open", here.days),
        })
    }))
}

async fn used_long_enough(user: &User) -> laravel::Result<bool> {
    let (user_id, since) = (user.id, laravel::now().minus(LEAST_DAYS_OF_USE.days()).timestamp());

    Ok(db::query!(
        "SELECT EXISTS (SELECT 1 FROM tasks WHERE user_id = {user_id} AND created_at <= {since})
             OR EXISTS (SELECT 1 FROM events WHERE user_id = {user_id} AND created_at <= {since})"
    )
    .scalar()
    .await?
    .unwrap_or(false))
}

/// A task has its day and minute on the person's clock already; an event is put on it here.
async fn planned(user: &User) -> laravel::Result<Vec<Planned>> {
    let (user_id, zone) = (user.id, &user.timezone);
    let now = planner::local_now(user);
    let today = now.date();
    let first = today.checked_sub((WINDOW_DAYS - 1).days())?;
    let (now, since) = (
        now.timestamp(),
        first.to_zoned_datetime(planner::zone(user))?.timestamp(),
    );

    db::query!(
        "WITH planned AS (
            SELECT coalesce(tag, 'untagged') AS kind,
                extract(isodow FROM due_on)::int AS weekday,
                start_minute::int AS starts,
                (start_minute + duration_minutes)::int AS ends
            FROM tasks
            WHERE user_id = {user_id} AND deleted_at IS NULL AND start_minute IS NOT NULL
                AND due_on BETWEEN {first} AND {today}
            UNION ALL
            SELECT 'event',
                extract(isodow FROM starts_on)::int,
                (extract(hour FROM starts_on) * 60 + extract(minute FROM starts_on))::int,
                (extract(hour FROM ends_on) * 60 + extract(minute FROM ends_on))::int
            FROM (
                SELECT starts_at AT TIME ZONE {zone} AS starts_on, ends_at AT TIME ZONE {zone} AS ends_on
                FROM events
                WHERE user_id = {user_id} AND deleted_at IS NULL AND starts_at BETWEEN {since} AND {now}
            ) AS local_events
            WHERE starts_on::date = ends_on::date
        )
        SELECT kind, weekday,
            count(*) AS items,
            percentile_disc(0.5) WITHIN GROUP (ORDER BY ends - starts) AS usual_minutes,
            count(*) FILTER (WHERE kind NOT IN ('personal', 'health')) AS work_items,
            percentile_disc(0.1) WITHIN GROUP (ORDER BY starts)
                FILTER (WHERE kind NOT IN ('personal', 'health')) AS work_starts,
            percentile_disc(0.9) WITHIN GROUP (ORDER BY ends)
                FILTER (WHERE kind NOT IN ('personal', 'health')) AS work_ends
        FROM planned
        GROUP BY GROUPING SETS ((), (kind), (weekday))
        HAVING count(*) > 0
        ORDER BY kind, weekday"
    )
    .select_as()
    .await
}

async fn finished(user: &User) -> laravel::Result<Vec<Finished>> {
    let (user_id, zone) = (user.id, &user.timezone);
    let since = laravel::now().minus(WINDOW_DAYS.days()).timestamp();

    db::query!(
        "WITH finished AS (
            SELECT tag, extract(hour FROM done_at AT TIME ZONE {zone})::int AS hour
            FROM tasks
            WHERE user_id = {user_id} AND deleted_at IS NULL AND tag IS NOT NULL AND done_at >= {since}
        ), parts AS (
            SELECT tag,
                CASE
                    WHEN hour BETWEEN 5 AND 11 THEN 'in the morning'
                    WHEN hour BETWEEN 12 AND 16 THEN 'in the afternoon'
                    WHEN hour BETWEEN 17 AND 21 THEN 'in the evening'
                    ELSE 'at night'
                END AS part
            FROM finished
        ), counted AS (
            SELECT tag, part, count(*) AS times, (sum(count(*)) OVER (PARTITION BY tag))::bigint AS total
            FROM parts
            GROUP BY tag, part
        )
        SELECT tag, part, times, total FROM counted
        WHERE total >= {LEAST_TIMES} AND times * 2 > total
        ORDER BY tag"
    )
    .select_as()
    .await
}

/// Without the first and last tenth, so one late evening does not make a habit.
fn usual_hours(planned: &[Planned]) -> Option<HabitPayload> {
    let all = everything(planned)?;
    let (starts, ends) = (all.work_starts?, all.work_ends?);

    (all.work_items >= LEAST_TIMES).then(|| HabitPayload {
        text: format!("Usually plans work between {} and {}", clock(starts), clock(ends)),
        basis: format!("from {} tasks and events", all.work_items),
    })
}

/// Only a day that stands out: more than every other, and at least a quarter of everything.
fn busiest_day(planned: &[Planned]) -> Option<HabitPayload> {
    let all = everything(planned)?.items;
    let mut days: Vec<(i64, i32)> = planned
        .iter()
        .filter_map(|count| Some((count.items, count.weekday?)))
        .collect();
    days.sort_unstable_by(|one, other| other.cmp(one));
    let (items, weekday) = *days.first()?;
    let next = days.get(1).map_or(0, |(items, _)| *items);
    let day = WEEKDAYS.get(usize::try_from(weekday - 1).ok()?)?;

    (all >= LEAST_TIMES && items > next && items * 4 >= all).then(|| HabitPayload {
        text: format!("{day} are usually the busiest"),
        basis: format!("{items} of {all} tasks and events"),
    })
}

fn usual_length(planned: &Planned) -> Option<HabitPayload> {
    let (what, basis) = match planned.kind.as_deref()? {
        "untagged" => return None,
        "event" => ("Events".to_owned(), "events".to_owned()),
        tag => (
            format!("{}{} tasks", tag[..1].to_uppercase(), &tag[1..]),
            format!("{tag} tasks"),
        ),
    };

    (planned.items >= LEAST_TIMES).then(|| HabitPayload {
        text: format!("{what} usually take {} minutes", planned.usual_minutes),
        basis: format!("from {} {basis}", planned.items),
    })
}

fn everything(planned: &[Planned]) -> Option<&Planned> {
    planned
        .iter()
        .find(|count| count.kind.is_none() && count.weekday.is_none())
}

fn clock(minute: i32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}
