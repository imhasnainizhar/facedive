use app::agent::actions::{self, AddTask, ItemRef, Source};
use app::agent::changes;
use app::connect;
use app::models::{AiChange, ChangeAction, ChangeState, ConnectToken, Connection, ItemKind, Task, TokenKind, User};
use laravel::db;
use laravel::model::create;
use laravel::str::{Uuid, uuid7};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;

mod common;

use common::{agent_for, id_of, person};

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

async fn connection_of(owner: &User) -> laravel::Result<Connection> {
    create!(Connection {
        user: owner,
        client_id: "https://claude.ai/oauth/client.json",
        name: "Claude",
        redirect_host: "claude.ai",
        scope: "planner",
    })
    .await
}

async fn token_of(connection: &Connection, token_hash: &str) -> laravel::Result<ConnectToken> {
    create!(ConnectToken {
        connection_id: connection.id,
        kind: TokenKind::Access,
        token_hash,
        expires_at: laravel::now().timestamp() + 1.hour(),
    })
    .await
}

#[laravel::test]
async fn the_database_refuses_a_change_with_two_sources_or_none(_app: Application) -> laravel::Result<()> {
    let (owner, agent) = agent_for("owner@example.com").await?;
    let connection = connection_of(&owner).await?;

    let change = |position: i32, turn: bool, connection_id: Option<Uuid>| {
        create!(AiChange {
            user_id: owner.id,
            turn_id: turn.then_some(agent.turn_id),
            connection_id,
            position,
            action: ChangeAction::Add,
            item_kind: ItemKind::Task,
            item_id: uuid7(),
            title: "Call the bank",
            detail: "Tue 29 Dec",
            before: None::<serde_json::Value>,
            after: Some(json!({ "title": "Call the bank" })),
            state: ChangeState::Applied,
        })
    };

    // Either source alone is fine, so the refusals below are about the count of sources.
    change(1, true, None).await?;
    change(1, false, Some(connection.id)).await?;

    let both = change(2, true, Some(connection.id))
        .await
        .expect_err("a change must not belong to a turn and a connection");
    let neither = change(2, false, None)
        .await
        .expect_err("a change must belong to a turn or a connection");

    assert!(db::is_check_violation(&both), "{both}");
    assert!(db::is_check_violation(&neither), "{neither}");

    Ok(())
}

#[laravel::test]
async fn the_database_refuses_a_token_hash_stored_twice(_app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let connection = connection_of(&owner).await?;

    token_of(&connection, "hash-one").await?;
    token_of(&connection, "hash-two").await?;

    let again = token_of(&connection_of(&owner).await?, "hash-one")
        .await
        .expect_err("two tokens must not share a hash");

    assert!(db::is_unique_violation(&again), "{again}");

    Ok(())
}

#[laravel::test]
async fn an_apps_change_is_undone_and_answered_by_its_own_person_only(_app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let stranger = person("stranger@example.com").await?;
    let source = Source::Connection(connection_of(&owner).await?.id);

    let added = actions::add_task(
        &owner,
        source,
        AddTask {
            title: "Call the bank".into(),
            date: Some("2026-12-29".into()),
            start: None,
            minutes: None,
            tag: None,
        },
    )
    .await?;
    let task_id = id_of(&added.reply);
    let asked = actions::ask_to_delete(
        &owner,
        source,
        &[ItemRef {
            kind: ItemKind::Task,
            id: task_id.clone(),
        }],
    )
    .await?;
    assert_eq!(asked["asked"][0]["id"], task_id);

    let made = AiChange::query()
        .filter(AiChange::user_id.eq(owner.id))
        .order_by(AiChange::position.asc())
        .get()
        .await?;
    assert_eq!(
        made.iter()
            .map(|change| (change.position, change.turn_id.is_none()))
            .collect::<Vec<_>>(),
        [(1, true), (2, true)]
    );
    let (add, ask) = (made[0].id.to_string(), made[1].id.to_string());

    for refused in [
        changes::undo(&stranger, &add).await.map(drop),
        changes::answer(&stranger, &ask, true).await.map(drop),
    ] {
        assert_eq!(
            refused.expect_err("another person's change").status(),
            StatusCode::NOT_FOUND
        );
    }
    assert!(
        Task::find_live(&owner, &task_id).await.is_ok(),
        "the task must still be there"
    );

    let waiting = |user: &User| {
        let user = user.clone();
        async move {
            connect::shared(&user)
                .await
                .map(|state| state.map(|state| state.waiting))
        }
    };
    assert_eq!(waiting(&owner).await?, Some(1));
    assert_eq!(waiting(&stranger).await?, Some(0));

    changes::answer(&owner, &ask, true).await?;
    assert_eq!(waiting(&owner).await?, Some(0));
    assert_eq!(
        Task::find_live(&owner, &task_id).await.expect_err("deleted").status(),
        StatusCode::NOT_FOUND
    );

    Ok(())
}

#[laravel::test]
async fn apps_reach_the_connector_without_a_session_or_csrf_token(app: Application) -> laravel::Result<()> {
    // An app has no session cookie: a request from another site must reach the handler, which asks for what is missing.
    for (path, status) in [("/oauth/token", 400), ("/oauth/register", 400), ("/mcp", 401)] {
        app.post(path)
            .header("sec-fetch-site", "cross-site")
            .await
            .assert_status(status);
    }
    // The consent page is a page of ours: the same request is refused before it reaches anything.
    app.post("/oauth/authorize")
        .header("sec-fetch-site", "cross-site")
        .await
        .assert_status(403);

    Ok(())
}

#[laravel::test(app = platform)]
async fn connector_addresses_answer_404_on_the_platform(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;

    for path in [
        "/.well-known/oauth-authorization-server",
        "/mcp",
        "/oauth/authorize",
        "/settings/apps",
    ] {
        app.get(path).acting_as(&owner).await.assert_not_found();
    }
    for path in ["/oauth/token", "/oauth/register", "/mcp"] {
        app.post(path).await.assert_not_found();
    }

    Ok(())
}
