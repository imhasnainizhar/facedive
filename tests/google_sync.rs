mod common;
#[path = "common/stand_in_google.rs"]
mod stand_in_google;

use std::future::poll_fn;
use std::pin::pin;
use std::task::Poll;

use app::agent::changes;
use app::agent::tools::{self, ItemRef};
use app::google::sync::{lease_next, step};
use app::models::{ConnectionTrouble, Event, EventSource, GoogleAccount, ItemKind, Task, User};
use app::planner::purge_trash;
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, AssertSqlSafe, DatabaseManager};
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::Value;
use stand_in_google::{EVENTS, Fate, Google};

const NOW: &str = "2027-03-10T15:00:00Z";

fn with_google(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_envs([("GOOGLE_CLIENT_ID", "client-1"), ("GOOGLE_CLIENT_SECRET", "secret-1")])
}

fn google_app() -> Application {
    with_google(app::testing::configure()).create()
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a moment")
}

async fn connect(user: &User) -> laravel::Result<GoogleAccount> {
    create!(GoogleAccount {
        user_id: user.id,
        google_sub: "google-ada",
        email: "ada@example.com",
        access_token: "access-0",
        refresh_token: "refresh-1",
        expires_at: laravel::now().timestamp() + 24.hours(),
        next_sync_at: laravel::now().timestamp(),
    })
    .await
}

/// A person connected at `NOW`, not yet synced.
async fn connected(app: &Application) -> laravel::Result<(User, Google)> {
    app.travel_to(at(NOW));
    let user = User::factory().create().await?;
    connect(&user).await?;

    Ok((user, Google::new()))
}

/// The next sync, a minute after whatever happened last.
async fn sync(app: &Application) -> laravel::Result<()> {
    app.travel(1.minutes());
    update!(GoogleAccount::query() { next_sync_at: laravel::now().timestamp() }).await?;
    if let Some(account) = lease_next().await? {
        step(account).await?;
    }

    Ok(())
}

async fn schedule(app: &Application, user: &User, title: &str, starts_at: &str, ends_at: &str) -> String {
    let made = app
        .post("/events")
        .acting_as(user)
        .json(json!({ "key": uuid7(), "title": title, "startsAt": starts_at, "endsAt": ends_at }))
        .await;

    made.assert_created().json()["event"]["id"]
        .as_str()
        .expect("an id")
        .to_owned()
}

async fn review(app: &Application, user: &User) -> String {
    schedule(app, user, "Review", "2027-03-11T10:00:00Z", "2027-03-11T11:00:00Z").await
}

async fn edit(app: &Application, user: &User, id: &str, fields: Value) -> TestResponse {
    app.patch(format!("/events/{id}")).acting_as(user).json(fields).await
}

async fn told(app: &Application, user: &User) -> usize {
    let answer = app.post("/google/sync").acting_as(user).await;

    answer.assert_status(202).json()["told"]
        .as_array()
        .expect("sentences")
        .len()
}

async fn live() -> laravel::Result<Vec<Event>> {
    Event::query()
        .filter(Event::deleted_at.is_null())
        .order_by(Event::title)
        .get()
        .await
}

async fn titles() -> laravel::Result<Vec<String>> {
    Ok(live().await?.into_iter().map(|event| event.title).collect())
}

fn timed(title: &str, starts_at: &str, ends_at: &str) -> Value {
    json!({ "summary": title, "start": { "dateTime": starts_at }, "end": { "dateTime": ends_at } })
}

fn google_id(id: &str) -> String {
    id.replace('-', "")
}

#[laravel::test(app = google_app)]
async fn our_own_push_does_not_come_back_as_a_change_and_changes_go_both_ways(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();

    let id = review(&app, &user).await;
    sync(&app).await?;
    assert_eq!(google.titles(), ["Review"]);
    let pushed = live().await?.remove(0);
    let writes = google.now().writes;
    sync(&app).await?;
    let after = live().await?.remove(0);
    assert_eq!((after.updated_at, google.now().writes), (pushed.updated_at, writes));

    edit(&app, &user, &id, json!({ "startsAt": "2027-03-11T10:30:00Z" }))
        .await
        .assert_ok();
    sync(&app).await?;
    assert_eq!(google.live()[0]["start"]["dateTime"], "2027-03-11T10:30:00Z");

    // From there to here: a change and a new event.
    google.put(&google_id(&id), json!({ "summary": "Review, renamed" }));
    google.put(
        "dentist",
        timed("Dentist", "2027-03-12T08:00:00+01:00", "2027-03-12T09:00:00+01:00"),
    );
    sync(&app).await?;
    let events = live().await?;
    assert_eq!(titles().await?, ["Dentist", "Review, renamed"]);
    assert_eq!(
        (events[0].source, events[0].starts_at),
        (EventSource::Google, at("2027-03-12T07:00:00Z"))
    );

    // An event of Google's that is the person's own is changed and deleted from here.
    let dentist = events[0].id.to_string();
    edit(&app, &user, &dentist, json!({ "title": "Dentist, moved" }))
        .await
        .assert_ok();
    google.cancel(&google_id(&id));
    sync(&app).await?;
    assert_eq!(google.titles(), ["Dentist, moved"]);
    assert_eq!(titles().await?, ["Dentist, moved"]);
    app.delete(format!("/events/{dentist}"))
        .acting_as(&user)
        .await
        .assert_no_content();
    sync(&app).await?;
    assert!(google.live().is_empty());

    app.post(format!("/events/{dentist}/restore"))
        .acting_as(&user)
        .await
        .assert_ok();
    sync(&app).await?;
    sync(&app).await?;
    assert_eq!(
        (google.titles(), titles().await?),
        (vec!["Dentist, moved".to_owned()], vec!["Dentist, moved".to_owned()])
    );
    assert_eq!(told(&app, &user).await, 0, "nothing was changed on both sides");

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_write_whose_answer_was_lost_is_done_once(app: Application) -> laravel::Result<()> {
    for fate in [Fate::AnswerLost, Fate::LostOnTheWay] {
        let (user, google) = connected(&app).await?;
        let _http = google.answer();
        let lose = || google.now().fates.push_back(fate);

        lose();
        let id = review(&app, &user).await;
        sync(&app).await?;
        // The person goes on before Google answers again.
        edit(&app, &user, &id, json!({ "title": "Review, moved" }))
            .await
            .assert_ok();
        sync(&app).await?;
        assert_eq!(
            (google.titles(), titles().await?),
            (vec!["Review, moved".to_owned()], vec!["Review, moved".to_owned()])
        );

        lose();
        edit(&app, &user, &id, json!({ "title": "Second" })).await.assert_ok();
        sync(&app).await?;
        edit(&app, &user, &id, json!({ "title": "Third" })).await.assert_ok();
        sync(&app).await?;
        assert_eq!(
            (google.titles(), titles().await?),
            (vec!["Third".to_owned()], vec!["Third".to_owned()])
        );

        lose();
        app.delete(format!("/events/{id}"))
            .acting_as(&user)
            .await
            .assert_no_content();
        sync(&app).await?;
        app.travel(1.minutes());
        sync(&app).await?;
        assert!(google.live().is_empty() && live().await?.is_empty());
        assert_eq!(told(&app, &user).await, 0);

        user.delete().await?;
    }

    Ok(())
}

#[laravel::test(app = google_app)]
async fn googles_version_stays_when_both_sides_changed_and_the_person_is_told_once(
    app: Application,
) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    let id = review(&app, &user).await;
    let gone = schedule(&app, &user, "Lunch", "2027-03-11T12:00:00Z", "2027-03-11T13:00:00Z").await;
    let kept = schedule(&app, &user, "Walk", "2027-03-11T17:00:00Z", "2027-03-11T18:00:00Z").await;
    sync(&app).await?;

    edit(&app, &user, &id, json!({ "title": "Mine" })).await.assert_ok();
    google.put(&google_id(&id), json!({ "summary": "Theirs" }));
    edit(&app, &user, &gone, json!({ "title": "Late lunch" }))
        .await
        .assert_ok();
    google.cancel(&google_id(&gone));
    app.delete(format!("/events/{kept}"))
        .acting_as(&user)
        .await
        .assert_no_content();
    google.put(&google_id(&kept), json!({ "summary": "Long walk" }));
    sync(&app).await?;

    assert_eq!(google.titles(), ["Long walk", "Theirs"]);
    assert_eq!(titles().await?, ["Long walk", "Theirs"]);
    assert_eq!(told(&app, &user).await, 3);
    assert_eq!(told(&app, &user).await, 0);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_forgotten_sync_token_reads_everything_again_and_loses_nothing(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    google.put("stays", timed("Stays", "2027-03-12T08:00:00Z", "2027-03-12T09:00:00Z"));
    google.put("goes", timed("Goes", "2027-03-12T10:00:00Z", "2027-03-12T11:00:00Z"));
    review(&app, &user).await;
    let deleted = schedule(
        &app,
        &user,
        "Deleted there",
        "2027-03-12T12:00:00Z",
        "2027-03-12T13:00:00Z",
    )
    .await;
    sync(&app).await?;
    let before = live().await?;

    google.cancel("goes");
    google.cancel(&google_id(&deleted));
    google.now().forgotten = u64::MAX;
    sync(&app).await?;

    assert_eq!(google.now().full_reads, 2);
    assert_eq!(titles().await?, ["Review", "Stays"]);
    let ids = |events: &[Event]| events.iter().map(|event| event.id).collect::<Vec<_>>();
    assert!(
        ids(&live().await?).iter().all(|id| ids(&before).contains(id)),
        "an event was made again"
    );

    Ok(())
}

#[laravel::test(app = google_app)]
async fn expired_access_is_renewed_in_the_middle_and_withdrawn_access_is_said(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();

    // Google stops accepting the token before its time.
    google.now().access = "another".to_owned();
    let id = review(&app, &user).await;
    sync(&app).await?;
    assert_eq!(google.titles(), ["Review"]);

    google.now().withdrawn = true;
    edit(&app, &user, &id, json!({ "title": "Review, moved" }))
        .await
        .assert_ok();
    sync(&app).await?;
    let shown = app.get("/settings/connections").acting_as(&user).await;
    let page = shown.assert_inertia();
    let connection = page.prop("connectionSettings.google").expect("the connection");
    assert_eq!(
        (&connection["trouble"], &connection["email"]),
        (&json!(true), &json!("ada@example.com"))
    );
    sync(&app).await?;
    assert_eq!(titles().await?, ["Review, moved"], "what was here must stay");

    google.now().withdrawn = false;
    sign_in(&app, &user).await;
    sync(&app).await?;
    assert_eq!(
        (google.titles(), titles().await?),
        (vec!["Review, moved".to_owned()], vec!["Review, moved".to_owned()])
    );

    Ok(())
}

#[laravel::test(app = google_app)]
async fn the_days_of_a_repeating_event_are_shown_and_only_google_changes_them(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    let day = |series: &str, title: &str, date: &str| {
        let mut day = timed(title, &format!("{date}T10:00:00Z"), &format!("{date}T11:00:00Z"));
        day["recurringEventId"] = json!(series);
        google.put(&format!("{series}_{}", date.replace('-', "")), day);
    };
    day("standup", "Standup", "2027-03-11");
    day("standup", "Standup", "2027-03-12");
    let mut with_guests = timed("With guests", "2027-03-12T14:00:00Z", "2027-03-12T15:00:00Z");
    with_guests["attendees"] = json!([{ "self": true }, { "email": "bob@example.com" }]);
    google.put("guests", with_guests);
    let mut declined = timed("Declined", "2027-03-12T14:00:00Z", "2027-03-12T15:00:00Z");
    declined["attendees"] = json!([{ "self": true, "responseStatus": "declined" }]);
    google.put("declined", declined);
    let id = review(&app, &user).await;
    sync(&app).await?;
    assert_eq!(titles().await?, ["Review", "Standup", "Standup", "With guests"]);

    for event in live().await?.iter().filter(|event| event.source == EventSource::Google) {
        edit(&app, &user, &event.id.to_string(), json!({ "title": "Mine" }))
            .await
            .assert_forbidden();
        app.delete(format!("/events/{}", event.id))
            .acting_as(&user)
            .await
            .assert_forbidden();
    }

    // The person makes our event repeat, in Google: its days take its place.
    google.put(&google_id(&id), json!({ "recurrence": ["RRULE:FREQ=DAILY;COUNT=2"] }));
    day(&google_id(&id), "Review", "2027-03-11");
    day(&google_id(&id), "Review", "2027-03-12");
    google.cancel("standup_20270312");
    sync(&app).await?;
    assert_eq!(titles().await?, ["Review", "Review", "Standup", "With guests"]);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn an_all_day_event_keeps_its_dates_over_a_clock_change_and_in_a_new_zone(
    app: Application,
) -> laravel::Result<()> {
    let (mut user, google) = connected(&app).await?;
    let _http = google.answer();
    update!(user {
        timezone: "America/New_York"
    })
    .await?;
    // The clocks go forward on the 14th, so this day has 23 hours.
    google.put(
        "holiday",
        json!({ "summary": "Holiday", "start": { "date": "2027-03-14" }, "end": { "date": "2027-03-15" } }),
    );
    sync(&app).await?;
    let holiday = live().await?.remove(0);
    let times = |event: &Event| (event.starts_at, event.ends_at);
    assert_eq!(
        times(&holiday),
        (at("2027-03-14T05:00:00Z"), at("2027-03-15T04:00:00Z"))
    );

    let id = holiday.id.to_string();
    edit(&app, &user, &id, json!({ "startsAt": "2027-03-14T06:00:00Z" }))
        .await
        .assert_invalid(&["startsAt"]);
    edit(
        &app,
        &user,
        &id,
        json!({ "startsAt": "2027-03-13T05:00:00Z", "endsAt": "2027-03-14T05:00:00Z" }),
    )
    .await
    .assert_ok();
    sync(&app).await?;
    let there = google.live().remove(0);
    assert_eq!(
        (&there["start"], &there["end"]),
        (&json!({ "date": "2027-03-13" }), &json!({ "date": "2027-03-14" }))
    );

    app.patch("/settings/account")
        .acting_as(&user)
        .json(json!({ "timezone": "Asia/Tokyo" }))
        .await
        .assert_ok();
    let in_tokyo = (at("2027-03-12T15:00:00Z"), at("2027-03-13T15:00:00Z"));
    assert_eq!(times(&live().await?[0]), in_tokyo);
    let writes = google.now().writes;
    sync(&app).await?;
    assert_eq!(times(&live().await?[0]), in_tokyo);
    assert_eq!(google.now().writes, writes, "a new zone is no change to an event");

    Ok(())
}

#[laravel::test(app = google_app)]
async fn an_event_moved_out_of_the_window_is_not_taken_for_deleted(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    let id = review(&app, &user).await;
    google.put("fair", timed("Fair", "2027-03-12T10:00:00Z", "2027-03-12T11:00:00Z"));
    sync(&app).await?;

    let far = timed("Later", "2029-03-12T10:00:00Z", "2029-03-12T11:00:00Z");
    google.put(&google_id(&id), far.clone());
    google.put("fair", far);
    // Both ways of reading: with the token, and everything.
    for forgotten in [0, u64::MAX] {
        google.now().forgotten = forgotten;
        sync(&app).await?;
        let events = live().await?;
        assert_eq!(events.len(), 1);
        assert_eq!(
            (events[0].id.to_string(), events[0].starts_at),
            (id.clone(), at("2029-03-12T10:00:00Z")),
            "our own event is followed, Google's leaves the window"
        );
    }
    assert_eq!(google.live().len(), 2);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn connecting_copies_from_today_on_and_connecting_again_doubles_nothing(app: Application) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let (user, google) = (User::factory().create().await?, Google::new());
    let _http = google.answer();
    schedule(&app, &user, "Yesterday", "2027-03-09T10:00:00Z", "2027-03-09T11:00:00Z").await;
    schedule(
        &app,
        &user,
        "This morning",
        "2027-03-10T08:00:00Z",
        "2027-03-10T09:00:00Z",
    )
    .await;
    google.put(
        "theirs",
        timed("Theirs", "2027-03-12T10:00:00Z", "2027-03-12T11:00:00Z"),
    );

    sign_in(&app, &user).await;
    sync(&app).await?;
    assert_eq!(google.titles(), ["Theirs", "This morning"]);
    assert_eq!(titles().await?, ["Theirs", "This morning", "Yesterday"]);

    app.delete("/google").acting_as(&user).await.assert_no_content();
    assert_eq!(google.now().revoked, ["refresh-1"]);
    assert_eq!(GoogleAccount::query().count().await?, 0);
    assert_eq!(titles().await?, ["This morning", "Yesterday"]);
    assert_eq!(google.titles(), ["Theirs", "This morning"]);

    sign_in(&app, &user).await;
    sync(&app).await?;
    sync(&app).await?;
    assert_eq!(google.titles(), ["Theirs", "This morning"]);
    assert_eq!(titles().await?, ["Theirs", "This morning", "Yesterday"]);

    Ok(())
}

/// Starts a connection, and answers with where Google sends the person back.
async fn start(app: &Application, user: &User) -> (TestResponse, String) {
    let started = app.get("/google/connect").acting_as(user).await;
    let location = started.header("location").expect("an address").to_owned();
    let asked = |name: &str| {
        let start = location.find(&format!("{name}=")).expect("a parameter") + name.len() + 1;
        location[start..].split('&').next().unwrap_or_default().to_owned()
    };
    assert!(location.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
    assert_eq!(
        asked("scope"),
        "openid%20email%20https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fcalendar.events"
    );

    (
        started,
        format!("/google/callback?code=code-1&state={}", asked("state")),
    )
}

async fn sign_in(app: &Application, user: &User) {
    let (started, back) = start(app, user).await;
    app.get(back)
        .acting_as(user)
        .with_cookies_from(&started)
        .await
        .assert_redirect_to("/settings/connections");
}

#[laravel::test(app = google_app)]
async fn a_connection_is_finished_once_by_the_person_who_started_it(app: Application) -> laravel::Result<()> {
    let (ada, eve) = (User::factory().create().await?, User::factory().create().await?);
    let google = Google::new();
    let _http = google.answer();
    let accounts = async || GoogleAccount::query().count().await;

    // Eve opens Ada's link in her own browser, then signs in on Ada's.
    let (started, back) = start(&app, &ada).await;
    app.get(&back)
        .acting_as(&eve)
        .await
        .assert_redirect_to("/settings/connections");
    app.get(&back)
        .acting_as(&eve)
        .with_cookies_from(&started)
        .await
        .assert_redirect();
    assert_eq!(accounts().await?, 0);

    // Without the box for events there is no connection, and what Google gave goes back.
    google.now().scope = "openid email".to_owned();
    sign_in(&app, &ada).await;
    assert_eq!((accounts().await?, google.now().revoked.len()), (0, 1));

    google.now().scope = format!("openid email {EVENTS}");
    let (started, back) = start(&app, &ada).await;
    app.get(&back)
        .acting_as(&ada)
        .with_cookies_from(&started)
        .await
        .assert_redirect();
    let first = GoogleAccount::find(ada.id).await?.expect("connected");
    app.get(&back)
        .acting_as(&ada)
        .with_cookies_from(&started)
        .await
        .assert_redirect();
    let second = GoogleAccount::find(ada.id).await?.expect("still connected");
    assert_eq!(
        second.access_token.as_str(),
        first.access_token.as_str(),
        "the link worked twice"
    );

    Ok(())
}

fn own_database() -> String {
    format!("facedive_google_{}", std::process::id())
}

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!("{}/{database}", base.rsplit_once('/').expect("a database URL").0)
}

fn several_connections() -> Application {
    with_google(app::configure().for_testing(env!("CARGO_MANIFEST_DIR")))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("INERTIA_SSR", "false"),
            ("FACEDIVE_MODE", "self-host"),
        ])
        .with_env("DATABASE_URL", database_url(&own_database()))
        .create()
}

/// Runs a sync until `reached` holds, lets `meanwhile` happen, and lets the sync go on.
async fn interrupted(
    reached: impl Fn() -> bool,
    meanwhile: impl AsyncFnOnce() -> laravel::Result<()>,
) -> laravel::Result<()> {
    let account = lease_next().await?.or_abort(404)?;
    let mut running = pin!(step(account));
    poll_fn(|context| {
        let ended = running.as_mut().poll(context).is_ready();
        assert!(!ended, "the sync ended before the moment came");
        if reached() { Poll::Ready(()) } else { Poll::Pending }
    })
    .await;
    meanwhile().await?;

    running.await
}

#[laravel::test(app = several_connections)]
async fn syncs_stand_what_happens_at_the_same_time(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    // Dropped with its assertions caught, so a failure leaves no database behind.
    let outcome = task::spawn(async move { at_the_same_time(&app).await }).await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    outcome?
}

async fn at_the_same_time(app: &Application) -> laravel::Result<()> {
    let (user, google) = connected(app).await?;
    let _http = google.answer();

    // Four ticks at once: one gets the account, the event is made once.
    let id = review(app, &user).await;
    let tick = async || {
        while let Some(account) = lease_next().await? {
            step(account).await?;
        }
        Ok::<_, laravel::Error>(())
    };
    task::try_join!(tick(), tick(), tick(), tick())?;
    assert_eq!((google.titles(), google.now().writes), (vec!["Review".to_owned()], 1));

    // An edit while the one before it is on its way.
    edit(app, &user, &id, json!({ "title": "Second" })).await.assert_ok();
    interrupted(
        || google.now().writes == 2,
        async || {
            edit(app, &user, &id, json!({ "title": "Third" })).await.assert_ok();
            Ok(())
        },
    )
    .await?;
    assert_eq!(
        (google.titles(), titles().await?),
        (vec!["Second".to_owned()], vec!["Third".to_owned()])
    );
    tick().await?;
    assert_eq!(
        (google.titles(), titles().await?),
        (vec!["Third".to_owned()], vec!["Third".to_owned()])
    );

    // Disconnecting while a sync has read Google's events and not stored them yet.
    google.put(
        "theirs",
        timed("Theirs", "2027-03-12T10:00:00Z", "2027-03-12T11:00:00Z"),
    );
    google.now().forgotten = u64::MAX;
    app.travel(1.minutes());
    update!(GoogleAccount::query() { next_sync_at: laravel::now().timestamp() }).await?;
    interrupted(
        || google.now().full_reads == 2,
        async || {
            app.delete("/google").acting_as(&user).await.assert_no_content();
            Ok(())
        },
    )
    .await?;
    assert_eq!(titles().await?, ["Third"]);
    assert_eq!(GoogleAccount::query().count().await?, 0);
    assert_eq!(told(app, &user).await, 0);

    // A step that lost its lease while Google refused its token leaves the count of tries alone.
    connect(&user).await?;
    google.now().access = "another".to_owned();
    interrupted(
        || google.now().refused == 1,
        async || {
            update!(GoogleAccount::query() { lease_until: None::<Timestamp> }).await?;
            Ok(())
        },
    )
    .await?;
    let tries: i16 = live().await?.iter().map(|event| event.push_tries).sum();
    assert_eq!(tries, 1);

    Ok(())
}

async fn connection(app: &Application, user: &User) -> Value {
    let shown = app.get("/settings/connections").acting_as(user).await;

    shown
        .assert_inertia()
        .prop("connectionSettings.google")
        .expect("the connection")
        .clone()
}

fn guests() -> Value {
    json!({ "attendees": [{ "self": true }, { "email": "bob@example.com" }] })
}

#[laravel::test(app = google_app)]
async fn an_event_that_got_guests_since_is_left_and_the_rest_is_undone(app: Application) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let (user, agent) = common::agent_for("ada@example.com").await?;
    connect(&user).await?;
    let google = Google::new();
    let _http = google.answer();
    let day = || "2027-03-11".to_owned();
    tools::add_task(&agent, "Pack".into(), Some(day()), None, None, None).await?;
    let added = tools::add_event(&agent, "Review".into(), day(), "10:00".into(), None, "11:00".into()).await?;
    let id = common::id_of(&added);
    sync(&app).await?;
    let ask = ItemRef {
        kind: ItemKind::Event,
        id: id.clone(),
    };
    tools::ask_to_delete(&agent, vec![ask]).await?;
    google.put(&google_id(&id), guests());
    sync(&app).await?;

    let question = changes::for_turn(agent.turn_id).await?.pop().expect("the question");
    let refused = changes::answer(&user, &question.id.to_string(), true)
        .await
        .expect_err("read-only");
    assert_eq!(refused.status().as_u16(), 409);
    let undone = changes::undo_all(&user, &agent.turn_id.to_string()).await?;
    assert_eq!((undone.changes.len(), undone.left), (1, 1));
    assert_eq!(Task::query().filter(Task::deleted_at.is_null()).count().await?, 0);
    assert_eq!(titles().await?, ["Review"]);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_connected_app_cannot_change_a_read_only_google_event(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    let mut meeting = timed("Planning", "2027-03-12T14:00:00Z", "2027-03-12T15:00:00Z");
    meeting["attendees"] = guests()["attendees"].clone();
    google.put("meeting", meeting);
    sync(&app).await?;
    let (_, token) = common::app_of(&user, "Claude").await?;
    let id = live().await?.remove(0).id;

    let change = json!({ "id": id, "title": "Mine" });
    let (answer, refused) = common::tool(&app, &token, "edit_event", change).await;
    assert!(refused, "{answer}");
    sync(&app).await?;
    assert_eq!(
        (google.titles(), titles().await?),
        (vec!["Planning".to_owned()], vec!["Planning".to_owned()])
    );

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_read_only_event_says_why_and_one_without_an_organizer_is_read_only(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    let put = |title: &str, fields: Value| {
        google.put(title, timed(title, "2027-03-12T10:00:00Z", "2027-03-12T11:00:00Z"));
        google.put(title, fields);
    };
    put(
        "birthday",
        json!({ "eventType": "birthday", "recurringEventId": "born" }),
    );
    put("guests", guests());
    put("mine", json!({}));
    put("nobody", json!({ "organizer": null }));
    put("repeats", json!({ "recurringEventId": "weekly" }));
    put("theirs", json!({ "organizer": { "email": "bob@example.com" } }));
    sync(&app).await?;

    let page = app.get("/calendar?week=2027-03-12").acting_as(&user).await;
    let page = page.assert_inertia();
    let mut shown: Vec<(String, bool, Value)> = page
        .prop("events")
        .and_then(Value::as_array)
        .expect("events")
        .iter()
        .map(|event| {
            (
                event["title"].as_str().unwrap_or_default().to_owned(),
                event["editable"] == true,
                event["readOnlyWhy"].clone(),
            )
        })
        .collect();
    shown.sort_by(|a, b| a.0.cmp(&b.0));
    let expected = [
        ("birthday", false, json!("birthday")),
        ("guests", false, json!("guests")),
        ("mine", true, Value::Null),
        ("nobody", false, Value::Null),
        ("repeats", false, json!("repeats")),
        ("theirs", false, json!("not_yours")),
    ]
    .map(|(title, editable, why)| (title.to_owned(), editable, why));
    assert_eq!(shown, expected);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn only_a_403_that_means_lost_consent_ends_the_connection(app: Application) -> laravel::Result<()> {
    for (reason, lost, sentences) in [
        ("accessNotConfigured", false, 1),
        ("somethingNew", false, 0),
        ("insufficientPermissions", true, 0),
    ] {
        let (user, google) = connected(&app).await?;
        let _http = google.answer();

        google.now().forbidden = Some(reason);
        sync(&app).await?;
        assert_eq!(connection(&app, &user).await["trouble"], lost, "{reason}");
        assert_eq!(told(&app, &user).await, sentences, "{reason}");

        // Once it is over, the sync goes on by itself unless access was lost.
        google.now().forbidden = None;
        google.put("fair", timed("Fair", "2027-03-12T10:00:00Z", "2027-03-12T11:00:00Z"));
        app.travel(20.minutes());
        sync(&app).await?;
        assert_eq!(titles().await?.len(), usize::from(!lost), "{reason}");

        user.delete().await?;
    }

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_token_that_cannot_be_read_stops_nobody_else(app: Application) -> laravel::Result<()> {
    let (ada, google) = connected(&app).await?;
    let _http = google.answer();
    let bob = User::factory().create().await?;
    connect(&bob).await?;
    let id = ada.id;
    db::query!("UPDATE google_accounts SET access = 'sealed-before', refresh = 'sealed-before' WHERE user_id = {id}")
        .statement()
        .await?;
    let workspace = uuid7();
    db::query!(
        "INSERT INTO slack_workspaces (id, team_id, team_name, bot_user_id, token)
         VALUES ({workspace}, 'T1', 'Acme', 'B1', 'sealed-before')"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO slack_links (user_id, workspace_id, slack_user_id) VALUES ({id}, {workspace}, 'U1')")
        .statement()
        .await?;
    review(&app, &bob).await;

    while let Some(account) = lease_next().await? {
        step(account).await?;
    }

    assert_eq!(google.titles(), ["Review"]);
    assert_eq!(connection(&app, &ada).await["trouble"], true);
    app.delete("/google").acting_as(&ada).await.assert_no_content();
    assert_eq!(GoogleAccount::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_deletion_google_has_not_had_outlives_the_trash(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    let id = review(&app, &user).await;
    sync(&app).await?;
    update!(GoogleAccount::query() { trouble: Some(ConnectionTrouble::AccessLost) }).await?;
    app.delete(format!("/events/{id}"))
        .acting_as(&user)
        .await
        .assert_no_content();

    app.travel((31 * 24).hours());
    purge_trash().await?;
    sign_in(&app, &user).await;
    sync(&app).await?;

    assert!(google.live().is_empty() && live().await?.is_empty());

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_creation_google_refuses_is_said_once(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    google.now().no_inserts = true;
    review(&app, &user).await;

    sync(&app).await?;
    assert_eq!(told(&app, &user).await, 1);
    app.travel(61.minutes());
    sync(&app).await?;
    assert_eq!((told(&app, &user).await, google.now().writes), (0, 0));

    Ok(())
}

#[laravel::test(app = google_app)]
async fn access_is_not_given_back_while_a_connection_of_the_same_google_person_stays(
    app: Application,
) -> laravel::Result<()> {
    let (ada, google) = connected(&app).await?;
    let _http = google.answer();

    // The box for events left empty, on a page that still offered to connect.
    google.now().scope = "openid email".to_owned();
    sign_in(&app, &ada).await;
    // Another account connected to the same Google person disconnects.
    let other = User::factory().create().await?;
    connect(&other).await?;
    app.delete("/google").acting_as(&other).await.assert_no_content();
    assert_eq!(google.now().revoked, [""; 0]);

    app.delete("/google").acting_as(&ada).await.assert_no_content();
    assert_eq!(google.now().revoked, ["refresh-1"]);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_series_deleted_in_google_takes_its_days_with_it(app: Application) -> laravel::Result<()> {
    let (_, google) = connected(&app).await?;
    let _http = google.answer();
    for date in ["20270311", "20270312"] {
        let mut day = timed("Standup", "2027-03-11T10:00:00Z", "2027-03-11T11:00:00Z");
        day["recurringEventId"] = json!("standup");
        google.put(&format!("standup_{date}"), day);
    }
    sync(&app).await?;

    google.cancel("standup");
    sync(&app).await?;

    assert!(live().await?.is_empty());

    Ok(())
}

#[laravel::test(app = google_app)]
async fn deleting_a_series_in_google_keeps_the_series_split_off_from_it(app: Application) -> laravel::Result<()> {
    let (_, google) = connected(&app).await?;
    let _http = google.answer();
    for (title, series, moment) in [
        ("Earlier", "standup", "20270311T100000Z"),
        ("Later", "standup_R20270312T100000", "20270312T100000Z"),
    ] {
        let mut day = timed(title, "2027-03-11T10:00:00Z", "2027-03-11T11:00:00Z");
        day["recurringEventId"] = json!(series);
        google.put(&format!("{series}_{moment}"), day);
    }
    sync(&app).await?;

    google.cancel("standup");
    sync(&app).await?;

    assert_eq!(titles().await?, ["Later"]);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_wake_during_a_step_makes_it_end_due_again(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();

    let account = lease_next().await?.expect("due");
    told(&app, &user).await;
    step(account).await?;

    assert!(lease_next().await?.is_some());

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_wake_does_not_cut_the_pause_after_no_answer(app: Application) -> laravel::Result<()> {
    let (user, google) = connected(&app).await?;
    let _http = google.answer();
    google.now().silent = true;
    sync(&app).await?;

    told(&app, &user).await;
    assert!(lease_next().await?.is_none());
    app.travel(1.minutes());
    assert!(lease_next().await?.is_some());

    Ok(())
}
