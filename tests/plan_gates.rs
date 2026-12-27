//! What a Basic and a Pro person may do on the platform (docs/architecture/billing.md, "Where the plan is asked").

mod common;

use app::agent::providers;
use app::billing::{CreditPack, wallet, wallet::TakenBack};
use app::models::{Connection, Memory, MemoryKind, MemorySource, Plan, User};
use common::{app_of, chat_of, person, rpc};
use laravel::http::{Method, client};
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

const ID: &str = "0198f5a0-0000-7000-8000-000000000000";
const KEY: &str = "sk-ant-of-facedive";

/// Facedive has a key for Anthropic and one for Google, whose models have no known price.
fn platform() -> Application {
    app::testing::configure()
        .with_env("FACEDIVE_MODE", "platform")
        .with_env("FACEDIVE_ANTHROPIC_KEY", KEY)
        .with_env("FACEDIVE_GOOGLE_KEY", "g-of-facedive")
        .create()
}

async fn on_pro(email: &str) -> laravel::Result<User> {
    let mut user = person(email).await?;
    update!(user { plan: Plan::Pro }).await?;

    Ok(user)
}

fn props(response: &TestResponse) -> Value {
    const OPENING: &str = r#"type="application/json">"#;
    let html = response.text();
    let start = html.find(OPENING).expect("an Inertia page") + OPENING.len();
    let end = html[start..].find("</script>").expect("a closed script") + start;

    serde_json::from_str::<Value>(&html[start..end]).expect("page JSON")["props"].take()
}

/// Everything that starts, changes or repeats AI work, connects an app, or brings back a run.
fn parts_of_pro() -> Vec<(Method, String)> {
    vec![
        (Method::POST, "/agent/turns".to_owned()),
        (Method::GET, "/agent/models".to_owned()),
        (Method::PATCH, "/settings/ai".to_owned()),
        (Method::POST, "/week-draft".to_owned()),
        (Method::POST, "/suggestions/accept".to_owned()),
        (Method::POST, format!("/runs/{ID}/again")),
        (Method::POST, "/run-plans".to_owned()),
        (Method::PATCH, format!("/run-plans/{ID}")),
        (Method::POST, format!("/run-plans/{ID}/restore")),
        (Method::POST, format!("/run-plans/{ID}/days/2027-01-04/restore")),
        (Method::POST, format!("/run-plans/{ID}/start")),
        (Method::POST, "/settings/runs/routines".to_owned()),
        (Method::POST, "/memories".to_owned()),
        (Method::PATCH, format!("/memories/{ID}")),
        (Method::POST, "/online".to_owned()),
    ]
}

#[laravel::test(app = platform)]
async fn ai_work_is_refused_on_basic_and_let_through_on_pro(app: Application) -> laravel::Result<()> {
    let basic = person("basic@example.com").await?;
    let pro = on_pro("pro@example.com").await?;
    let _http = client::fake().with("*", json!({ "data": [] }));

    for (method, path) in parts_of_pro() {
        let refused = app
            .request(method.clone(), &path)
            .acting_as(&basic)
            .json(json!({}))
            .await;
        assert_eq!(refused.status().as_u16(), 403, "{method} {path}");
        assert_eq!(refused.json()["code"], "pro_only", "{method} {path}");

        let let_through = app.request(method.clone(), &path).acting_as(&pro).json(json!({})).await;
        assert_ne!(let_through.status().as_u16(), 403, "{method} {path}");
    }

    Ok(())
}

#[laravel::test(app = platform)]
async fn basic_keeps_what_it_had_and_can_remove_it(app: Application) -> laravel::Result<()> {
    let basic = person("basic@example.com").await?;
    let chat = chat_of(&basic).await?;
    let memory = create!(Memory {
        user: &basic,
        kind: MemoryKind::Preference,
        text: "Works from home on Fridays",
        source: MemorySource::Person,
    })
    .await?;
    let (connection, _) = app_of(&basic, "Claude").await?;

    for path in [
        "/agent/chats",
        &format!("/agent/chats/{}", chat.id),
        "/settings/ai",
        "/settings/runs",
        "/settings/memory",
        "/settings/apps",
        "/runs?from=2027-01-04&to=2027-01-10",
        "/suggestions?from=2027-01-04&to=2027-01-10",
    ] {
        let answer = app.get(path).acting_as(&basic).await;
        assert_eq!(answer.status().as_u16(), 200, "{path}");
    }
    for path in [
        format!("/agent/chats/{}", chat.id),
        format!("/memories/{}", memory.id),
        format!("/settings/apps/{}", connection.id),
    ] {
        app.delete(&path).acting_as(&basic).await.assert_successful();
    }

    // Undoing changes, stopping and removing are not refused: an unknown id is simply not found.
    for (method, path) in [
        (Method::POST, format!("/agent/changes/{ID}/undo")),
        (Method::POST, format!("/agent/turns/{ID}/undo")),
        (Method::POST, format!("/agent/turns/{ID}/stop")),
        (Method::POST, format!("/runs/{ID}/stop")),
        (Method::DELETE, format!("/run-plans/{ID}")),
        (Method::DELETE, format!("/settings/runs/routines/{ID}")),
    ] {
        let answer = app.request(method, &path).acting_as(&basic).json(json!({})).await;
        assert_eq!(answer.status().as_u16(), 404, "{path}");
    }

    let shared = props(&app.get("/calendar").acting_as(&basic).await);
    assert_eq!(shared["agent"], Value::Null);
    assert!(
        shared["runs"].is_object() && shared["connections"].is_object(),
        "{shared}"
    );

    Ok(())
}

#[laravel::test(app = platform)]
async fn basic_can_turn_learning_off_but_not_on(app: Application) -> laravel::Result<()> {
    let basic = person("basic@example.com").await?;
    let switch = async |body: Value| {
        app.patch("/settings/memory")
            .acting_as(&basic)
            .json(body)
            .await
            .status()
            .as_u16()
    };

    assert_eq!(switch(json!({ "learns": false })).await, 200);
    assert_eq!(switch(json!({ "learns": true })).await, 403);
    assert_eq!(switch(json!({ "learns": false, "uses": true })).await, 403);
    assert!(!User::find_or_fail(basic.id).await?.learns);

    Ok(())
}

#[laravel::test(app = platform)]
async fn an_app_hears_that_pro_is_needed_and_stays_connected(app: Application) -> laravel::Result<()> {
    let mut owner = person("owner@example.com").await?;
    let (connection, token) = app_of(&owner, "Claude").await?;
    let list = async || {
        rpc(
            &app,
            &token,
            "tools/call",
            json!({ "name": "find_tasks", "arguments": {} }),
        )
        .await
    };

    let refused = list().await;
    refused.assert_ok();
    assert!(refused.json()["result"].is_null(), "{}", refused.text());
    let message = refused.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(message.contains("Pro"), "{message}");
    assert!(
        Connection::live_of(&owner)
            .await?
            .iter()
            .any(|live| live.id == connection.id)
    );

    update!(owner { plan: Plan::Pro }).await?;
    assert!(list().await.json()["result"].is_object());

    Ok(())
}

#[laravel::test(app = platform)]
async fn connecting_an_app_on_basic_ends_on_a_page_that_names_pro(app: Application) -> laravel::Result<()> {
    let basic = person("basic@example.com").await?;

    let shown = app.get("/oauth/authorize?client_id=x").acting_as(&basic).await;
    let decided = app
        .post("/oauth/authorize")
        .acting_as(&basic)
        .json(json!({ "request": "x", "allow": true }))
        .await;

    for answer in [shown, decided] {
        answer.assert_forbidden();
        assert_eq!(props(&answer)["code"], "pro_only");
    }

    Ok(())
}

#[laravel::test(app = platform)]
async fn nobody_enters_a_key_on_the_platform(app: Application) -> laravel::Result<()> {
    for user in [person("basic@example.com").await?, on_pro("pro@example.com").await?] {
        let path = "/settings/ai/keys/anthropic";
        app.put(path)
            .acting_as(&user)
            .json(json!({ "key": "sk-ant-mine" }))
            .await
            .assert_not_found();
        app.delete(path).acting_as(&user).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test(app = platform)]
async fn only_models_with_a_known_price_at_a_provider_with_a_key_are_offered(app: Application) -> laravel::Result<()> {
    let pro = on_pro("pro@example.com").await?;
    let http = client::fake()
        .with(
            "api.anthropic.com/v1/models*",
            json!({ "data": [
                { "id": "claude-opus-5-6", "display_name": "Claude Opus 5.6", "created_at": "2026-09-01T00:00:00Z" },
                { "id": "claude-new-9", "display_name": "Claude New 9", "created_at": "2026-12-01T00:00:00Z" },
            ] }),
        )
        .with("*", 500);

    let listed = app.get("/agent/models").acting_as(&pro).await;
    listed.assert_ok();
    let offered = listed.json();
    assert_eq!(offered["failed"], json!([]));
    assert_eq!(offered["models"].as_array().map(Vec::len), Some(1), "{offered}");
    assert_eq!(offered["models"][0]["id"], "claude-opus-5-6");
    http.assert_sent(|request| request.has_header("x-api-key", KEY));

    for (provider, id) in [
        ("anthropic", "claude-new-9"),
        ("google", "gemini-4-hydrogen"),
        ("openai", "gpt-6-luna"),
    ] {
        app.patch("/settings/ai")
            .acting_as(&pro)
            .json(json!({ "provider": provider, "id": id }))
            .await
            .assert_unprocessable();
        app.post("/agent/turns")
            .acting_as(&pro)
            .json(json!({ "key": uuid7(), "message": "Hi", "model": { "provider": provider, "id": id } }))
            .await
            .assert_conflict();
        app.post("/run-plans")
            .acting_as(&pro)
            .json(json!({
                "key": uuid7(), "title": "Digest", "instructions": "Write it", "power": "claude", "model": id,
                "firstOn": "2027-01-04", "startMinute": 540, "repeats": "daily",
            }))
            .await
            .assert_unprocessable();
    }

    // Without a choice of their own, the person starts with a model that is offered.
    let shared = props(&app.get("/calendar").acting_as(&pro).await);
    assert_eq!(shared["agent"]["ready"], true);
    assert_eq!(shared["agent"]["model"]["id"], "claude-opus-5-6");
    let settings = app.get("/settings/ai").acting_as(&pro).await;
    assert!(!settings.text().contains(KEY));
    assert_eq!(
        props(&settings)["ai"]["providers"],
        json!([{ "id": "anthropic", "connected": true, "lastFour": null }])
    );

    Ok(())
}

fn self_host_with_platform_keys() -> Application {
    app::testing::configure()
        .with_env("FACEDIVE_MODE", "self-host")
        .with_env("FACEDIVE_ANTHROPIC_KEY", KEY)
        .create()
}

#[laravel::test(app = self_host_with_platform_keys)]
async fn self_host_never_uses_facedives_keys(_app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;

    assert!(providers::connected(&owner).await?.is_empty());

    Ok(())
}

#[laravel::test(app = platform)]
async fn each_bought_pack_says_how_much_of_it_was_taken_back(app: Application) -> laravel::Result<()> {
    let user = on_pro("pro@example.com").await?;
    for payment in ["pi_1", "pi_2"] {
        wallet::add_credits(user.id, CreditPack::Ten, payment).await?;
    }
    wallet::match_money_back(user.id, "pi_1", TakenBack::Refund, "re_1", 4_000_000).await?;

    let page = app.get("/settings/plan").acting_as(&user).await;

    let mut taken: Vec<_> = props(&page)["planSettings"]["purchases"]
        .as_array()
        .expect("the purchases")
        .iter()
        .map(|bought| bought["refundedMicros"].as_i64())
        .collect();
    taken.sort_unstable();
    assert_eq!(taken, [Some(0), Some(4_000_000)]);

    Ok(())
}
