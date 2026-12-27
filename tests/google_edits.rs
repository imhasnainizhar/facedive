//! A change by the person that meets a change or a refusal from Google.

#[allow(dead_code)]
#[path = "common/stand_in_google.rs"]
mod stand_in_google;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, PoisonError};

use app::config::integrations::Integrations;
use app::google::sync::{lease_next, step};
use app::models::{Event, GoogleAccount, User};
use laravel::foundation::ApplicationBuilder;
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use stand_in_google::Google;

const NOW: &str = "2027-03-10T15:00:00Z";

fn with_google() -> ApplicationBuilder {
    app::testing::configure().with_envs([("GOOGLE_CLIENT_ID", "client-1"), ("GOOGLE_CLIENT_SECRET", "secret-1")])
}

fn google_app() -> Application {
    with_google().create()
}

async fn connected(app: &Application) -> laravel::Result<User> {
    app.travel_to(NOW.parse::<Timestamp>()?);
    let user = User::factory().create().await?;
    create!(GoogleAccount {
        user_id: user.id,
        google_sub: "google-ada",
        email: "ada@example.com",
        access_token: "access-0",
        refresh_token: "refresh-1",
        expires_at: laravel::now().timestamp() + 24.hours(),
        next_sync_at: laravel::now().timestamp(),
    })
    .await?;

    Ok(user)
}

async fn sync(app: &Application) -> laravel::Result<()> {
    app.travel(1.minutes());
    update!(GoogleAccount::query() { next_sync_at: laravel::now().timestamp() }).await?;
    if let Some(account) = lease_next().await? {
        step(account).await?;
    }

    Ok(())
}

async fn review(app: &Application, user: &User) -> String {
    let made = app
        .post("/events")
        .acting_as(user)
        .json(json!({
            "key": uuid7(), "title": "Review",
            "startsAt": "2027-03-11T10:00:00Z", "endsAt": "2027-03-11T11:00:00Z"
        }))
        .await;

    made.assert_created().json()["event"]["id"]
        .as_str()
        .expect("an id")
        .to_owned()
}

#[laravel::test(app = google_app)]
async fn a_save_from_an_old_panel_does_not_overwrite_what_google_changed(app: Application) -> laravel::Result<()> {
    let user = connected(&app).await?;
    let google = Google::new();
    let _http = google.answer();
    let id = review(&app, &user).await;
    sync(&app).await?;
    google.put(&id.replace('-', ""), json!({ "summary": "Renamed in Google" }));
    sync(&app).await?;

    let answer = app
        .patch(format!("/events/{id}"))
        .acting_as(&user)
        .json(json!({ "title": "Mine", "seen": { "title": "Review" } }))
        .await;

    let body = answer.assert_status(409).json();
    assert_eq!(body["code"], "changed_in_google");
    assert_eq!(body["item"]["title"], "Renamed in Google");
    sync(&app).await?;
    assert_eq!(google.titles(), ["Renamed in Google"]);

    // A field Google did not touch is saved.
    app.patch(format!("/events/{id}"))
        .acting_as(&user)
        .json(json!({ "startsAt": "2027-03-11T10:30:00Z", "seen": { "startsAt": "2027-03-11T10:00:00Z" } }))
        .await
        .assert_ok();

    Ok(())
}

static INSERTING: AtomicBool = AtomicBool::new(false);
static EDITED: AtomicBool = AtomicBool::new(false);
/// The titles Google was asked to create.
static INSERTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn inserts() -> Vec<String> {
    INSERTS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Refuses every creation, and holds the first answer back until `EDITED`.
fn google_that_refuses_slowly() -> Application {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!("http://{}", listener.local_addr().expect("an address"));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream);
                let (mut first, mut line, mut length) = (String::new(), String::new(), 0);
                reader.read_line(&mut first).expect("a request");
                while reader.read_line(&mut line).expect("a header") > 2 {
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().expect("a length");
                    }
                    line.clear();
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).expect("a body");

                let (status, answer) = if first.starts_with("POST") {
                    let asked: Value = serde_json::from_slice(&body).expect("JSON");
                    INSERTS
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(asked["summary"].as_str().unwrap_or_default().to_owned());
                    INSERTING.store(true, SeqCst);
                    for _ in 0..500 {
                        if EDITED.load(SeqCst) {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    (
                        "403 Forbidden",
                        json!({ "error": { "errors": [{ "reason": "forbidden" }] } }),
                    )
                } else if first.contains("/events/") {
                    ("404 Not Found", json!({}))
                } else {
                    ("200 OK", json!({ "items": [], "nextSyncToken": "1" }))
                };
                let answer = answer.to_string();
                write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\
                     connection: close\r\n\r\n{answer}",
                    answer.len()
                )
                .expect("an answer sent");
            });
        }
    });

    with_google()
        // Tests refuse APP_ENV=local, which the variable needs.
        .with_config(move |config, _| {
            config.section_mut::<Integrations>().google_stand_in_url = url.parse().ok();
        })
        .create()
}

#[laravel::test(app = google_that_refuses_slowly)]
async fn a_change_made_while_a_creation_is_refused_is_sent_soon(app: Application) -> laravel::Result<()> {
    let user = connected(&app).await?;
    let id = review(&app, &user).await;

    let account = lease_next().await?.expect("due");
    let (stepped, ()) = laravel::task::join!(step(account), async {
        while !INSERTING.load(SeqCst) {
            laravel::task::sleep(10.milliseconds()).await;
        }
        app.patch(format!("/events/{id}"))
            .acting_as(&user)
            .json(json!({ "title": "Better" }))
            .await
            .assert_ok();
        EDITED.store(true, SeqCst);
    });
    stepped?;

    app.travel(1.minutes());
    if let Some(account) = lease_next().await? {
        step(account).await?;
    }

    assert_eq!(inserts(), ["Review", "Better"]);
    assert_eq!(Event::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_new_length_is_not_put_on_a_start_that_google_moved(app: Application) -> laravel::Result<()> {
    let user = connected(&app).await?;
    let google = Google::new();
    let _http = google.answer();
    let id = review(&app, &user).await;
    sync(&app).await?;
    google.put(
        &id.replace('-', ""),
        json!({ "start": { "dateTime": "2027-03-11T10:30:00Z" } }),
    );
    sync(&app).await?;

    // Only the end is sent; the start the panel showed comes along in `seen`.
    let answer = app
        .patch(format!("/events/{id}"))
        .acting_as(&user)
        .json(json!({
            "endsAt": "2027-03-11T12:00:00Z",
            "seen": { "startsAt": "2027-03-11T10:00:00Z", "endsAt": "2027-03-11T11:00:00Z" }
        }))
        .await;

    let body = answer.assert_status(409).json();
    assert_eq!(body["code"], "changed_in_google");
    assert_eq!(body["item"]["startsAt"], "2027-03-11T10:30:00Z");

    Ok(())
}
