use app::agent::run;
use app::agent::tools::PlannerAgent;
use app::models::{AiChat, AiKey, AiTurn, Provider, User};
use laravel::ai::{Agent, ProviderTarget, StepRequest, StepStream, TextProvider};
use laravel::model::create;
use laravel::str::uuid7;
use laravel::stream::{self, StreamExt};
use laravel::testing::prelude::*;
use serde_json::Value;

/// A provider that never answers.
struct Silent;

impl TextProvider for Silent {
    async fn stream_step(&self, _request: &StepRequest) -> laravel::Result<StepStream> {
        Ok(stream::once(std::future::pending()).boxed())
    }
}

async fn person(email: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email,
        password: "a-long-password",
        timezone: "UTC"
    })
    .await
}

async fn key_of(user: &User) -> laravel::Result<AiKey> {
    create!(AiKey {
        user: user,
        provider: Provider::Anthropic,
        secret: "sk-ant-test-1234",
        last_four: "1234",
    })
    .await
}

async fn chat_with_a_running_turn(owner: &User) -> laravel::Result<(AiChat, AiTurn)> {
    let chat = create!(AiChat {
        user: owner,
        title: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        model_name: "Claude Sonnet 5.5",
    })
    .await?;
    let turn = create!(AiTurn {
        chat_id: chat.id,
        user_id: owner.id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        beat_at: laravel::now().timestamp(),
    })
    .await?;

    Ok((chat, turn))
}

#[laravel::test]
async fn deleting_a_chat_stops_its_answer_and_frees_the_person(app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    key_of(&user).await?;
    let (chat, turn) = chat_with_a_running_turn(&user).await?;
    run::start(turn.clone(), ProviderTarget::custom(Silent)).await?;
    let mut watched = run::watch(&turn);
    watched.next().await?;

    app.delete(format!("/agent/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_no_content();

    let last = watched.next().await?.expect("the end of the answer");
    assert_eq!(serde_json::to_value(last)?["status"], "stopped");
    app.get(format!("/agent/chats/{}", chat.id))
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get("/agent/chats")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_path("chats", json!([]));

    Ok(())
}

#[laravel::test]
async fn another_persons_chat_and_turn_are_not_found(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let other = person("other@example.com").await?;
    key_of(&other).await?;
    let (chat, turn) = chat_with_a_running_turn(&owner).await?;

    for path in [
        format!("/agent/chats/{}", chat.id),
        format!("/agent/turns/{}/events", turn.id),
    ] {
        app.get(&path).acting_as(&other).await.assert_not_found();
    }
    app.post(format!("/agent/turns/{}/stop", turn.id))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.delete(format!("/agent/chats/{}", chat.id))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.post("/agent/turns")
        .acting_as(&other)
        .json(json!({ "key": uuid7(), "chatId": chat.id, "message": "Hi" }))
        .await
        .assert_not_found();
    app.get("/agent/chats")
        .acting_as(&other)
        .await
        .assert_json_path("chats", json!([]));

    let untouched = AiTurn::find_or_fail(turn.id).await?;
    assert!(untouched.is_running() && !untouched.stop_requested);

    Ok(())
}

#[laravel::test]
async fn a_message_needs_a_key_then_a_model_and_a_picked_model_stays_with_its_chat(
    app: Application,
) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let _fake = PlannerAgent::fake().reply("Hello.");
    let send = |body: Value| app.post("/agent/turns").acting_as(&user).json(body);

    send(json!({ "key": uuid7(), "message": "Hi" }))
        .await
        .assert_status(409)
        .assert_json_path("code", "no_key");
    key_of(&user).await?;
    send(json!({ "key": uuid7(), "message": "Hi" }))
        .await
        .assert_status(409)
        .assert_json_path("code", "no_model");

    let (chat, turn) = chat_with_a_running_turn(&user).await?;
    turn.delete().await?;
    let same = json!({ "provider": "anthropic", "id": "claude-sonnet-5-5" });
    send(json!({ "key": uuid7(), "chatId": chat.id, "message": "Hi", "model": same }))
        .await
        .assert_created()
        .assert_json_path("chat.model.name", "Claude Sonnet 5.5");
    assert_eq!(User::find_or_fail(user.id).await?.ai_model, None);

    Ok(())
}
