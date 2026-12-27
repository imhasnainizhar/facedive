use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

use app::config::integrations::Integrations;
use app::models::{Event, EventSource, Plan, SlackLink, SlackWorkspace, Task, TaskCreation, TaskStatus, User};
use app::outbound::encode;
use app::slack::link;
use app::slack::oauth::Grant;
use hmac::{Hmac, KeyInit, Mac};
use laravel::http::client::{self, HttpFake};
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};
use serde_json::Value;
use sha2::Sha256;

const SECRET: &str = "signing-secret";

fn with_slack(mode: &str) -> Application {
    app::testing::configure()
        .with_envs([
            ("SLACK_CLIENT_ID", "client-1"),
            ("SLACK_CLIENT_SECRET", "client-secret"),
            ("SLACK_SIGNING_SECRET", SECRET),
            ("FACEDIVE_MODE", mode),
        ])
        .create()
}

fn slack_app() -> Application {
    with_slack("self-host")
}

fn platform() -> Application {
    with_slack("platform")
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a moment")
}

fn signature(secret: &str, sent_at: i64, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("a key");
    mac.update(format!("v0:{sent_at}:{body}").as_bytes());
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();

    format!("v0={hex}")
}

async fn deliver(app: &Application, path: &str, sent_at: i64, signature: &str, body: &str) -> TestResponse {
    app.post(path)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("x-slack-request-timestamp", sent_at.to_string())
        .header("x-slack-signature", signature)
        .body(body.to_owned())
        .await
}

async fn from_slack(app: &Application, path: &str, body: &str) -> TestResponse {
    let now = laravel::now().timestamp().as_second();

    deliver(app, path, now, &signature(SECRET, now, body), body).await
}

fn command(team: &str, person: &str, trigger: &str, text: &str) -> String {
    format!(
        "command=%2Ffacedive&team_id={team}&user_id={person}&trigger_id={trigger}&text={}",
        encode(text)
    )
}

/// What the person reads after typing `/facedive {text}`, as U1 of T1.
async fn type_in(app: &Application, text: &str) -> String {
    let answer = from_slack(app, "/slack/command", &command("T1", "U1", &uuid7().to_string(), text)).await;

    said(&answer)
}

fn said(answer: &TestResponse) -> String {
    answer.assert_ok().assert_json_path("response_type", "ephemeral");

    answer.json()["text"].as_str().expect("a text").to_owned()
}

async fn person(zone: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email: format!("{}@example.com", uuid7()),
        password: "a-long-password",
        timezone: zone
    })
    .await
}

async fn workspace(team: &str) -> laravel::Result<SlackWorkspace> {
    create!(SlackWorkspace {
        team_id: team,
        team_name: "Acme",
        bot_user_id: "B1",
        token: laravel::crypt::encrypt_string(&format!("xoxb-{team}"))?,
        created_at: laravel::now().timestamp(),
    })
    .await
}

/// A person in `zone` who is U1 of T1.
async fn linked(zone: &str) -> laravel::Result<User> {
    let user = person(zone).await?;
    let team = workspace("T1").await?;
    link_to(&user, &team, "U1").await?;

    Ok(user)
}

async fn link_to(user: &User, team: &SlackWorkspace, slack_user_id: &str) -> laravel::Result<SlackLink> {
    create!(SlackLink {
        user_id: user.id,
        workspace_id: team.id,
        slack_user_id
    })
    .await
}

async fn tasks() -> laravel::Result<Vec<Task>> {
    Task::query().order_by(Task::created_at).get().await
}

async fn add_task(user: &User, title: &str, due_on: Date, start_minute: Option<i16>) -> laravel::Result<Task> {
    create!(Task {
        user: user,
        title,
        status: TaskStatus::Todo,
        due_on: Some(due_on),
        start_minute,
        duration_minutes: start_minute.map(|_| 30),
    })
    .await
}

/// The plans that were sent: to whom, and the text.
fn plans(slack: &HttpFake) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    slack
        .sent()
        .iter()
        .filter(|request| request.url().ends_with("/api/chat.postMessage"))
        .map(|request| (text(&request.data()["channel"]), text(&request.data()["text"])))
        .collect()
}

async fn choose_plan_time(app: &Application, user: &User, minute: Value) -> TestResponse {
    app.patch("/slack")
        .acting_as(user)
        .json(json!({ "planMinute": minute }))
        .await
}

async fn connection(app: &Application, user: &User) -> Value {
    let shown = app.get("/settings/connections").acting_as(user).await;
    let page = shown.assert_ok().assert_inertia();

    page.prop("connectionSettings.slack").expect("the connection").clone()
}

#[laravel::test(app = slack_app)]
async fn a_forged_old_or_altered_request_is_refused_and_adds_nothing(app: Application) -> laravel::Result<()> {
    linked("UTC").await?;
    let victim = person("UTC").await?;
    link_to(&victim, &workspace("T2").await?, "U2").await?;
    let now = laravel::now().timestamp().as_second();
    let body = command("T1", "U1", "t1", "buy milk");
    let signed = signature(SECRET, now, &body);

    for (why, sent_at, signature, body) in [
        ("another secret", now, signature("guess", now, &body), body.clone()),
        ("another person", now, signed.clone(), body.replace("U1", "U2")),
        ("another time", now + 1, signed.clone(), body.clone()),
        ("cut short", now, signed[..20].to_owned(), body.clone()),
        ("no signature", now, String::new(), body.clone()),
        ("too old", now - 330, signature(SECRET, now - 330, &body), body.clone()),
        (
            "from the future",
            now + 330,
            signature(SECRET, now + 330, &body),
            body.clone(),
        ),
    ] {
        for path in ["/slack/command", "/slack/interact"] {
            let answer = deliver(&app, path, sent_at, &signature, &body).await;
            assert_eq!(answer.status(), 401, "{path}: {why}");
        }
    }
    assert!(tasks().await?.is_empty());

    // The address is not signed, so what it says about the person counts for nothing.
    let answer = deliver(&app, "/slack/command?user_id=U2&team_id=T2", now, &signed, &body).await;
    assert_eq!(said(&answer), "Added: buy milk");
    assert_ne!(tasks().await?[0].user_id, victim.id);

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn a_command_sent_twice_makes_one_task(app: Application) -> laravel::Result<()> {
    linked("UTC").await?;
    let body = command("T1", "U1", "trigger-1", "buy milk");

    let (first, second) = laravel::task::join!(
        from_slack(&app, "/slack/command", &body),
        from_slack(&app, "/slack/command", &body)
    );
    let third = from_slack(&app, "/slack/command", &body).await;

    for answer in [first, second, third] {
        assert_eq!(said(&answer), "Added: buy milk");
    }
    assert_eq!(tasks().await?.len(), 1);
    assert_eq!(TaskCreation::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn the_same_person_id_in_another_workspace_reaches_nobody(app: Application) -> laravel::Result<()> {
    linked("UTC").await?;
    workspace("T2").await?;

    for (team, person) in [("T2", "U1"), ("T3", "U1"), ("T1", "U9")] {
        let answer = from_slack(&app, "/slack/command", &command(team, person, "t", "buy milk")).await;
        let text = said(&answer);
        assert!(
            text.starts_with("Connect Slack") && text.ends_with("/settings/connections"),
            "{text}"
        );
    }
    assert!(tasks().await?.is_empty());

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn only_a_day_and_a_time_at_the_end_are_understood(app: Application) -> laravel::Result<()> {
    linked("Asia/Karachi").await?;
    // 00:30 on Friday 1 January 2027 in Karachi, and still Thursday in UTC.
    app.travel_to(at("2026-12-31T19:30:00Z"));
    let on = |day| Some(date(2027, 1, day));
    let mut seen = Vec::new();

    for (typed, title, due_on, start) in [
        ("buy milk tomorrow 15:00", "buy milk", on(2), Some(900)),
        ("buy milk today", "buy milk", on(1), None),
        ("call Bo friday", "call Bo", on(8), None),
        ("call Bo Monday 9:05", "call Bo", on(4), Some(545)),
        ("stand-up 08:00", "stand-up", on(1), Some(480)),
        ("late show today 23:55", "late show", on(1), Some(1435)),
        ("plan tomorrow with Bo", "plan tomorrow with Bo", None, None),
        ("watch the final 3:1", "watch the final 3:1", None, None),
        ("fix the 25:00 bug 25:00", "fix the 25:00 bug 25:00", None, None),
        ("read chapter 12:5", "read chapter 12:5", None, None),
        ("print in 16:9", "print in 16:9", None, None),
        ("call Bo fri", "call Bo", on(8), None),
        ("call Bo Tues", "call Bo", on(5), None),
        ("call Bo thurs 9:05", "call Bo", on(7), Some(545)),
        ("buy milk tomorrow at 15:00", "buy milk", on(2), Some(900)),
        ("Call Ada at 3pm tomorrow", "Call Ada", on(2), Some(900)),
        ("call Bo 9:05 Monday", "call Bo", on(4), Some(545)),
        ("meet Ana at school", "meet Ana at school", None, None),
        ("meet Ana at school at 3pm", "meet Ana at school", on(1), Some(900)),
        ("call Bo mon 3:30PM", "call Bo", on(4), Some(930)),
        ("call Bo sat at 3 pm", "call Bo", on(2), Some(900)),
        ("lunch 12pm", "lunch", on(1), Some(720)),
        ("take off tomorrow 12:10 am", "take off", on(2), Some(10)),
        ("fix 13pm", "fix 13pm", None, None),
        ("fix 0 am", "fix 0 am", None, None),
        ("fix 15:00 pm", "fix 15:00 pm", None, None),
        ("say who I am", "say who I am", None, None),
        // A time alone that has passed is tomorrow's, but not one with its day said.
        ("sleep 0:29", "sleep", on(2), Some(29)),
        ("sleep at 12am", "sleep", on(2), Some(0)),
        ("sleep 0:30", "sleep", on(1), Some(30)),
        ("sleep today 0:29", "sleep", on(1), Some(29)),
        ("salt &amp; &lt;b&gt;", "salt & <b>", None, None),
    ] {
        let answer = type_in(&app, typed).await;
        // Under travelled time rows tie on `created_at`, so the newest is the one not seen before.
        let task = tasks()
            .await?
            .into_iter()
            .find(|task| !seen.contains(&task.id))
            .expect("a task");
        seen.push(task.id);
        assert_eq!(
            (task.title.as_str(), task.due_on, task.start_minute),
            (title, due_on, start),
            "{typed}: {answer}"
        );
        assert!(answer.starts_with("Added: "), "{answer}");
    }
    let made = tasks().await?.len();

    assert_eq!(
        type_in(&app, "call <!channel> tomorrow 15:00").await,
        "Added: call !channel, Saturday 2 January at 15:00"
    );
    assert_eq!(
        type_in(&app, "&lt;!channel&gt;").await,
        "Added: &lt;!channel&gt;",
        "a title must not call a channel"
    );
    for nothing in [
        "",
        "tomorrow",
        "friday 15:00",
        "tomorrow at 3 pm",
        "late today 23:58",
        &"x".repeat(201),
    ] {
        let answer = type_in(&app, nothing).await;
        assert!(!answer.starts_with("Added"), "{nothing}: {answer}");
    }
    assert_eq!(tasks().await?.len(), made + 2);

    Ok(())
}

#[laravel::test(app = platform)]
async fn slack_is_no_way_round_the_monthly_limit(app: Application) -> laravel::Result<()> {
    let mut user = linked("UTC").await?;

    let answer = type_in(&app, "buy milk &amp; eggs tomorrow").await;
    assert_eq!(answer, "Slack is part of Pro. Not added: buy milk &amp; eggs tomorrow");
    assert!(tasks().await?.is_empty());
    app.get("/slack/connect")
        .acting_as(&user)
        .await
        .assert_redirect_to("/settings/connections");

    update!(user { plan: Plan::Pro }).await?;
    assert_eq!(type_in(&app, "buy milk").await, "Added: buy milk");

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn a_message_becomes_a_task_with_its_first_line_and_a_link(app: Application) -> laravel::Result<()> {
    linked("UTC").await?;
    let slack = client::fake().with("hooks.slack.com/*", "ok").prevent_stray_requests();
    let point_at = |trigger: &str, url: &str, text: &str| {
        let payload = json!({
            "type": "message_action",
            "callback_id": "add_to_facedive",
            "trigger_id": trigger,
            "response_url": url,
            "message_ts": "1712345678.123456",
            "message": { "type": "message", "ts": "1712345678.123456", "user": "U7", "text": text },
            "user": { "id": "U1", "name": "ada" },
            "channel": { "id": "C123ABC456", "name": "general" },
            "team": { "id": "T1", "domain": "example" },
        });
        format!("payload={}", encode(&payload.to_string()))
    };
    let link = "https://example.slack.com/archives/C123ABC456/p1712345678123456";

    let body = point_at(
        "t1",
        "https://hooks.slack.com/app/1",
        "\nSee <https://acme.test|the brief> &amp; reply\nsecret second line",
    );
    for _ in 0..2 {
        from_slack(&app, "/slack/interact", &body).await.assert_ok();
    }
    // An address that is not Slack's gets nothing, even signed.
    let long = point_at("t2", "https://hooks.slack.com.evil.test/1", &"é".repeat(500));
    from_slack(&app, "/slack/interact", &long).await.assert_ok();

    let made = tasks().await?;
    assert_eq!(made.len(), 2);
    assert_eq!(made[0].title, format!("See the brief & reply {link}"));
    assert_eq!(made[1].title.chars().count(), 200);
    assert!(made[1].title.ends_with(&format!("é… {link}")), "{}", made[1].title);

    laravel::task::timeout(5.seconds(), async {
        while slack.sent().len() < 2 {
            laravel::task::sleep(10.milliseconds()).await;
        }
    })
    .await?;
    for answer in slack.sent() {
        assert_eq!(answer.url(), "https://hooks.slack.com/app/1");
        assert_eq!(answer.data()["response_type"], "ephemeral");
        assert_eq!(
            answer.data()["text"],
            format!("Added: See the brief &amp; reply {link}")
        );
    }

    Ok(())
}

fn granted(team: &str, person: &str) -> Value {
    json!({
        "ok": true, "access_token": format!("xoxb-{team}-new"), "token_type": "bot", "scope": "commands,chat:write",
        "bot_user_id": "B1", "app_id": "A1", "team": { "id": team, "name": "Acme" },
        "authed_user": { "id": person }, "enterprise": null, "is_enterprise_install": false
    })
}

/// Presses Connect, and gives back the session with the way Slack sends the person back.
async fn press_connect(app: &Application, user: &User) -> (TestResponse, String) {
    let sent = app.get("/slack/connect").acting_as(user).await;
    let address = sent.header("location").expect("an address").to_owned();
    assert!(
        address.starts_with("https://slack.com/oauth/v2/authorize?client_id=client-1&scope=commands%2Cchat%3Awrite&"),
        "{address}"
    );
    let state = address.split("state=").nth(1).expect("a state").to_owned();

    (sent, format!("/slack/callback?code=code-1&state={state}"))
}

async fn come_back(app: &Application, user: &User, session: &TestResponse, address: &str) {
    app.get(address)
        .acting_as(user)
        .with_cookies_from(session)
        .await
        .assert_redirect_to("/settings/connections");
}

#[laravel::test(app = slack_app)]
async fn the_way_back_from_slack_works_once_and_only_for_who_started_it(app: Application) -> laravel::Result<()> {
    let (ada, eve) = (person("UTC").await?, person("UTC").await?);
    let slack = client::fake()
        .with("slack.com/api/oauth.v2.access", granted("T1", "U1"))
        .prevent_stray_requests();

    let (session, address) = press_connect(&app, &ada).await;
    // Eve opens Ada's address in her own browser, and in Ada's after signing in there.
    let (eves, _) = press_connect(&app, &eve).await;
    come_back(&app, &eve, &eves, &address).await;
    come_back(&app, &eve, &session, &address).await;
    assert_eq!(slack.sent().len(), 0);
    assert_eq!(connection(&app, &eve).await["team"], Value::Null);

    let (session, address) = press_connect(&app, &ada).await;
    come_back(&app, &ada, &session, &address).await;
    come_back(&app, &ada, &session, &address).await;
    slack.assert_sent_count(1);
    assert_eq!(
        connection(&app, &ada).await,
        json!({ "ready": true, "team": "Acme", "trouble": false, "planMinute": null })
    );
    let stored = laravel::db::query!("SELECT token FROM slack_workspaces")
        .scalar::<String>()
        .await?;
    assert!(!stored.expect("a token").contains("xoxb"));

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn a_slack_person_stays_with_the_first_account(app: Application) -> laravel::Result<()> {
    let first = linked("UTC").await?;
    let second = person("UTC").await?;
    let slack = client::fake()
        .with("slack.com/api/oauth.v2.access", granted("T1", "U1"))
        .prevent_stray_requests();

    let (session, address) = press_connect(&app, &second).await;
    come_back(&app, &second, &session, &address).await;

    slack.assert_sent_count(1);
    let links = SlackLink::query().get().await?;
    assert_eq!(links.iter().map(|link| link.user_id).collect::<Vec<_>>(), [first.id]);
    type_in(&app, "buy milk").await;
    assert_eq!(tasks().await?[0].user_id, first.id);

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn an_app_whose_tokens_expire_is_refused_and_its_token_given_back(app: Application) -> laravel::Result<()> {
    let user = person("UTC").await?;
    let mut answer = granted("T1", "U1");
    answer["expires_in"] = json!(43200);
    answer["refresh_token"] = json!("xoxe-1");
    let slack = client::fake()
        .with("slack.com/api/oauth.v2.access", answer)
        .with("slack.com/api/auth.revoke", json!({ "ok": true, "revoked": true }))
        .prevent_stray_requests();

    let (session, address) = press_connect(&app, &user).await;
    come_back(&app, &user, &session, &address).await;

    assert_eq!(SlackWorkspace::query().count().await?, 0);
    slack.assert_sent(|request| {
        request.url().ends_with("/auth.revoke") && request.has_header("authorization", "Bearer xoxb-T1-new")
    });

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn the_last_to_leave_a_workspace_gives_its_token_back(app: Application) -> laravel::Result<()> {
    let first = linked("UTC").await?;
    let second = person("UTC").await?;
    let team = SlackWorkspace::query().first().await?.expect("a workspace");
    link_to(&second, &team, "U2").await?;
    let slack = client::fake()
        .with("slack.com/api/auth.revoke", json!({ "ok": true, "revoked": true }))
        .prevent_stray_requests();

    app.delete("/slack").acting_as(&first).await.assert_no_content();
    slack.assert_sent_count(0);
    app.delete("/slack").acting_as(&second).await.assert_no_content();
    slack.assert_sent(|request| request.has_header("authorization", "Bearer xoxb-T1"));
    assert_eq!(SlackWorkspace::query().count().await?, 0);
    app.delete("/slack").acting_as(&second).await.assert_no_content();
    slack.assert_sent_count(1);

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn the_plan_comes_once_a_day_at_the_chosen_time_to_that_person_only(app: Application) -> laravel::Result<()> {
    // 23:00 on Sunday 3 January in New York.
    app.travel_to(at("2027-01-04T04:00:00Z"));
    let user = linked("America/New_York").await?;
    let other = person("America/New_York").await?;
    let monday = date(2027, 1, 4);
    add_task(&user, "Call <!channel>", monday, Some(900)).await?;
    add_task(&user, "Read", monday, None).await?;
    add_task(&user, "On Sunday", date(2027, 1, 3), None).await?;
    let mut done = add_task(&user, "Finished", monday, None).await?;
    update!(done {
        status: TaskStatus::Done,
        done_at: Some(laravel::now().timestamp())
    })
    .await?;
    add_task(&other, "Not yours", monday, None).await?;
    create!(Event {
        user_id: user.id,
        idempotency_key: uuid7(),
        title: "Stand-up",
        starts_at: at("2027-01-04T14:30:00Z"),
        ends_at: at("2027-01-04T15:00:00Z"),
        source: EventSource::Own,
    })
    .await?;
    let slack = client::fake()
        .with("slack.com/api/chat.postMessage", json!({ "ok": true }))
        .prevent_stray_requests();

    app.tick("slack-plan").await?;
    choose_plan_time(&app, &user, json!(1440)).await.assert_unprocessable();
    choose_plan_time(&app, &other, json!(480)).await.assert_unprocessable();
    choose_plan_time(&app, &user, json!(480))
        .await
        .assert_ok()
        .assert_json_path("planMinute", 480);

    app.travel_to(at("2027-01-04T12:59:00Z"));
    app.tick("slack-plan").await?;
    slack.assert_sent_count(0);
    app.travel_to(at("2027-01-04T13:00:10Z"));
    let (first, second) = laravel::task::join!(app.tick("slack-plan"), app.tick("slack-plan"));
    first?;
    second?;
    app.travel(30.minutes());
    app.tick("slack-plan").await?;
    assert_eq!(
        plans(&slack),
        [(
            "U1".to_owned(),
            "Your plan for Monday 4 January\n- Read\n- 09:30 Stand-up\n- 15:00 Call &lt;!channel&gt;".to_owned()
        )]
    );

    // The server was off on Tuesday morning: a plan at night helps nobody, and Wednesday's comes as usual.
    app.travel_to(at("2027-01-06T01:00:00Z"));
    app.tick("slack-plan").await?;
    assert_eq!(plans(&slack).len(), 1);
    app.travel_to(at("2027-01-06T13:00:00Z"));
    app.tick("slack-plan").await?;
    assert_eq!(plans(&slack)[1].1, "Nothing is planned for Wednesday 6 January.");

    choose_plan_time(&app, &user, Value::Null).await.assert_ok();
    app.travel(24.hours());
    app.tick("slack-plan").await?;
    assert_eq!(plans(&slack).len(), 2);

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn a_clock_change_neither_skips_nor_doubles_the_plan(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-03-13T12:00:00Z"));
    let user = linked("America/New_York").await?;
    let slack = client::fake()
        .with("slack.com/api/chat.postMessage", json!({ "ok": true }))
        .prevent_stray_requests();

    // 02:30 does not exist on 14 March, and 01:30 comes twice on 7 November.
    for (from, minute, days) in [
        ("2027-03-13T12:00:00Z", 150, ["Sunday 14 March", "Monday 15 March"]),
        ("2027-11-06T12:00:00Z", 90, ["Sunday 7 November", "Monday 8 November"]),
    ] {
        app.travel_to(at(from));
        choose_plan_time(&app, &user, json!(minute)).await.assert_ok();
        let before = plans(&slack).len();
        for _ in 0..96 {
            app.travel(30.minutes());
            app.tick("slack-plan").await?;
        }
        let texts: Vec<String> = plans(&slack).split_off(before).into_iter().map(|plan| plan.1).collect();
        assert_eq!(texts, days.map(|day| format!("Nothing is planned for {day}.")));
    }

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn a_new_time_zone_neither_skips_nor_doubles_the_plan(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-01-04T00:00:00Z"));
    let user = linked("Asia/Karachi").await?;
    let slack = client::fake()
        .with("slack.com/api/chat.postMessage", json!({ "ok": true }))
        .prevent_stray_requests();
    choose_plan_time(&app, &user, json!(480)).await.assert_ok();
    app.travel_to(at("2027-01-04T03:00:00Z"));
    app.tick("slack-plan").await?;

    // West with today's plan already read, and later back east, where the next morning comes sooner.
    for (zone, hours) in [("America/New_York", 40), ("Asia/Karachi", 24)] {
        let user = User::find_or_fail(user.id).await?;
        app.patch("/settings/account")
            .acting_as(&user)
            .json(json!({ "timezone": zone }))
            .await
            .assert_ok();
        for _ in 0..hours {
            app.travel(1.hours());
            app.tick("slack-plan").await?;
        }
    }

    let texts: Vec<String> = plans(&slack).into_iter().map(|plan| plan.1).collect();
    assert_eq!(
        texts,
        [
            "Nothing is planned for Monday 4 January.",
            "Nothing is planned for Tuesday 5 January.",
            "Nothing is planned for Wednesday 6 January."
        ]
    );

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn withdrawn_access_is_said_and_connecting_again_mends_it(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-01-04T07:00:00Z"));
    let user = linked("UTC").await?;
    let slack = client::fake()
        .with(
            "slack.com/api/chat.postMessage",
            client::sequence()
                .push(429)
                .push(json!({ "ok": false, "error": "token_revoked" }))
                .push(json!({ "ok": true })),
        )
        .with("slack.com/api/oauth.v2.access", granted("T1", "U1"))
        .prevent_stray_requests();
    choose_plan_time(&app, &user, json!(480)).await.assert_ok();

    // Slack is busy: the plan is tried again a little later, and is no reason to connect again.
    app.travel_to(at("2027-01-04T08:00:00Z"));
    app.tick("slack-plan").await?;
    assert_eq!(connection(&app, &user).await["trouble"], false);
    app.travel(3.minutes());
    app.tick("slack-plan").await?;
    assert_eq!(connection(&app, &user).await["trouble"], true);
    app.travel(24.hours());
    app.tick("slack-plan").await?;
    assert_eq!(plans(&slack).len(), 2);

    let (session, address) = press_connect(&app, &user).await;
    come_back(&app, &user, &session, &address).await;
    assert_eq!(
        connection(&app, &user).await,
        json!({ "ready": true, "team": "Acme", "trouble": false, "planMinute": 480 })
    );
    app.travel_to(at("2027-01-06T08:00:00Z"));
    app.tick("slack-plan").await?;
    slack.assert_sent(|request| request.has_header("authorization", "Bearer xoxb-T1-new"));

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn access_that_slack_took_back_is_noticed_without_a_plan(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-01-04T07:00:00Z"));
    let user = linked("UTC").await?;
    let slack = client::fake()
        .with(
            "slack.com/api/auth.test",
            client::sequence()
                .push(json!({ "ok": true }))
                .push(json!({ "ok": false, "error": "account_inactive" })),
        )
        .prevent_stray_requests();

    // Once a day for the workspace, however often the clock ticks.
    app.travel(25.hours());
    app.tick("slack-plan").await?;
    app.travel(1.hours());
    app.tick("slack-plan").await?;
    slack.assert_sent_count(1);
    assert_eq!(connection(&app, &user).await["trouble"], false);

    app.travel(24.hours());
    app.tick("slack-plan").await?;
    slack.assert_sent_count(2);
    assert_eq!(connection(&app, &user).await["trouble"], true);

    Ok(())
}

#[laravel::test(app = slack_app)]
async fn a_token_that_cannot_be_read_stops_nothing_but_the_sending(app: Application) -> laravel::Result<()> {
    let user = linked("UTC").await?;
    // As after APP_KEY was replaced without the old one.
    laravel::db::query!("UPDATE slack_workspaces SET token = 'sealed with a key that is gone'")
        .statement()
        .await?;
    let slack = client::fake().prevent_stray_requests();

    assert_eq!(type_in(&app, "buy milk").await, "Added: buy milk");
    assert_eq!(connection(&app, &user).await["team"], "Acme");
    app.tick("slack-plan").await?;
    assert_eq!(connection(&app, &user).await["trouble"], true);
    app.delete("/slack").acting_as(&user).await.assert_no_content();
    assert_eq!(SlackWorkspace::query().count().await?, 0);
    slack.assert_sent_count(0);

    Ok(())
}

/// Slack on a real socket, for what a fake that answers at once cannot show: calls that are under way together.
/// `before` runs ahead of each answer, which is always `ok`.
fn slack_on_a_socket(before: fn(&str)) -> Application {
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
                reader.read_exact(&mut vec![0; length]).expect("a body");
                before(&first);
                reader
                    .get_mut()
                    .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 11\r\nconnection: close\r\n\r\n{\"ok\":true}")
                    .expect("an answer sent");
            });
        }
    });

    app::testing::configure()
        .with_envs([
            ("SLACK_CLIENT_ID", "client-1"),
            ("SLACK_CLIENT_SECRET", "client-secret"),
            ("SLACK_SIGNING_SECRET", SECRET),
        ])
        // Tests refuse APP_ENV=local, which the variable needs.
        .with_config(move |config, _| {
            config.section_mut::<Integrations>().slack_stand_in_url = url.parse().ok();
        })
        .create()
}

static SENDING: AtomicUsize = AtomicUsize::new(0);
static MOST_AT_ONCE: AtomicUsize = AtomicUsize::new(0);

fn slow_to_send() -> Application {
    slack_on_a_socket(|_| {
        MOST_AT_ONCE.fetch_max(SENDING.fetch_add(1, SeqCst) + 1, SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(300));
        SENDING.fetch_sub(1, SeqCst);
    })
}

#[laravel::test(app = slow_to_send)]
async fn plans_due_together_are_sent_a_few_at_a_time(app: Application) -> laravel::Result<()> {
    app.travel_to(at("2027-01-04T07:00:00Z"));
    let team = workspace("T1").await?;
    for number in 0..10 {
        let user = person("UTC").await?;
        link_to(&user, &team, &format!("U{number}")).await?;
        choose_plan_time(&app, &user, json!(480)).await.assert_ok();
    }

    app.travel_to(at("2027-01-04T08:00:00Z"));
    app.tick("slack-plan").await?;

    assert_eq!(MOST_AT_ONCE.load(SeqCst), 8);

    Ok(())
}

static REVOKING: AtomicBool = AtomicBool::new(false);
static CONNECTED: AtomicBool = AtomicBool::new(false);

fn slow_to_revoke() -> Application {
    slack_on_a_socket(|request| {
        if request.contains("/api/auth.revoke") {
            REVOKING.store(true, SeqCst);
            for _ in 0..500 {
                if CONNECTED.load(SeqCst) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    })
}

#[laravel::test(app = slow_to_revoke)]
async fn who_connects_while_the_token_is_given_back_is_told_to_connect_again(app: Application) -> laravel::Result<()> {
    let ada = linked("UTC").await?;
    let bob = person("UTC").await?;
    // Slack hands out one token for the workspace.
    let grant = Grant {
        team_id: "T1".to_owned(),
        team_name: "Acme".to_owned(),
        bot_user_id: "B1".to_owned(),
        token: "xoxb-T1".to_owned(),
        slack_user_id: "U2".to_owned(),
        rotates: false,
    };

    let (left, connected) = laravel::task::join!(async { app.delete("/slack").acting_as(&ada).await }, async {
        while !REVOKING.load(SeqCst) {
            laravel::task::sleep(10.milliseconds()).await;
        }
        let connected = link::connect(&bob, &grant).await;
        CONNECTED.store(true, SeqCst);
        connected
    });
    left.assert_no_content();
    connected?;

    assert_eq!(connection(&app, &bob).await["trouble"], true);

    Ok(())
}
