use app::models::{Event, User};
use laravel::str::uuid7;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

async fn add_event(app: &Application, user: &User) -> String {
    let created = app
        .post("/events")
        .acting_as(user)
        .json(json!({ "key": uuid7(), "title": "Review", "startsAt": "2026-12-29T10:00:00Z", "endsAt": "2026-12-29T11:00:00Z" }))
        .await;

    format!("/events/{}", created.json()["event"]["id"].as_str().unwrap())
}

async fn restore(app: &Application, user: &User, path: &str) -> TestResponse {
    app.post(format!("{path}/restore")).acting_as(user).await
}

#[laravel::test]
async fn a_repeated_key_whose_task_was_deleted_answers_404(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let body = json!({ "key": uuid7(), "title": "Call Bob" });
    let add = async || app.post("/tasks").acting_as(&user).json(body.clone()).await;

    let created = add().await;
    created.assert_created();
    app.delete(format!("/tasks/{}", created.json()["task"]["id"].as_str().unwrap()))
        .acting_as(&user)
        .await
        .assert_no_content();

    add().await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_repeated_key_whose_event_was_deleted_answers_404(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let body = json!({ "key": uuid7(), "title": "Review", "startsAt": "2026-12-29T10:00:00Z", "endsAt": "2026-12-29T11:00:00Z" });
    let add = async || app.post("/events").acting_as(&user).json(body.clone()).await;

    let created = add().await;
    created.assert_created();
    app.delete(format!("/events/{}", created.json()["event"]["id"].as_str().unwrap()))
        .acting_as(&user)
        .await
        .assert_no_content();

    add().await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn an_event_can_be_restored_up_to_thirty_days_and_is_purged_after(app: Application) -> laravel::Result<()> {
    app.travel_to("2026-12-01T00:00:00Z".parse::<Timestamp>()?);
    let user = User::factory().create().await?;
    let (brought_back, left) = (add_event(&app, &user).await, add_event(&app, &user).await);
    let live = add_event(&app, &user).await;
    for path in [&brought_back, &left] {
        app.delete(path).acting_as(&user).await.assert_no_content();
    }

    // Exactly 30 days: the purge spares it and restore still works.
    app.travel_to("2026-12-31T00:00:00Z".parse::<Timestamp>()?);
    app::planner::purge_trash().await?;
    restore(&app, &user, &brought_back).await.assert_ok();

    app.travel_to("2026-12-31T00:00:01Z".parse::<Timestamp>()?);
    restore(&app, &user, &left).await.assert_not_found();
    app::planner::purge_trash().await?;

    let mut kept = Event::query()
        .filter(Event::user_id.eq(user.id))
        .get()
        .await?
        .iter()
        .map(|event| format!("/events/{}", event.id))
        .collect::<Vec<_>>();
    kept.sort();
    let mut expected = vec![brought_back, live];
    expected.sort();
    assert_eq!(kept, expected);

    Ok(())
}
