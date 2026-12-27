//! Slack and Google without Pro (docs/architecture/slack-and-google.md, "Without Pro"), and calls that never connected.

#[allow(dead_code)]
#[path = "common/stand_in_google.rs"]
mod stand_in_google;

use app::agent::run;
use app::google::sync::{lease_next, step};
use app::models::{
    AiChat, AiTurn, GoogleAccount, Plan, Provider, SlackLink, SlackWorkspace, UnpaidRequest, UsageEntry, User,
};
use app::runs::power::Trouble;
use app::runs::powers::http::call;
use laravel::ai::{ProviderTarget, StepRequest, StepStream, TextProvider};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;
use stand_in_google::Google;
use tokio::net::TcpListener;

fn platform() -> Application {
    app::testing::configure()
        .with_envs([
            ("FACEDIVE_MODE", "platform"),
            ("FACEDIVE_ANTHROPIC_KEY", "sk-ant-of-facedive"),
            ("GOOGLE_CLIENT_ID", "client-1"),
            ("GOOGLE_CLIENT_SECRET", "secret-1"),
            ("SLACK_CLIENT_ID", "client-2"),
            ("SLACK_CLIENT_SECRET", "secret-2"),
            ("SLACK_SIGNING_SECRET", "signing-2"),
        ])
        .create()
}

async fn basic() -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email: "ada@example.com",
        password: "a-long-password",
        timezone: "UTC"
    })
    .await
}

async fn set_plan(user: &mut User, plan: Plan) -> laravel::Result<()> {
    update!(user { plan }).await?;

    Ok(())
}

async fn google_step(app: &Application) -> laravel::Result<Option<app::models::ConnectionTrouble>> {
    app.travel(1.minutes());
    update!(GoogleAccount::query() { next_sync_at: laravel::now().timestamp() }).await?;
    step(lease_next().await?.expect("due")).await?;
    let account = GoogleAccount::query().first().await?.expect("the connection");

    Ok(account.trouble)
}

#[laravel::test(app = platform)]
async fn syncing_and_the_plan_time_say_that_pro_is_needed(app: Application) -> laravel::Result<()> {
    let user = basic().await?;

    let refused = [
        app.post("/google/sync").acting_as(&user).await,
        app.patch("/slack")
            .acting_as(&user)
            .json(json!({ "planMinute": 480 }))
            .await,
    ];
    for answer in refused {
        answer.assert_status(403).assert_json_path("code", "pro_only");
    }

    Ok(())
}

#[laravel::test(app = platform)]
async fn time_on_basic_is_no_part_of_how_long_google_has_refused(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-03-10T15:00:00Z".parse::<Timestamp>().expect("a moment"));
    let mut user = basic().await?;
    set_plan(&mut user, Plan::Pro).await?;
    create!(GoogleAccount {
        user_id: user.id,
        google_sub: "google-ada",
        email: "ada@example.com",
        access_token: "access-0",
        refresh_token: "refresh-1",
        expires_at: laravel::now().timestamp() + 72.hours(),
        next_sync_at: laravel::now().timestamp(),
    })
    .await?;
    let google = Google::new();
    let _http = google.answer();
    google.now().forbidden = Some("somethingNew");
    assert_eq!(google_step(&app).await?, None);

    set_plan(&mut user, Plan::Basic).await?;
    app.travel(25.hours());
    assert_eq!(google_step(&app).await?, None);

    set_plan(&mut user, Plan::Pro).await?;
    assert_eq!(google_step(&app).await?, None, "said after one refusal on Pro");

    Ok(())
}

#[laravel::test(app = platform)]
async fn slack_is_not_asked_about_a_workspace_of_basic_people(app: Application) -> laravel::Result<()> {
    let mut user = basic().await?;
    let workspace = create!(SlackWorkspace {
        team_id: "T1",
        team_name: "Acme",
        bot_user_id: "UBOT",
        token: laravel::crypt::encrypt_string("xoxb-T1")?,
        created_at: laravel::now().timestamp(),
    })
    .await?;
    create!(SlackLink {
        user_id: user.id,
        workspace_id: workspace.id,
        slack_user_id: "U1",
    })
    .await?;
    let slack = client::fake()
        .with("slack.com/api/auth.test", json!({ "ok": true }))
        .prevent_stray_requests();

    app.travel(25.hours());
    app.tick("slack-plan").await?;
    slack.assert_sent_count(0);

    set_plan(&mut user, Plan::Pro).await?;
    app.tick("slack-plan").await?;
    slack.assert_sent_count(1);

    Ok(())
}

/// A provider whose step is a real request to `0`.
struct At(String);

impl TextProvider for At {
    async fn stream_step(&self, _request: &StepRequest) -> laravel::Result<StepStream> {
        client::get(&self.0).await?;
        unreachable!("nothing answers there")
    }
}

/// An `https` address whose server hangs up on the TLS hello.
async fn without_tls() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("https://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { while listener.accept().await.is_ok() {} });

    address
}

#[laravel::test(app = platform)]
async fn a_step_whose_tls_failed_is_not_charged(_app: Application) -> laravel::Result<()> {
    let mut user = basic().await?;
    set_plan(&mut user, Plan::Pro).await?;
    app::billing::wallet::grant_month(
        user.id,
        "in_now",
        laravel::now().timestamp() - 24.hours(),
        laravel::now().timestamp() + 24.hours(),
    )
    .await?;
    let chat = create!(AiChat {
        user: &user,
        title: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        model_name: "Claude Sonnet 5.5",
    })
    .await?;
    let turn = create!(AiTurn {
        chat_id: chat.id,
        user_id: user.id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        beat_at: laravel::now().timestamp(),
    })
    .await?;

    let provider = At(without_tls().await);
    run::start(turn.clone(), ProviderTarget::custom_named("anthropic", provider)).await?;
    let mut watched = run::watch(&turn);
    task::timeout(10.seconds(), async {
        while let Some(turn) = watched.next().await? {
            if serde_json::to_value(turn)?["status"] != "running" {
                break;
            }
        }
        Ok::<_, laravel::Error>(())
    })
    .await??;

    assert_eq!(UsageEntry::query().count().await?, 0);
    assert_eq!(UnpaidRequest::query().count().await?, 0);

    Ok(())
}

/// Takes ten seconds for the time-out while connecting and fifteen for the one after.
#[laravel::test]
async fn a_time_out_is_later_while_connecting_and_unknown_once_connected(_app: Application) -> laravel::Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            held.push(stream);
        }
    });

    // The same silent server: over `https` the handshake never ends, over `http` the request is with it.
    let (connecting, connected) = tokio::join!(
        call(client::post(format!("https://{address}"))),
        call(client::post(format!("http://{address}"))),
    );
    assert_eq!(connecting.err(), Some(Trouble::Later));
    assert_eq!(connected.err(), Some(Trouble::Unknown));

    Ok(())
}
