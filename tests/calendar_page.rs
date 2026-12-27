use app::models::{Event, EventSource, Task, TaskCreation, TaskStatus, User};
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

async fn person(timezone: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email: format!("{}@example.com", uuid7()),
        password: "a-long-password",
        timezone: timezone,
    })
    .await
}

fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a test moment")
}

async fn task(user: &User, title: &str, due_on: Option<Date>, done_at: Option<Timestamp>) -> laravel::Result<Task> {
    create!(Task {
        user: user,
        title: title,
        status: if done_at.is_some() {
            TaskStatus::Done
        } else {
            TaskStatus::Todo
        },
        done_at: done_at,
        due_on: due_on,
    })
    .await
}

async fn event(user: &User, title: &str, starts_at: &str, ends_at: &str) -> laravel::Result<Event> {
    create!(Event {
        user: user,
        idempotency_key: uuid7(),
        title: title,
        starts_at: at(starts_at),
        ends_at: at(ends_at),
        source: EventSource::Own,
    })
    .await
}

/// The props Inertia embeds in the page, as the browser reads them.
async fn page_props(app: &Application, user: &User, path: &str) -> serde_json::Value {
    let page = app.get(path).acting_as(user).await;
    page.assert_ok();

    let html = page.text();
    let start =
        html.find(r#"type="application/json">"#).expect("an Inertia page") + r#"type="application/json">"#.len();
    let end = html[start..].find("</script>").expect("a closed script") + start;
    let embedded: serde_json::Value = serde_json::from_str(&html[start..end]).expect("page JSON");

    assert_eq!(embedded["component"], "Calendar");

    embedded["props"].clone()
}

fn titles(items: &serde_json::Value) -> Vec<&str> {
    items
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["title"].as_str().unwrap())
        .collect()
}

#[laravel::test]
async fn the_week_is_the_persons_own_and_shows_exactly_what_the_contract_says(app: Application) -> laravel::Result<()> {
    // Sunday 27 December 01:00 in Tokyo, still Saturday 26 December in UTC.
    app.travel_to(at("2026-12-26T16:00:00Z"));
    let user = person("Asia/Tokyo").await?;
    let stranger = person("Asia/Tokyo").await?;

    task(&user, "Monday", Some(date(2026, 12, 21)), None).await?;
    task(
        &user,
        "Sunday, done",
        Some(date(2026, 12, 27)),
        Some(at("2026-12-26T15:00:00Z")),
    )
    .await?;
    task(&user, "Next week", Some(date(2026, 12, 28)), None).await?;
    task(&user, "No date", None, None).await?;
    task(&user, "Overdue", Some(date(2026, 12, 1)), None).await?;
    task(
        &user,
        "Done 3 days ago",
        Some(date(2026, 12, 15)),
        Some(at("2026-12-23T16:00:00Z")),
    )
    .await?;
    task(
        &user,
        "Done 8 days ago",
        Some(date(2026, 12, 10)),
        Some(at("2026-12-18T10:00:00Z")),
    )
    .await?;
    let mut deleted = task(&user, "Deleted", Some(date(2026, 12, 23)), None).await?;
    update!(deleted {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;
    task(&stranger, "Not yours", Some(date(2026, 12, 23)), None).await?;

    // Only overlaps the week: starts before it and ends after it.
    event(&user, "Holiday", "2026-12-18T00:00:00Z", "2027-01-03T00:00:00Z").await?;
    // Ends at the very moment the week begins in Tokyo, and starts at the moment the next one does.
    event(
        &user,
        "Ends as the week starts",
        "2026-12-20T14:00:00Z",
        "2026-12-20T15:00:00Z",
    )
    .await?;
    event(
        &user,
        "Starts as the next week starts",
        "2026-12-27T15:00:00Z",
        "2026-12-27T16:00:00Z",
    )
    .await?;
    event(
        &user,
        "Across the boundary",
        "2026-12-27T14:30:00Z",
        "2026-12-27T15:30:00Z",
    )
    .await?;
    event(&stranger, "Not yours", "2026-12-23T10:00:00Z", "2026-12-23T11:00:00Z").await?;

    let props = page_props(&app, &user, "/calendar").await;

    assert_eq!(props["weekStart"], "2026-12-21");
    assert_eq!(props["today"], "2026-12-27");
    assert_eq!(props["limit"], serde_json::Value::Null);
    assert_eq!(titles(&props["tasks"]), ["Monday", "Sunday, done"]);
    assert_eq!(titles(&props["events"]), ["Holiday", "Across the boundary"]);
    assert_eq!(
        titles(&props["listTasks"]),
        [
            "Overdue",
            "Done 8 days ago",
            "Done 3 days ago",
            "Monday",
            "Sunday, done",
            "Next week",
            "No date"
        ]
    );
    assert_eq!(
        props["tasks"][0],
        json!({ "id": props["tasks"][0]["id"], "title": "Monday", "status": "todo", "dueOn": "2026-12-21", "startMinute": null, "durationMinutes": null, "tag": null, "doneAt": null, "files": [] })
    );
    assert_eq!(
        props["events"][1],
        json!({ "id": props["events"][1]["id"], "title": "Across the boundary", "startsAt": "2026-12-27T14:30:00Z", "endsAt": "2026-12-27T15:30:00Z", "source": "own", "allDay": false, "editable": true, "readOnlyWhy": null, "link": null })
    );

    // Any day names its week; one that is not a date falls back to this week.
    let next = page_props(&app, &user, "/calendar?week=2026-12-30").await;
    assert_eq!(next["weekStart"], "2026-12-28");
    assert_eq!(titles(&next["tasks"]), ["Next week"]);
    assert_eq!(
        titles(&next["events"]),
        ["Holiday", "Across the boundary", "Starts as the next week starts"]
    );

    assert_eq!(
        page_props(&app, &user, "/calendar?week=banana").await["weekStart"],
        "2026-12-21"
    );

    Ok(())
}

#[laravel::test(app = platform)]
async fn the_limit_is_shown_only_when_limits_are_on(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    let month = laravel::now().format("%Y-%m");
    for _ in 0..3 {
        create!(TaskCreation {
            user_id: user.id,
            idempotency_key: uuid7(),
            task_id: uuid7(),
            created_on_local_month: &month
        })
        .await?;
    }

    assert_eq!(
        page_props(&app, &user, "/calendar").await["limit"],
        json!({ "used": 3, "max": 50 })
    );

    Ok(())
}
