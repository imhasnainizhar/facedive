//! A connection that was started, and what a Basic person hears when they attach a Drive file.

use app::models::{Task, TaskStatus, User};
use laravel::http::client::{self, HttpFake};
use laravel::model::create;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn with_slack() -> Application {
    app::testing::configure()
        .with_envs([
            ("SLACK_CLIENT_ID", "client-1"),
            ("SLACK_CLIENT_SECRET", "client-secret"),
            ("SLACK_SIGNING_SECRET", "signing-secret"),
        ])
        .create()
}

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

async fn press_connect(app: &Application, user: &User) -> String {
    let sent = app.get("/slack/connect").acting_as(user).await;
    let address = sent.header("location").expect("an address");
    let state = address.split("state=").nth(1).expect("a state");

    format!("/slack/callback?code=code-1&state={state}")
}

/// The request carries nothing of the session that pressed Connect, as when another request saved over it.
async fn come_back(app: &Application, user: &User, address: &str, slack: &HttpFake) -> usize {
    app.get(address)
        .acting_as(user)
        .await
        .assert_redirect_to("/settings/connections");

    slack.sent().len()
}

#[laravel::test(app = with_slack)]
async fn a_started_connection_outlives_the_session_and_works_once_for_its_person(
    app: Application,
) -> laravel::Result<()> {
    let (ada, eve) = (User::factory().create().await?, User::factory().create().await?);
    let slack = client::fake()
        .with(
            "slack.com/api/oauth.v2.access",
            json!({
                "ok": true, "access_token": "xoxb-new", "bot_user_id": "B1",
                "team": { "id": "T1", "name": "Acme" }, "authed_user": { "id": "U1" }
            }),
        )
        .prevent_stray_requests();

    // Two tabs, each with its own link.
    let first = press_connect(&app, &ada).await;
    let second = press_connect(&app, &ada).await;

    assert_eq!(come_back(&app, &eve, &first, &slack).await, 0, "another person");
    assert_eq!(come_back(&app, &ada, &first, &slack).await, 1, "the first tab");
    assert_eq!(come_back(&app, &ada, &first, &slack).await, 1, "the same link again");
    assert_eq!(come_back(&app, &ada, &second, &slack).await, 2, "the second tab");

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_basic_person_who_attaches_a_drive_file_is_told_that_it_is_part_of_pro(
    app: Application,
) -> laravel::Result<()> {
    let user = create!(User {
        name: "Ada",
        email: format!("{}@example.com", uuid7()),
        password: "a-long-password",
        timezone: "UTC",
    })
    .await?;
    let task = create!(Task {
        user: &user,
        title: "Plan the offsite",
        status: TaskStatus::Todo,
    })
    .await?;

    let answer = app
        .post(format!("/tasks/{}/files", task.id))
        .acting_as(&user)
        .json(json!({
            "driveId": "a", "name": "a.pdf", "mime": "application/pdf",
            "link": "https://drive.google.com/file/d/a/view"
        }))
        .await;

    let body: Value = answer.assert_status(403).json();
    assert_eq!(body["code"], "pro_only");

    Ok(())
}
