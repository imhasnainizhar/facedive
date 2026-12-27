use app::models::{Event, EventSource, User};
use laravel::model::create;
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

async fn person() -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email: format!("{}@example.com", uuid7()),
        password: "a-long-password",
        timezone: "UTC",
    })
    .await
}

async fn schedule(app: &Application, user: &User, key: &str) -> TestResponse {
    app.post("/events")
        .acting_as(user)
        .json(json!({ "key": key, "title": "Review", "startsAt": "2026-12-29T10:00:00+01:00", "endsAt": "2026-12-29T10:30:00+01:00" }))
        .await
}

#[laravel::test]
async fn events_are_created_once_per_key_and_answered_in_utc(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let key = uuid7().to_string();

    let first = schedule(&app, &user, &key).await;
    first.assert_created().assert_json(json!({ "event": {
        "title": "Review", "startsAt": "2026-12-29T09:00:00Z", "endsAt": "2026-12-29T09:30:00Z", "source": "own",
    } }));

    let again = schedule(&app, &user, &key).await;
    again.assert_ok();
    assert_eq!(again.json(), first.json());
    assert_eq!(Event::query().filter(Event::user_id.eq(user.id)).count().await?, 1);

    app.post("/events")
        .acting_as(&user)
        .json(json!({ "key": uuid7(), "title": "Backwards", "startsAt": "2026-12-29T10:00:00Z", "endsAt": "2026-12-29T09:00:00Z" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["endsAt"]);

    Ok(())
}

#[laravel::test]
async fn patch_keeps_absent_fields_and_checks_the_merged_end(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let created = schedule(&app, &user, &uuid7().to_string()).await;
    let id = created.json()["event"]["id"].as_str().unwrap().to_owned();
    let path = format!("/events/{id}");

    app.patch(&path)
        .acting_as(&user)
        .json(json!({ "title": "Review, moved" }))
        .await
        .assert_ok()
        .assert_exact_json(json!({ "event": {
            "id": id, "title": "Review, moved", "startsAt": "2026-12-29T09:00:00Z", "endsAt": "2026-12-29T09:30:00Z", "source": "own", "allDay": false, "editable": true, "readOnlyWhy": null, "link": null,
        } }));

    // The start alone is fine; with the unchanged end it is not.
    app.patch(&path)
        .acting_as(&user)
        .json(json!({ "startsAt": "2026-12-29T12:00:00Z" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["endsAt"]);
    app.patch(&path)
        .acting_as(&user)
        .json(json!({ "endsAt": null }))
        .await
        .assert_unprocessable();

    let kept = Event::find_or_fail(id.parse::<Uuid>()?).await?;
    assert_eq!(kept.starts_at, "2026-12-29T09:00:00Z".parse::<Timestamp>()?);

    Ok(())
}

#[laravel::test]
async fn nobody_reads_edits_deletes_or_restores_another_persons_event(app: Application) -> laravel::Result<()> {
    let owner = person().await?;
    let stranger = person().await?;
    let created = schedule(&app, &owner, &uuid7().to_string()).await;
    let path = format!("/events/{}", created.json()["event"]["id"].as_str().unwrap());
    let json = ("accept", "application/json");

    let unknown = app
        .delete(format!("/events/{}", uuid7()))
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
        app.delete("/events/not-an-id")
            .acting_as(&stranger)
            .header(json.0, json.1)
            .await,
    ] {
        response.assert_not_found();
        assert_eq!(response.text(), unknown.text());
    }

    assert_eq!(
        Event::query()
            .filter(Event::user_id.eq(owner.id) & Event::deleted_at.is_null())
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn delete_and_restore_bring_an_event_back_unchanged_and_google_events_are_read_only(
    app: Application,
) -> laravel::Result<()> {
    let user = person().await?;
    let created = schedule(&app, &user, &uuid7().to_string()).await;
    let path = format!("/events/{}", created.json()["event"]["id"].as_str().unwrap());

    app.delete(&path).acting_as(&user).await.assert_no_content();
    app.post(format!("{path}/restore"))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_exact_json(created.json());

    let google = create!(Event {
        user: &user,
        idempotency_key: uuid7(),
        title: "Imported",
        starts_at: "2026-12-30T10:00:00Z".parse::<Timestamp>()?,
        ends_at: "2026-12-30T11:00:00Z".parse::<Timestamp>()?,
        source: EventSource::Google,
        editable: false,
    })
    .await?;
    let google_path = format!("/events/{}", google.id);

    app.patch(&google_path)
        .acting_as(&user)
        .json(json!({ "title": "Mine" }))
        .await
        .assert_forbidden();
    app.delete(&google_path).acting_as(&user).await.assert_forbidden();
    app.post(format!("{google_path}/restore"))
        .acting_as(&user)
        .await
        .assert_forbidden();

    Ok(())
}
