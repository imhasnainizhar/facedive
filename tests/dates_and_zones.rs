use app::models::User;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

#[laravel::test]
async fn a_new_time_zone_keeps_a_tasks_clock_time_and_moves_an_events(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    app.post("/tasks")
        .acting_as(&user)
        .json(json!({ "key": uuid7(), "title": "Stand-up", "dueOn": "2026-12-28", "startMinute": 540 }))
        .await
        .assert_created();
    // Sunday evening in UTC, already Monday morning in Tokyo.
    app.post("/events")
        .acting_as(&user)
        .json(json!({ "key": uuid7(), "title": "Call", "startsAt": "2026-12-27T22:00:00Z", "endsAt": "2026-12-27T23:00:00Z" }))
        .await
        .assert_created();

    let monday = async || {
        let user = User::find_or_fail(user.id).await?;
        let page = app
            .get("/calendar?week=2026-12-28")
            .acting_as(&user)
            .await
            .assert_inertia();

        Ok::<_, laravel::Error>(page)
    };
    let task = json!({ "dueOn": "2026-12-28", "startMinute": 540, "durationMinutes": 60 });

    monday().await?.has_count("events", 0).first("tasks", |shown| {
        shown
            .equals("dueOn", &task["dueOn"])
            .equals("startMinute", &task["startMinute"])
            .equals("durationMinutes", &task["durationMinutes"])
            .etc()
    });

    app.patch("/settings/account")
        .acting_as(&user)
        .json(json!({ "timezone": "Asia/Tokyo" }))
        .await
        .assert_ok();

    monday()
        .await?
        .equals("user.timezone", "Asia/Tokyo")
        .first("events", |shown| {
            shown
                .equals("startsAt", "2026-12-27T22:00:00Z")
                .equals("endsAt", "2026-12-27T23:00:00Z")
                .etc()
        })
        .first("tasks", |shown| {
            shown
                .equals("dueOn", &task["dueOn"])
                .equals("startMinute", &task["startMinute"])
                .equals("durationMinutes", &task["durationMinutes"])
                .etc()
        });

    Ok(())
}

#[laravel::test]
async fn a_week_outside_the_calendar_shows_this_week(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-12-26T12:00:00Z".parse::<Timestamp>()?);
    let user = User::factory().create().await?;

    for (asked, shown) in [
        ("9999-12-31", "2026-12-21"),
        ("0050-06-01", "2026-12-21"),
        ("1899-12-31", "2026-12-21"),
        ("2200-01-01", "2026-12-21"),
        ("1900-01-01", "1900-01-01"),
        ("2199-12-31", "2199-12-30"),
    ] {
        app.get(format!("/calendar?week={asked}"))
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("weekStart", shown);
    }

    Ok(())
}

#[laravel::test]
async fn dates_outside_the_calendar_are_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let add_task = async |due_on: &str| {
        app.post("/tasks")
            .acting_as(&user)
            .json(json!({ "key": uuid7(), "title": "Far away", "dueOn": due_on }))
            .await
    };
    let add_event = async |starts_at: &str, ends_at: &str| {
        app.post("/events")
            .acting_as(&user)
            .json(json!({ "key": uuid7(), "title": "Far away", "startsAt": starts_at, "endsAt": ends_at }))
            .await
    };

    add_task("1899-12-31")
        .await
        .assert_unprocessable()
        .assert_invalid(&["dueOn"]);
    add_task("2200-01-01")
        .await
        .assert_unprocessable()
        .assert_invalid(&["dueOn"]);
    let task = add_task("2199-12-31").await;
    task.assert_created();
    app.patch(format!("/tasks/{}", task.json()["task"]["id"].as_str().unwrap()))
        .acting_as(&user)
        .json(json!({ "dueOn": "9999-12-31" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["dueOn"]);

    add_event("0050-06-01T10:00:00Z", "2026-06-01T10:00:00Z")
        .await
        .assert_unprocessable()
        .assert_invalid(&["startsAt"]);
    let event = add_event("1900-01-01T00:00:00Z", "2199-12-31T23:59:00Z").await;
    event.assert_created();
    app.patch(format!("/events/{}", event.json()["event"]["id"].as_str().unwrap()))
        .acting_as(&user)
        .json(json!({ "endsAt": "2200-01-01T00:01:00Z" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["endsAt"]);

    Ok(())
}
