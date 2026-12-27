use app::models::{Tag, Task, TaskCreation, TaskStatus, User};
use laravel::Application;
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, DatabaseManager};
use laravel::model::{create, update};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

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

/// Uses `count` places of the month without leaving tasks behind, as deleted tasks do.
async fn use_places(user: &User, month: &str, count: u32) -> laravel::Result<()> {
    for _ in 0..count {
        create!(TaskCreation {
            user_id: user.id,
            idempotency_key: uuid7(),
            task_id: uuid7(),
            created_on_local_month: month,
        })
        .await?;
    }

    Ok(())
}

async fn places_used(user: &User) -> laravel::Result<u64> {
    TaskCreation::query()
        .filter(TaskCreation::user_id.eq(user.id))
        .count()
        .await
}

fn new_task(title: &str) -> serde_json::Value {
    json!({ "key": uuid7(), "title": title })
}

async fn add(app: &Application, user: &User, body: serde_json::Value) -> TestResponse {
    app.post("/tasks").acting_as(user).json(body).await
}

fn this_month() -> String {
    laravel::now().format("%Y-%m")
}

#[laravel::test(app = platform)]
async fn the_51st_task_is_refused_and_the_50th_is_not(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    use_places(&user, &this_month(), 49).await?;

    add(&app, &user, new_task("The 50th"))
        .await
        .assert_created()
        .assert_json(json!({ "limit": { "used": 50, "max": 50 } }));

    add(&app, &user, new_task("The 51st"))
        .await
        .assert_status(409)
        .assert_exact_json(
            json!({ "code": "task_limit", "message": "You have used your 50 new tasks for this month" }),
        );

    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 1);

    Ok(())
}

#[laravel::test(app = platform)]
async fn deleting_a_task_does_not_give_its_place_back(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    use_places(&user, &this_month(), 49).await?;

    let response = add(&app, &user, new_task("The 50th")).await;
    let id = response.json()["task"]["id"].as_str().unwrap().to_owned();

    app.delete(format!("/tasks/{id}"))
        .acting_as(&user)
        .await
        .assert_no_content();

    add(&app, &user, new_task("The 51st")).await.assert_status(409);

    Ok(())
}

#[laravel::test(app = platform)]
async fn restoring_a_task_uses_no_place_and_works_at_the_limit(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    use_places(&user, &this_month(), 49).await?;

    let response = add(&app, &user, new_task("The 50th")).await;
    let task = response.json()["task"].clone();
    let path = format!("/tasks/{}", task["id"].as_str().unwrap());

    app.delete(&path).acting_as(&user).await.assert_no_content();
    app.post(format!("{path}/restore"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_exact_json(json!({ "task": task }));

    assert_eq!(places_used(&user).await?, 50);

    Ok(())
}

#[laravel::test(app = platform)]
async fn the_month_is_the_persons_own_not_utc(app: Application) -> laravel::Result<()> {
    // 2026-12-31 20:00 UTC is already January in Auckland, and still December in Los Angeles.
    app.travel_to("2026-12-31T20:00:00Z".parse::<Timestamp>()?);

    let auckland = person("Pacific/Auckland").await?;
    use_places(&auckland, "2026-12", 50).await?;
    add(&app, &auckland, new_task("A new month")).await.assert_created();
    assert!(
        TaskCreation::query()
            .filter(TaskCreation::user_id.eq(auckland.id) & TaskCreation::created_on_local_month.eq("2027-01"))
            .exists()
            .await?
    );

    let los_angeles = person("America/Los_Angeles").await?;
    use_places(&los_angeles, "2026-12", 50).await?;
    add(&app, &los_angeles, new_task("Still December"))
        .await
        .assert_status(409);

    Ok(())
}

#[laravel::test]
async fn self_host_has_no_limit(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    use_places(&user, &this_month(), 50).await?;

    add(&app, &user, new_task("The 51st"))
        .await
        .assert_created()
        .assert_json(json!({ "limit": null }));

    Ok(())
}

#[laravel::test(app = platform)]
async fn the_same_key_twice_makes_one_task_and_uses_one_place(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    use_places(&user, &this_month(), 48).await?;
    let body = new_task("Double click");

    let first = add(&app, &user, body.clone()).await;
    first.assert_created();
    // The second place is used up, so a new key would be refused: the repeat must not be.
    use_places(&user, &this_month(), 1).await?;
    add(&app, &user, new_task("A different task")).await.assert_status(409);

    let second = add(&app, &user, body.clone()).await;
    second.assert_ok();

    assert_eq!(second.json()["task"], first.json()["task"]);
    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 1);
    assert_eq!(places_used(&user).await?, 50);

    Ok(())
}

#[laravel::test]
async fn nobody_reads_edits_deletes_or_restores_another_persons_task(app: Application) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let stranger = person("UTC").await?;
    let task = create!(Task {
        user: &owner,
        title: "Private",
        status: TaskStatus::Todo
    })
    .await?;
    let path = format!("/tasks/{}", task.id);

    let json = ("accept", "application/json");
    let unknown = app
        .delete(format!("/tasks/{}", uuid7()))
        .acting_as(&stranger)
        .header(json.0, json.1)
        .await;
    unknown.assert_not_found();

    for response in [
        app.patch(&path)
            .acting_as(&stranger)
            .json(json!({ "title": "Mine now" }))
            .await,
        app.delete(&path).acting_as(&stranger).header(json.0, json.1).await,
        app.post(format!("{path}/restore"))
            .acting_as(&stranger)
            .header(json.0, json.1)
            .await,
        app.delete("/tasks/not-an-id")
            .acting_as(&stranger)
            .header(json.0, json.1)
            .await,
    ] {
        response.assert_not_found();
        assert_eq!(response.text(), unknown.text());
    }

    let kept = Task::find_or_fail(task.id).await?;
    assert_eq!((kept.title.as_str(), kept.deleted_at), ("Private", None));

    Ok(())
}

#[laravel::test]
async fn patch_tells_an_absent_field_from_a_null(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    let response = add(
        &app,
        &user,
        json!({ "key": uuid7(), "title": "Report", "dueOn": "2026-12-29", "startMinute": 540, "durationMinutes": 30, "tag": "work" }),
    )
    .await;
    response.assert_created();
    let path = format!("/tasks/{}", response.json()["task"]["id"].as_str().unwrap());
    let patch = async |body: serde_json::Value| app.patch(&path).acting_as(&user).json(body).await;

    patch(json!({ "title": "  Final report  " }))
        .await
        .assert_ok()
        .assert_exact_json(json!({ "task": {
            "id": response.json()["task"]["id"], "title": "Final report", "status": "todo",
            "dueOn": "2026-12-29", "startMinute": 540, "durationMinutes": 30, "tag": "work", "doneAt": null, "files": [],
        } }));

    patch(json!({ "tag": null }))
        .await
        .assert_json(json!({ "task": { "title": "Final report", "tag": null, "startMinute": 540 } }));

    patch(json!({ "startMinute": null }))
        .await
        .assert_json(json!({ "task": { "dueOn": "2026-12-29", "startMinute": null, "durationMinutes": null } }));

    patch(json!({ "startMinute": 600 }))
        .await
        .assert_json(json!({ "task": { "startMinute": 600, "durationMinutes": 60 } }));

    patch(json!({ "dueOn": null })).await.assert_json(
        json!({ "task": { "dueOn": null, "startMinute": null, "durationMinutes": null, "title": "Final report" } }),
    );

    patch(json!({ "status": "done" }))
        .await
        .assert_json(json!({ "task": { "status": "done" } }));
    patch(json!({ "title": null }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["title"]);

    Ok(())
}

#[laravel::test]
async fn a_task_cannot_run_past_midnight_however_it_got_there(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;

    add(
        &app,
        &user,
        json!({ "key": uuid7(), "title": "Late", "dueOn": "2026-12-29", "startMinute": 1400, "durationMinutes": 60 }),
    )
    .await
    .assert_unprocessable()
    .assert_invalid(&["durationMinutes"]);
    add(
        &app,
        &user,
        json!({ "key": uuid7(), "title": "Late", "dueOn": "2026-12-29", "startMinute": 1400 }),
    )
    .await
    .assert_unprocessable();
    add(
        &app,
        &user,
        json!({ "key": uuid7(), "title": "Late", "dueOn": "2026-12-29", "startMinute": 1380, "durationMinutes": 60 }),
    )
    .await
    .assert_created();

    let ends_at_midnight = add(
        &app,
        &user,
        json!({ "key": uuid7(), "title": "Edge", "dueOn": "2026-12-29", "startMinute": 1380 }),
    )
    .await;
    let path = format!("/tasks/{}", ends_at_midnight.json()["task"]["id"].as_str().unwrap());

    // Each sent field is fine alone; only the merged result runs past midnight.
    app.patch(&path)
        .acting_as(&user)
        .json(json!({ "durationMinutes": 120 }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["durationMinutes"]);
    app.patch(&path)
        .acting_as(&user)
        .json(json!({ "startMinute": 1400 }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["durationMinutes"]);
    app.patch(&path)
        .acting_as(&user)
        .json(json!({ "tag": "admin", "durationMinutes": 4 }))
        .await
        .assert_unprocessable();

    let kept = Task::find_or_fail(
        ends_at_midnight.json()["task"]["id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()?,
    )
    .await?;
    assert_eq!(
        (kept.start_minute, kept.duration_minutes, kept.tag),
        (Some(1380), Some(60), None::<Tag>)
    );

    Ok(())
}

#[laravel::test]
async fn trash_is_purged_after_thirty_days_and_restore_stops_working(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    let mut old = create!(Task {
        user: &user,
        title: "Old",
        status: TaskStatus::Todo
    })
    .await?;
    let mut recent = create!(Task {
        user: &user,
        title: "Recent",
        status: TaskStatus::Todo
    })
    .await?;
    update!(old {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;
    update!(recent {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;

    app.travel(29.days());
    app.post(format!("/tasks/{}/restore", recent.id))
        .acting_as(&user)
        .await
        .assert_ok();

    app.travel(2.days());
    app.post(format!("/tasks/{}/restore", old.id))
        .acting_as(&user)
        .await
        .assert_not_found();

    app::planner::purge_trash().await?;
    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 1);

    Ok(())
}

/// The shared test database wraps each test in one transaction on one connection, which would run concurrent requests
/// one after the other and hide a race. This test gets a database of its own with real connections.
fn race_database() -> String {
    format!("facedive_race_{}", std::process::id())
}

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!(
        "{}/{database}",
        base.rsplit_once('/').map_or(base.as_str(), |(server, _)| server)
    )
}

fn racing() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("INERTIA_SSR", "false"),
            ("FACEDIVE_MODE", "platform"),
        ])
        .with_env("DATABASE_URL", database_url(&race_database()))
        .create()
}

#[laravel::test(app = racing)]
async fn requests_at_the_same_moment_cannot_beat_the_limit_or_the_key(app: Application) -> laravel::Result<()> {
    let admin = app
        .resolve::<DatabaseManager>()
        .await
        .connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", race_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        let user = person("UTC").await?;
        use_places(&user, &this_month(), 49).await?;
        let (a, b, c, d) = laravel::task::join!(
            add(&app, &user, new_task("A")),
            add(&app, &user, new_task("B")),
            add(&app, &user, new_task("C")),
            add(&app, &user, new_task("D"))
        );
        let created = [a, b, c, d]
            .iter()
            .filter(|response| response.status().as_u16() == 201)
            .count();

        let other = person("UTC").await?;
        let body = new_task("Double click");
        let (a, b, c, d) = laravel::task::join!(
            add(&app, &other, body.clone()),
            add(&app, &other, body.clone()),
            add(&app, &other, body.clone()),
            add(&app, &other, body.clone())
        );
        let first_time = [a, b, c, d]
            .iter()
            .filter(|response| response.status().as_u16() == 201)
            .count();

        Ok::<_, laravel::Error>((
            created,
            places_used(&user).await?,
            first_time,
            Task::query().filter(Task::user_id.eq(other.id)).count().await?,
        ))
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", race_database())))
        .statement()
        .await?;

    assert_eq!(outcome?, (1, 50, 1, 1));

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_key_whose_task_was_purged_answers_404_not_500(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    let body = new_task("Pay rent");

    add(&app, &user, body.clone()).await.assert_created();
    Task::query().filter(Task::user_id.eq(user.id)).delete().await?;

    add(&app, &user, body).await.assert_not_found();
    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 0);
    assert_eq!(places_used(&user).await?, 1);

    Ok(())
}
