//! Habits are counted on the person's clock, and only once there is enough to count (BR-MEM-08).

mod common;

use app::memory::habits;
use app::models::{Event, EventSource, Tag, Task, TaskStatus, User};
use common::person;
use laravel::db;
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};

/// New York, because 20:00 there is already the next day in UTC and its clocks change within the window.
fn new_york(day: Date, hour: i64, minutes: i64) -> laravel::Result<Timestamp> {
    let midnight = day.to_zoned_datetime(laravel::time::tz::TimeZone::get("America/New_York")?)?;

    Ok(midnight.timestamp() + hour.hours() + minutes.minutes())
}

async fn told(user: &User) -> laravel::Result<Vec<(String, String)>> {
    let habits = habits::of(user).await?;

    Ok(habits.into_iter().map(|habit| (habit.text, habit.basis)).collect())
}

#[laravel::test]
async fn habits_are_counted_on_the_persons_clock_after_two_weeks(app: Application) -> laravel::Result<()> {
    // The clocks change on 14 March.
    app.travel_to(new_york(date(2027, 2, 24), 12, 0)?);
    let mut ada = person("ada@example.com").await?;
    update!(ada {
        timezone: "America/New_York"
    })
    .await?;
    let eve = person("eve@example.com").await?;

    // Six Tuesdays with an evening call from 20:00 to 21:00, which is Wednesday in UTC.
    let tuesdays = [
        date(2027, 2, 16),
        date(2027, 2, 23),
        date(2027, 3, 2),
        date(2027, 3, 9),
        date(2027, 3, 16),
        date(2027, 3, 23),
    ];
    for owner in [&ada, &eve] {
        for day in tuesdays {
            create!(Event {
                user: owner,
                idempotency_key: uuid7(),
                title: "Call",
                starts_at: new_york(day, 20, 0)?,
                ends_at: new_york(day, 21, 0)?,
                source: EventSource::Own,
            })
            .await?;
        }
    }
    // Five Thursdays of admin at 9:00 for 45 minutes, done at 13:30, which is the evening in UTC.
    for week in 0..5 {
        let day = date(2027, 2, 18).checked_add((7 * week).days())?;
        create!(Task {
            user: &ada,
            title: "Invoices",
            status: TaskStatus::Done,
            done_at: Some(new_york(day, 13, 30)?),
            due_on: Some(day),
            start_minute: Some(540),
            duration_minutes: Some(45),
            tag: Some(Tag::Admin),
        })
        .await?;
    }

    app.travel_to(new_york(date(2027, 3, 1), 12, 0)?);
    assert_eq!(told(&ada).await?, [], "four days are too few");

    app.travel_to(new_york(date(2027, 3, 24), 12, 0)?);
    let expected = [
        ("Usually plans work between 09:00 and 21:00", "from 11 tasks and events"),
        ("Tuesdays are usually the busiest", "6 of 11 tasks and events"),
        (
            "Usually finishes admin tasks in the afternoon",
            "on 5 of 5 days with finished admin tasks",
        ),
        ("Admin tasks usually take 45 minutes", "from 5 admin tasks"),
        ("Events usually take 60 minutes", "from 6 events"),
    ];
    assert_eq!(
        told(&ada).await?,
        expected.map(|(text, basis)| (text.to_owned(), basis.to_owned()))
    );

    Ok(())
}

#[laravel::test]
async fn hours_online_are_told_as_being_here_after_two_weeks(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-03-01T12:00:00Z".parse::<Timestamp>()?);
    let (ada, eve) = (person("ada@example.com").await?, person("eve@example.com").await?);
    let here = async |user: &User, day: Date, hours: &[i32]| {
        let (user_id, hours) = (user.id, hours.iter().map(|hour| 1 << hour).sum::<i32>());
        db::query!("INSERT INTO online_hours (user_id, day, hours) VALUES ({user_id}, {day}, {hours})")
            .insert()
            .await
    };
    // From 8 to 18 with a break, one of the days until midnight.
    for day in [1, 3, 5, 8] {
        here(&ada, date(2027, 3, day), &[8, 9, 17]).await?;
    }
    here(&ada, date(2027, 3, 10), &[8, 23]).await?;
    here(&eve, date(2027, 3, 10), &[2]).await?;

    app.travel_to("2027-03-14T12:00:00Z".parse::<Timestamp>()?);
    assert_eq!(told(&ada).await?, [], "thirteen days are too few");

    app.travel_to("2027-03-15T12:00:00Z".parse::<Timestamp>()?);
    // Today is not over, so its hours do not count yet.
    here(&ada, date(2027, 3, 15), &[11]).await?;
    assert_eq!(
        told(&ada).await?,
        [(
            "Usually here from 08:00 to 18:00".to_owned(),
            "from 5 days on which Facedive was open".to_owned()
        )]
    );
    assert_eq!(told(&eve).await?, []);

    Ok(())
}

#[laravel::test]
async fn one_busy_day_is_not_a_habit(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-03-01T12:00:00Z".parse::<Timestamp>()?);
    let ada = person("ada@example.com").await?;
    let task = async |day: Date, start: i16| {
        create!(Task {
            user: &ada,
            title: "Invoices",
            status: TaskStatus::Done,
            done_at: Some(day.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)?.timestamp() + 13.hours()),
            due_on: Some(day),
            start_minute: Some(start),
            duration_minutes: Some(45),
            tag: Some(Tag::Admin),
        })
        .await
    };
    task(date(2027, 3, 1), 540).await?;

    // Three weeks later, five things on one Friday.
    app.travel_to("2027-03-26T20:00:00Z".parse::<Timestamp>()?);
    for start in [540, 600, 660, 720, 780] {
        task(date(2027, 3, 26), start).await?;
    }

    assert_eq!(told(&ada).await?, []);

    // Enough days to say something of the whole, but still one Friday.
    for day in [2, 3, 8, 9] {
        task(date(2027, 3, day), 540).await?;
    }
    let told: Vec<String> = told(&ada).await?.into_iter().map(|(text, _)| text).collect();
    assert_eq!(
        told,
        [
            "Usually plans work between 09:00 and 09:45",
            "Usually finishes admin tasks in the afternoon",
            "Admin tasks usually take 45 minutes"
        ]
    );

    Ok(())
}

#[laravel::test]
async fn one_busy_day_decides_neither_when_nor_how_long(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-03-26T20:00:00Z".parse::<Timestamp>()?);
    let ada = person("ada@example.com").await?;
    let finished = async |day: Date, hour: i64, minutes: i16| {
        create!(Task {
            user: &ada,
            title: "Invoices",
            status: TaskStatus::Done,
            done_at: Some(day.to_zoned_datetime(laravel::time::tz::TimeZone::UTC)?.timestamp() + hour.hours()),
            due_on: Some(day),
            start_minute: Some(540),
            duration_minutes: Some(minutes),
            tag: Some(Tag::Admin),
        })
        .await
    };
    let of_admin = async || -> laravel::Result<Vec<(String, String)>> {
        let told = told(&ada).await?;
        Ok(told
            .into_iter()
            .filter(|(text, _)| text.to_lowercase().contains("admin"))
            .collect())
    };
    let told_as = |text: &str, basis: &str| (text.to_owned(), basis.to_owned());

    // Six short ones on one morning, and a long one on each of four afternoons.
    for _ in 0..6 {
        finished(date(2027, 3, 1), 9, 15).await?;
    }
    for day in [2, 3, 4, 5] {
        finished(date(2027, 3, day), 14, 60).await?;
    }
    let length = told_as("Admin tasks usually take 60 minutes", "from 10 admin tasks");
    assert_eq!(of_admin().await?, [length]);

    finished(date(2027, 3, 8), 14, 60).await?;
    assert_eq!(
        of_admin().await?,
        [
            told_as(
                "Usually finishes admin tasks in the afternoon",
                "on 5 of 6 days with finished admin tasks"
            ),
            told_as("Admin tasks usually take 60 minutes", "from 11 admin tasks"),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn one_full_evening_does_not_set_the_working_hours(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-03-26T20:00:00Z".parse::<Timestamp>()?);
    let ada = person("ada@example.com").await?;
    let planned = async |day: Date, start: i16| {
        create!(Task {
            user: &ada,
            title: "Invoices",
            status: TaskStatus::Todo,
            due_on: Some(day),
            start_minute: Some(start),
            duration_minutes: Some(60),
        })
        .await
    };
    for day in 1..=5 {
        planned(date(2027, 3, day), 540).await?;
    }
    for _ in 0..12 {
        planned(date(2027, 3, 8), 1200).await?;
    }

    let told = told(&ada).await?;
    let hours = told.iter().find(|(text, _)| text.starts_with("Usually plans work"));

    assert_eq!(
        hours.map(|(text, _)| text.as_str()),
        Some("Usually plans work between 09:00 and 10:00")
    );

    Ok(())
}
