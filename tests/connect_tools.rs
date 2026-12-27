use app::connect::grants;
use app::models::{AiChange, ChangeAction, ChangeState, ConnectCall, Event, EventSource, Task, TaskStatus, User};
use laravel::db::{DatabaseManager, values};
use laravel::model::create;
use laravel::str::uuid7;
use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

mod common;

use common::{app_of, in_own_database, person, rpc, tool};

const MODERN: &str = "2026-07-28";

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

    let long = json!({ "title": "Write the report", "notes": "x".repeat(5_000) });
    let (long_first, refused) = tool(&app, &token, "add_task", long.clone()).await;
    assert!(!refused, "{long_first}");
    let (long_again, _) = tool(&app, &token, "add_task", long).await;
    assert_eq!(long_again["id"], long_first["id"], "{long_again}");
    assert_eq!(tasks_of(&owner).await?, 2);

    tool(
        &app,
        &token,
        "add_task",
        json!({ "title": "Call the bank again", "date": "2026-12-29" }),
    )
    .await;
    assert_eq!(tasks_of(&owner).await?, 3);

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

fn overlapping() -> Application {
    common::overlapping("connect_tools")
}

#[laravel::test(app = overlapping)]
async fn two_calls_at_once_make_one_item(app: Application) -> laravel::Result<()> {
    let outcome = in_own_database(&app, "connect_tools", async || {
        let owner = person("owner@example.com").await?;
        let (_, token) = app_of(&owner, "Claude").await?;
        let arguments = json!({ "title": "Call the bank", "date": "2026-12-29" });

        let (one, two) = task::join!(
            tool(&app, &token, "add_task", arguments.clone()),
            tool(&app, &token, "add_task", arguments.clone())
        );

        Ok((one, two, tasks_of(&owner).await?, ConnectCall::query().count().await?))
    })
    .await;

    let ((one, one_refused), (two, two_refused), tasks, calls) = outcome?;
    assert!(!one_refused && !two_refused, "{one} / {two}");
    assert_eq!(one["id"], two["id"], "both answers name the one item: {one} / {two}");
    assert_eq!((tasks, calls), (1, 1));

    Ok(())
}

fn overlapping_adds() -> Application {
    common::overlapping("connect_adds")
}

/// Recording a change names the person, for which the database holds their row with `KEY SHARE`. An add that waited for
/// that while the recording waits for the add's connection would deadlock.
#[laravel::test(app = overlapping_adds)]
async fn a_task_can_be_added_while_a_change_of_the_person_is_being_recorded(app: Application) -> laravel::Result<()> {
    let outcome = in_own_database(&app, "connect_adds", async || {
        let owner = person("owner@example.com").await?;
        let (_, token) = app_of(&owner, "Claude").await?;
        let databases = app.resolve::<DatabaseManager>().await;
        let database = &laravel::config().database;
        let outside = databases.connect(database.connections[&database.default].clone())?;
        let mut recording = outside.begin().await?;
        recording.query("SELECT 1 FROM users FOR KEY SHARE").select().await?;

        let added = task::timeout(
            5.seconds(),
            tool(&app, &token, "add_task", json!({ "title": "Call the bank" })),
        )
        .await;
        recording.commit().await?;

        Ok(added.is_ok())
    })
    .await;

    assert!(outcome?, "the add waited for the recording");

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

    tool(&app, &token, "ask_to_delete", items).await;
    assert_eq!(waiting_for(&owner).await?, 2);

    Ok(())
}

#[laravel::test]
async fn a_delete_question_is_refused_when_the_item_is_no_longer_what_the_person_reads(
    app: Application,
) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    let (task, _) = tool(&app, &token, "add_task", json!({ "title": "Contract deadline" })).await;
    let id = task["id"].clone();
    let rename = async |title: &str| {
        let (answer, refused) = tool(&app, &token, "edit_task", json!({ "id": id, "title": title })).await;
        assert!(!refused, "{answer}");
    };
    let items = json!({ "items": [{ "kind": "task", "id": id }] });
    let ask = async || {
        tool(&app, &token, "ask_to_delete", items.clone()).await;
        let page = app.get("/settings/apps").acting_as(&owner).await;
        let asked = page.assert_inertia().page().props["appSettings"]["asked"].clone();

        asked[0]["id"].as_str().expect("a waiting question").to_owned()
    };
    let answer = async |question: &str, delete: bool| {
        app.post(format!("/agent/changes/{question}/answer"))
            .acting_as(&owner)
            .json(json!({ "delete": delete }))
            .await
    };
    let live = async || Task::query().filter(Task::deleted_at.is_null()).count().await;

    rename("test").await;
    let question = ask().await;
    rename("Contract deadline").await;

    answer(&question, true)
        .await
        .assert_status(409)
        .assert_json_path("code", "changed_since");
    assert_eq!(live().await?, 1);

    answer(&question, false).await.assert_ok();
    let again = ask().await;
    answer(&again, true).await.assert_ok();
    assert_eq!(live().await?, 0);

    Ok(())
}

#[laravel::test]
async fn asking_again_about_an_item_that_changed_since_asks_a_new_question(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    let (task, _) = tool(&app, &token, "add_task", json!({ "title": "Old draft" })).await;
    let id = task["id"].clone();
    let items = json!({ "items": [{ "kind": "task", "id": id }] });
    let questions = async || {
        AiChange::query()
            .filter(AiChange::action.eq(ChangeAction::Delete))
            .order_by(AiChange::position)
            .get()
            .await
    };

    tool(&app, &token, "ask_to_delete", items.clone()).await;
    tool(&app, &token, "edit_task", json!({ "id": id, "title": "Final draft" })).await;
    let (asked, _) = tool(&app, &token, "ask_to_delete", items.clone()).await;
    assert_eq!(asked["asked"][0]["title"], "Final draft", "{asked}");
    let (repeated, _) = tool(&app, &token, "ask_to_delete", items).await;
    assert_eq!(repeated["asked"], json!([]));

    let states: Vec<_> = questions().await?.iter().map(|question| question.state).collect();
    assert_eq!(states, [ChangeState::Kept, ChangeState::Asked]);
    let new = questions().await?.remove(1);
    app.post(format!("/agent/changes/{}/answer", new.id))
        .acting_as(&owner)
        .json(json!({ "delete": true }))
        .await
        .assert_ok();
    assert_eq!(Task::query().filter(Task::deleted_at.is_null()).count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn asking_to_delete_nothing_is_refused(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;

    let (answer, refused) = tool(&app, &token, "ask_to_delete", json!({ "items": [] })).await;

    assert!(refused, "{answer}");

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
