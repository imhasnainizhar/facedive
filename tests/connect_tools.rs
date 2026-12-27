use app::connect::grants;
use app::models::{
    AiChange, ChangeState, ConnectCall, ConnectToken, Connection, Event, EventSource, Task, TaskStatus, TokenKind, User,
};
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, DatabaseManager, values};
use laravel::model::create;
use laravel::str::uuid7;
use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

mod common;

use common::person;

const MODERN: &str = "2026-07-28";

/// An app the person allowed, and the bearer token it holds, made through the models as the contract says: the token
/// is stored only as the SHA-256 of its text.
async fn app_of(owner: &User, name: &str) -> laravel::Result<(Connection, String)> {
    let connection = create!(Connection {
        user: owner,
        client_id: "https://claude.ai/oauth/client.json",
        name,
        redirect_host: "claude.ai",
        scope: "planner",
    })
    .await?;
    let token = format!("token-{}", connection.id);
    create!(ConnectToken {
        connection_id: connection.id,
        kind: TokenKind::Access,
        token_hash: hex::encode(Sha256::digest(&token)),
        expires_at: laravel::now().timestamp() + 1.hour(),
    })
    .await?;

    Ok((connection, token))
}

/// A request of the older era: a bare JSON-RPC message.
fn rpc(app: &Application, token: &str, method: &str, params: Value) -> laravel::testing::TestRequest {
    app.post("/mcp")
        .token(token)
        .header("accept", "application/json, text/event-stream")
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
}

/// A request of 2026-07-28: version and method in the headers, version in `_meta`.
fn modern(app: &Application, token: &str, method: &str, params: Value) -> laravel::testing::TestRequest {
    let mut params = params;
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": { "name": "Test", "version": "1" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });

    app.post("/mcp")
        .token(token)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", MODERN)
        .header("mcp-method", method)
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
}

/// What a tool answered: its text read as JSON, and whether it was a refusal.
async fn tool(app: &Application, token: &str, name: &str, arguments: Value) -> (Value, bool) {
    let response = rpc(
        app,
        token,
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
    )
    .await;
    response.assert_successful();

    let result = response.json()["result"].clone();
    let text = result["content"][0]["text"].as_str().expect("a text answer").to_owned();
    let refused = result["isError"]
        .as_bool()
        .expect("isError says whether it was refused");

    (serde_json::from_str(&text).unwrap_or(Value::String(text)), refused)
}

async fn tasks_of(user: &User) -> laravel::Result<u64> {
    Task::query().filter(Task::user_id.eq(user.id)).count().await
}

async fn events_of(user: &User) -> laravel::Result<u64> {
    Event::query().filter(Event::user_id.eq(user.id)).count().await
}

async fn waiting_for(user: &User) -> laravel::Result<u64> {
    AiChange::query()
        .filter(AiChange::user_id.eq(user.id) & AiChange::state.eq(ChangeState::Asked))
        .count()
        .await
}

#[laravel::test]
async fn no_token_or_an_ended_connection_gets_nothing(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (connection, token) = app_of(&owner, "Claude").await?;

    let list = |token: Option<&str>| {
        let request = app
            .post("/mcp")
            .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));

        match token {
            Some(token) => request.token(token),
            None => request,
        }
    };

    let without = list(None).await;
    without.assert_unauthorized();
    assert_eq!(
        without.header("www-authenticate"),
        Some(
            format!(
                "Bearer resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp\", scope=\"planner\"",
                laravel::config().app.url
            )
            .as_str()
        )
    );
    list(Some("not-a-token")).await.assert_unauthorized();

    // The same token works until the person disconnects the app, and then it is refused from the next request on.
    let before = list(Some(&token)).await;
    before.assert_successful();
    assert_eq!(before.json()["result"]["tools"].as_array().map(Vec::len), Some(10));

    grants::end(&owner, &connection.id.to_string()).await?;
    let after = list(Some(&token)).await;
    after.assert_unauthorized();
    assert!(!after.text().contains("add_task"), "{}", after.text());

    Ok(())
}

#[laravel::test]
async fn one_persons_app_never_sees_or_changes_another_persons_items(app: Application) -> laravel::Result<()> {
    let (ada, grace) = (person("ada@example.com").await?, person("grace@example.com").await?);
    let (_, ada_token) = app_of(&ada, "Claude").await?;
    let secret = create!(Task {
        user: &grace,
        title: "Grace's secret",
        status: TaskStatus::Todo,
        due_on: Some(date(2026, 12, 29)),
    })
    .await?;
    let meeting = create!(Event {
        user: &grace,
        idempotency_key: uuid7(),
        title: "Grace's meeting",
        starts_at: "2026-12-29T10:00:00Z".parse::<Timestamp>()?,
        ends_at: "2026-12-29T11:00:00Z".parse::<Timestamp>()?,
        source: EventSource::Own,
    })
    .await?;

    // Ada's app does see what is Ada's, so the empty answers below are about Grace's items and not about a broken tool.
    tool(
        &app,
        &ada_token,
        "add_task",
        json!({ "title": "Ada's own", "date": "2026-12-29" }),
    )
    .await;
    let (schedule, _) = tool(
        &app,
        &ada_token,
        "get_schedule",
        json!({ "from": "2026-12-28", "to": "2026-12-30" }),
    )
    .await;
    assert_eq!(schedule["tasks"].as_array().map(Vec::len), Some(1), "{schedule}");
    assert_eq!(schedule["events"], json!([]), "{schedule}");

    let (found, _) = tool(&app, &ada_token, "find_tasks", json!({ "words": "secret" })).await;
    assert_eq!(found["tasks"], json!([]), "{found}");

    for (name, arguments) in [
        ("edit_task", json!({ "id": secret.id, "title": "Taken over" })),
        ("edit_event", json!({ "id": meeting.id, "title": "Taken over" })),
        (
            "ask_to_delete",
            json!({ "items": [{ "kind": "task", "id": secret.id }] }),
        ),
    ] {
        let (answer, refused) = tool(&app, &ada_token, name, arguments).await;
        assert!(refused, "{name} must be refused for another person's item: {answer}");
    }

    assert_eq!(
        Task::find(secret.id).await?.expect("still there").title,
        "Grace's secret"
    );
    assert_eq!(
        Event::find(meeting.id).await?.expect("still there").title,
        "Grace's meeting"
    );
    assert_eq!(waiting_for(&grace).await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_same_call_again_makes_no_second_item_until_ten_minutes_have_passed(
    app: Application,
) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (connection, token) = app_of(&owner, "Claude").await?;
    let task = json!({ "title": "Call the bank", "date": "2026-12-29", "start": "09:00" });
    // The same call with its fields in another order is the same call.
    let reordered = json!({ "start": "09:00", "date": "2026-12-29", "title": "Call the bank" });
    let event = json!({ "title": "Review", "date": "2026-12-29", "start": "10:00", "end": "11:00" });

    let (first, _) = tool(&app, &token, "add_task", task.clone()).await;
    let (again, refused) = tool(&app, &token, "add_task", reordered.clone()).await;
    assert!(!refused, "{again}");
    assert_eq!(again["id"], first["id"], "{again}");
    assert_eq!(again["repeated"], json!(true), "{again}");
    assert_eq!(tasks_of(&owner).await?, 1);

    let (event_first, _) = tool(&app, &token, "add_event", event.clone()).await;
    let (event_again, _) = tool(&app, &token, "add_event", event.clone()).await;
    assert_eq!(event_again["id"], event_first["id"], "{event_again}");
    assert_eq!(events_of(&owner).await?, 1);

    // A long call is still one call: the key is a hash, whatever the length.
    let long = json!({ "title": "Write the report", "notes": "x".repeat(5_000) });
    let (long_first, refused) = tool(&app, &token, "add_task", long.clone()).await;
    assert!(!refused, "{long_first}");
    let (long_again, _) = tool(&app, &token, "add_task", long).await;
    assert_eq!(long_again["id"], long_first["id"], "{long_again}");
    assert_eq!(tasks_of(&owner).await?, 2);

    // Another title is another call.
    tool(
        &app,
        &token,
        "add_task",
        json!({ "title": "Call the bank again", "date": "2026-12-29" }),
    )
    .await;
    assert_eq!(tasks_of(&owner).await?, 3);

    // A row that is older than ten minutes does not block a new item.
    ConnectCall::query()
        .filter(ConnectCall::connection_id.eq(connection.id))
        .update_values(values! { created_at: laravel::now().timestamp() - 11.minutes() })
        .await?;
    let (later, refused) = tool(&app, &token, "add_task", task).await;
    assert!(!refused, "{later}");
    assert_ne!(later["id"], first["id"], "{later}");
    assert_eq!(tasks_of(&owner).await?, 4);

    Ok(())
}

fn own_database() -> String {
    format!("facedive_connect_tools_{}", std::process::id())
}

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!("{}/{database}", base.rsplit_once('/').expect("a database URL").0)
}

fn overlapping() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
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

/// The shared test database runs a whole test on one connection, where two calls cannot overlap, so this test gets a
/// database of its own.
#[laravel::test(app = overlapping)]
async fn two_calls_at_once_make_one_item(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        let owner = person("owner@example.com").await?;
        let (_, token) = app_of(&owner, "Claude").await?;
        let arguments = json!({ "title": "Call the bank", "date": "2026-12-29" });

        let (one, two) = task::join!(
            tool(&app, &token, "add_task", arguments.clone()),
            tool(&app, &token, "add_task", arguments.clone())
        );

        Ok::<_, laravel::Error>((one, two, tasks_of(&owner).await?, ConnectCall::query().count().await?))
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    let ((one, one_refused), (two, two_refused), tasks, calls) = outcome?;
    assert!(!one_refused && !two_refused, "{one} / {two}");
    assert_eq!(one["id"], two["id"], "both answers name the one item: {one} / {two}");
    assert_eq!((tasks, calls), (1, 1));

    Ok(())
}

#[laravel::test]
async fn asking_to_delete_deletes_nothing_and_says_where_the_person_answers(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;

    let (task, _) = tool(&app, &token, "add_task", json!({ "title": "Old report" })).await;
    let (event, _) = tool(
        &app,
        &token,
        "add_event",
        json!({ "title": "Old meeting", "date": "2026-12-29", "start": "10:00", "end": "11:00" }),
    )
    .await;
    let items = json!({ "items": [{ "kind": "task", "id": task["id"] }, { "kind": "event", "id": event["id"] }] });

    let (answer, refused) = tool(&app, &token, "ask_to_delete", items.clone()).await;
    assert!(!refused, "{answer}");
    let said = answer["result"].as_str().expect("a sentence");
    assert!(said.contains("Nothing is deleted"), "{said}");
    assert!(said.contains("yes inside Facedive"), "{said}");
    assert!(
        said.contains(&format!("{}/settings/apps", laravel::config().app.url)),
        "{said}"
    );

    assert_eq!(
        Task::query()
            .filter(Task::user_id.eq(owner.id) & Task::deleted_at.is_null())
            .count()
            .await?,
        1
    );
    assert_eq!(
        Event::query()
            .filter(Event::user_id.eq(owner.id) & Event::deleted_at.is_null())
            .count()
            .await?,
        1
    );
    assert_eq!(waiting_for(&owner).await?, 2);

    // Asking again does not pile a second question on the first.
    tool(&app, &token, "ask_to_delete", items).await;
    assert_eq!(waiting_for(&owner).await?, 2);

    Ok(())
}

#[laravel::test]
async fn the_modern_handshake_and_a_call_after_it(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;

    let found = modern(&app, &token, "server/discover", json!({})).await;
    found.assert_successful();
    let result = &found.json()["result"];
    assert_eq!(result["supportedVersions"], json!([MODERN]));
    assert_eq!(result["resultType"], json!("complete"));

    let call = |arguments: Value| json!({ "name": "add_task", "arguments": arguments });
    let added = modern(&app, &token, "tools/call", call(json!({ "title": "From the new era" })))
        .header("mcp-name", "add_task")
        .await;
    added.assert_successful();
    assert_eq!(added.json()["result"]["isError"], json!(false), "{}", added.text());
    assert_eq!(tasks_of(&owner).await?, 1);

    // Headers that say something other than the body are refused, and nothing runs.
    let mismatch = modern(&app, &token, "tools/call", call(json!({ "title": "Never added" })))
        .header("mcp-name", "edit_task")
        .await;
    mismatch.assert_bad_request();
    assert_eq!(mismatch.json()["error"]["code"], json!(-32020), "{}", mismatch.text());
    assert_eq!(tasks_of(&owner).await?, 1);

    Ok(())
}

#[laravel::test]
async fn the_older_handshake_and_a_call_after_it(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;

    let started = rpc(
        &app,
        &token,
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "Test", "version": "1" },
        }),
    )
    .await;
    started.assert_successful();
    assert_eq!(started.json()["result"]["protocolVersion"], json!("2025-06-18"));
    assert!(
        started.json()["result"]["capabilities"]["tools"].is_object(),
        "{}",
        started.text()
    );
    assert_eq!(started.header("mcp-session-id"), None);

    app.post("/mcp")
        .token(&token)
        .json(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await
        .assert_accepted();

    let listed = rpc(&app, &token, "tools/list", json!({})).await;
    let tools = listed.json()["result"]["tools"].as_array().cloned().expect("tools");
    let names: Vec<&str> = tools.iter().filter_map(|tool| tool["name"].as_str()).collect();
    assert_eq!(
        names,
        [
            "get_schedule",
            "find_tasks",
            "add_task",
            "edit_task",
            "add_event",
            "edit_event",
            "ask_to_delete",
            "take_due_work",
            "finish_work",
            "report_schedules"
        ]
    );
    for tool in &tools {
        assert!(
            tool["title"].is_string() && tool["inputSchema"]["type"] == "object",
            "{tool}"
        );
        for hint in ["readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint"] {
            assert!(tool["annotations"][hint].is_boolean(), "{} has no {hint}", tool["name"]);
        }
        assert_eq!(tool["annotations"]["openWorldHint"], json!(false));
    }

    let (added, refused) = tool(
        &app,
        &token,
        "add_event",
        json!({ "title": "From the old era", "date": "2026-12-29", "start": "10:00", "end": "11:00" }),
    )
    .await;
    assert!(!refused, "{added}");
    assert_eq!(events_of(&owner).await?, 1);

    let unknown = rpc(&app, &token, "no/such/method", json!({})).await;
    assert_eq!(unknown.json()["error"]["code"], json!(-32601), "{}", unknown.text());
    let broken = app.post("/mcp").token(&token).body("{ not json").await;
    broken.assert_bad_request();
    assert_eq!(broken.json()["error"]["code"], json!(-32700), "{}", broken.text());

    app.get("/mcp").token(&token).await.assert_status(405);
    app.delete("/mcp").token(&token).await.assert_status(405);

    Ok(())
}

#[laravel::test]
async fn a_page_of_another_site_cannot_call_the_server(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    let add = |origin: &str| {
        rpc(
            &app,
            &token,
            "tools/call",
            json!({ "name": "add_task", "arguments": { "title": "From a page" } }),
        )
        .header("origin", origin)
    };

    let foreign: TestResponse = add("https://evil.example").await;
    foreign.assert_forbidden();
    assert_eq!(tasks_of(&owner).await?, 0);

    add("https://claude.ai").await.assert_successful();
    assert_eq!(tasks_of(&owner).await?, 1);

    Ok(())
}
