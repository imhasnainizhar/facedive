//! Habits are counted when asked for and never stored (BR-MEM-03, 08).

use std::cmp::Reverse;

use laravel::db::{self, col};
use laravel::prelude::*;
use laravel::time::civil::Date;

use crate::http::payloads::HabitPayload;
use crate::models::User;
use crate::planner;

const WINDOW_DAYS: i64 = 56;
/// One busy day is no habit, however much was on it.
const LEAST_DAYS: i64 = 5;
const FIRST_DAYS_AGO: i64 = 14;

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
    days: i64,
    first_day: Date,
    /// One value for each day, so that a full day counts no more than another. None for a weekday.
    usual_minutes: Option<i32>,
    work_items: i64,
    work_days: i64,
    work_first_day: Option<Date>,
    work_starts: Option<i32>,
    work_ends: Option<i32>,
}

#[derive(db::FromRow)]
struct Finished {
    tag: String,
    part: String,
    /// On which most of that tag's tasks were finished in this part of the day.
    days: i64,
    first_day: Date,
    all_days: i64,
}

#[derive(db::FromRow)]
struct Here {
    days: i64,
    first_day: Option<Date>,
    comes: Option<i32>,
    leaves: Option<i32>,
}

/// Whether hours online are kept, also ones that make no habit yet: "Delete all" removes them.
pub async fn hours_kept(user: &User) -> laravel::Result<bool> {
    db::table("online_hours")
        .filter(col("user_id").eq(user.id))
        .exists()
        .await
}

/// None when they cannot be counted: the database may not know the person's time zone, and that must neither close
/// Settings nor stop a message. In a savepoint, because the error would end the transaction that stores the message.
pub async fn or_none(user: &User) -> Vec<HabitPayload> {
    db::transaction(async |_| of(user).await).await.unwrap_or_else(|error| {
        laravel::report(error);
        Vec::new()
    })
}

pub async fn of(user: &User) -> laravel::Result<Vec<HabitPayload>> {
    let latest = planner::local_now(user).date().checked_sub(FIRST_DAYS_AGO.days())?;
    let enough = |days: i64, first_day: Date| days >= LEAST_DAYS && first_day <= latest;

    let mut habits = Vec::new();
    habits.extend(
        here(user)
            .await?
            .filter(|here| here.first_day.is_some_and(|first| enough(here.days, first)))
            .and_then(|here| usually_here(&here)),
    );
    let planned = planned(user).await?;
    if let Some(all) = everything(&planned) {
        if all.work_first_day.is_some_and(|first| enough(all.work_days, first)) {
            habits.extend(usual_hours(all));
        }
        // Of that weekday itself: one full Friday does not make Fridays busy.
        let busiest = busiest_day(all, &planned).filter(|day| enough(day.days, day.first_day));
        habits.extend(busiest.and_then(|day| usually_busiest(all, day)));
    }
    let finished = finished(user).await?;
    let finished = finished
        .iter()
        .filter(|finished| enough(finished.days, finished.first_day));
    habits.extend(finished.map(|finished| {
        let Finished {
            tag,
            part,
            days,
            all_days,
            ..
        } = finished;

        HabitPayload {
            text: format!("Usually finishes {tag} tasks {part}"),
            basis: format!("on {days} of {all_days} days with finished {tag} tasks"),
        }
    }));
    habits.extend(
        planned
            .iter()
            .filter(|count| enough(count.days, count.first_day))
            .filter_map(usual_length),
    );

    Ok(habits)
}

/// Today is left out, because it is not over.
async fn here(user: &User) -> laravel::Result<Option<Here>> {
    let today = planner::local_now(user).date();
    let (user_id, since) = (user.id, today.checked_sub(WINDOW_DAYS.days())?);

    db::query!(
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
    .select_one_as()
    .await
}

/// Only a hint, and worded as one: being here is not working (BR-MEM-03).
fn usually_here(here: &Here) -> Option<HabitPayload> {
    Some(HabitPayload {
        text: format!(
            "Usually here from {} to {}",
            clock(here.comes? * 60),
            clock(here.leaves? * 60)
        ),
        basis: format!("from {} days on which Facedive was open", here.days),
    })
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
                due_on AS day,
                extract(isodow FROM due_on)::int AS weekday,
                start_minute::int AS starts,
                (start_minute + duration_minutes)::int AS ends
            FROM tasks
            WHERE user_id = {user_id} AND deleted_at IS NULL AND start_minute IS NOT NULL
                AND due_on BETWEEN {first} AND {today}
            UNION ALL
            SELECT 'event',
                starts_on::date,
                extract(isodow FROM starts_on)::int,
                (extract(hour FROM starts_on) * 60 + extract(minute FROM starts_on))::int,
                (extract(hour FROM ends_on) * 60 + extract(minute FROM ends_on))::int
            FROM (
                SELECT starts_at AT TIME ZONE {zone} AS starts_on, ends_at AT TIME ZONE {zone} AS ends_on
                FROM events
                WHERE user_id = {user_id} AND deleted_at IS NULL AND starts_at BETWEEN {since} AND {now}
            ) AS local_events
            WHERE starts_on::date = ends_on::date
        ), lengths AS (
            SELECT kind, percentile_disc(0.5) WITHIN GROUP (ORDER BY minutes) AS usual_minutes
            FROM (
                SELECT kind, percentile_disc(0.5) WITHIN GROUP (ORDER BY ends - starts) AS minutes
                FROM planned
                GROUP BY kind, day
            ) AS each_day
            GROUP BY kind
        ), working AS (
            SELECT min(starts) AS comes, max(ends) AS leaves
            FROM planned
            WHERE kind NOT IN ('personal', 'health')
            GROUP BY day
        )
        SELECT kind, weekday,
            count(*) AS items,
            count(DISTINCT day) AS days,
            min(day) AS first_day,
            (SELECT usual_minutes FROM lengths WHERE lengths.kind = planned.kind) AS usual_minutes,
            count(*) FILTER (WHERE kind NOT IN ('personal', 'health')) AS work_items,
            count(DISTINCT day) FILTER (WHERE kind NOT IN ('personal', 'health')) AS work_days,
            min(day) FILTER (WHERE kind NOT IN ('personal', 'health')) AS work_first_day,
            (SELECT percentile_disc(0.2) WITHIN GROUP (ORDER BY comes) FROM working) AS work_starts,
            (SELECT percentile_disc(0.8) WITHIN GROUP (ORDER BY leaves) FROM working) AS work_ends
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
            SELECT tag,
                (done_at AT TIME ZONE {zone})::date AS day,
                extract(hour FROM done_at AT TIME ZONE {zone})::int AS hour
            FROM tasks
            WHERE user_id = {user_id} AND deleted_at IS NULL AND tag IS NOT NULL AND done_at >= {since}
        ), each_day AS (
            SELECT tag, day,
                mode() WITHIN GROUP (ORDER BY CASE
                    WHEN hour BETWEEN 5 AND 11 THEN 'in the morning'
                    WHEN hour BETWEEN 12 AND 16 THEN 'in the afternoon'
                    WHEN hour BETWEEN 17 AND 21 THEN 'in the evening'
                    ELSE 'at night'
                END) AS part
            FROM finished
            GROUP BY tag, day
        ), counted AS (
            SELECT tag, part,
                count(*) AS days,
                min(day) AS first_day,
                (sum(count(*)) OVER (PARTITION BY tag))::bigint AS all_days
            FROM each_day
            GROUP BY tag, part
        )
        SELECT tag, part, days, first_day, all_days
        FROM counted
        WHERE days * 2 > all_days
        ORDER BY tag"
    )
    .select_as()
    .await
}

/// Over days, without the first and last fifth: with the fewest days that count, that is one at each end.
fn usual_hours(all: &Planned) -> Option<HabitPayload> {
    Some(HabitPayload {
        text: format!(
            "Usually plans work between {} and {}",
            clock(all.work_starts?),
            clock(all.work_ends?)
        ),
        basis: format!("from {} tasks and events", all.work_items),
    })
}

/// A day that does not stand out is no habit.
fn busiest_day<'a>(all: &Planned, planned: &'a [Planned]) -> Option<&'a Planned> {
    let mut days: Vec<&Planned> = planned.iter().filter(|count| count.weekday.is_some()).collect();
    days.sort_unstable_by_key(|day| Reverse(day.items));
    let busiest = *days.first()?;
    let next = days.get(1).map_or(0, |day| day.items);

    (busiest.items > next && busiest.items * 4 >= all.items).then_some(busiest)
}

fn usually_busiest(all: &Planned, day: &Planned) -> Option<HabitPayload> {
    let name = WEEKDAYS.get(usize::try_from(day.weekday? - 1).ok()?)?;

    Some(HabitPayload {
        text: format!("{name} are usually the busiest"),
        basis: format!("{} of {} tasks and events", day.items, all.items),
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

    Some(HabitPayload {
        text: format!("{what} usually take {} minutes", planned.usual_minutes?),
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
