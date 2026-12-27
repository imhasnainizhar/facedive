//! Fixtures the agent and connector tests share. Each test file takes the ones it uses, so the rest look unused to it.
#![allow(dead_code)]

use app::agent::tools::PlannerAgent;
use app::models::{AiChat, AiTurn, ConnectToken, Connection, Provider, TokenKind, User};
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, DatabaseManager};
use laravel::model::create;
use laravel::str::uuid7;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub async fn person(email: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email,
        password: "a-long-password",
        timezone: "UTC"
    })
    .await
}

pub async fn chat_of(owner: &User) -> laravel::Result<AiChat> {
    create!(AiChat {
        user: owner,
        title: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        model_name: "Claude Sonnet 5.5",
    })
    .await
}

/// A person with a chat and a turn, and the agent that works in that turn.
pub async fn agent_for(email: &str) -> laravel::Result<(User, PlannerAgent)> {
    let user = person(email).await?;
    let chat = chat_of(&user).await?;
    let turn = create!(AiTurn {
        chat_id: chat.id,
        user_id: user.id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
    })
    .await?;

    let agent = PlannerAgent {
        user_id: user.id,
        turn_id: turn.id,
    };

    Ok((user, agent))
}

pub fn id_of(result: &serde_json::Value) -> String {
    result["id"].as_str().expect("the result names the id").to_owned()
}

/// An app the person allowed, and the bearer token it holds, made through the models as the contract says: the token
/// is stored only as the SHA-256 of its text.
pub async fn app_of(owner: &User, name: &str) -> laravel::Result<(Connection, String)> {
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
        // Longer than a real one, so that a test may let hours pass.
        expires_at: "2028-01-01T00:00:00Z".parse::<Timestamp>()?,
    })
    .await?;

    Ok((connection, token))
}

/// A request of the older era: a bare JSON-RPC message.
pub fn rpc(app: &Application, token: &str, method: &str, params: Value) -> TestRequest {
    app.post("/mcp")
        .token(token)
        .header("accept", "application/json, text/event-stream")
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
}

/// What a tool answered: its text read as JSON, and whether it was a refusal.
pub async fn tool(app: &Application, token: &str, name: &str, arguments: Value) -> (Value, bool) {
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

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!("{}/{database}", base.rsplit_once('/').expect("a database URL").0)
}

fn own_database(name: &str) -> String {
    format!("facedive_{name}_{}", std::process::id())
}

/// The shared test database runs a whole test on one connection, where two calls cannot overlap. This is the app of a
/// test with a database of its own, which `in_own_database` makes and drops; `name` is the test file's.
pub fn overlapping(name: &str) -> Application {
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
        .with_env("DATABASE_URL", database_url(&own_database(name)))
        .create()
}

/// Runs `body` in the database of an `overlapping(name)` app. Assert on what it returns: a panic inside it would leave
/// the database behind.
pub async fn in_own_database<T>(
    app: &Application,
    name: &str,
    body: impl AsyncFnOnce() -> laravel::Result<T>,
) -> laravel::Result<T> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database(name))))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = body().await;

    admin
        .query(AssertSqlSafe(format!(
            "DROP DATABASE {} WITH (FORCE)",
            own_database(name)
        )))
        .statement()
        .await?;

    outcome
}
