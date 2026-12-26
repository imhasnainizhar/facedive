use app::models::{AiChange, AiChat, AiKey, AiTurn, ChangeAction, ChangeState, ItemKind, Provider, TurnStatus, User};
use laravel::db;
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use serde_json::json;

async fn person(email: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email,
        password: "a-long-password",
        timezone: "UTC"
    })
    .await
}

async fn chat_of(owner: &User) -> laravel::Result<AiChat> {
    create!(AiChat {
        user: owner,
        title: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        model_name: "Claude Sonnet 5.5",
    })
    .await
}

async fn turn_in(chat: &AiChat, status: TurnStatus) -> laravel::Result<AiTurn> {
    let finished_at = (status != TurnStatus::Running).then(|| laravel::now().timestamp());

    create!(AiTurn {
        chat_id: chat.id,
        user_id: chat.user_id,
        idempotency_key: uuid7(),
        message: "Move my run to Tuesday",
        status,
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        finished_at,
    })
    .await
}

#[laravel::test]
async fn the_database_refuses_a_second_running_turn_for_one_person(_app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let other = person("other@example.com").await?;
    let chat = chat_of(&owner).await?;
    let other_chat = chat_of(&other).await?;

    turn_in(&chat, TurnStatus::Running).await?;
    // Another person's running turn and this person's finished ones are fine, so the refusal below is about two
    // running turns of one person.
    turn_in(&other_chat, TurnStatus::Running).await?;
    turn_in(&chat, TurnStatus::Done).await?;

    let second = turn_in(&chat, TurnStatus::Running)
        .await
        .expect_err("a second running turn for one person must be refused");

    assert!(db::is_unique_violation(&second), "{second}");

    Ok(())
}

#[laravel::test]
async fn the_database_refuses_asked_on_an_add_but_allows_it_on_a_delete(_app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let turn = turn_in(&chat_of(&owner).await?, TurnStatus::Done).await?;

    let change = |position: i32, action: ChangeAction, state: ChangeState| {
        create!(AiChange {
            user: &owner,
            turn: &turn,
            position,
            action,
            item_kind: ItemKind::Task,
            item_id: uuid7(),
            title: "Call the bank",
            detail: "Tue 29 Dec",
            before: None::<serde_json::Value>,
            after: Some(json!({ "title": "Call the bank" })),
            state,
        })
    };

    change(1, ChangeAction::Delete, ChangeState::Asked).await?;
    change(2, ChangeAction::Add, ChangeState::Applied).await?;

    let asked_add = change(3, ChangeAction::Add, ChangeState::Asked)
        .await
        .expect_err("asked on an add must be refused");

    assert!(db::is_check_violation(&asked_add), "{asked_add}");

    Ok(())
}

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

const AGENT_PATHS: [&str; 4] = [
    "/agent/chats",
    "/agent/models",
    "/settings/ai",
    "/agent/turns/0198f5a0-0000-7000-8000-000000000000/events",
];

#[laravel::test(app = platform)]
async fn the_agent_answers_404_on_the_platform_even_signed_in(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;

    for path in AGENT_PATHS {
        app.get(path).acting_as(&owner).await.assert_not_found();
    }
    app.post("/agent/turns")
        .acting_as(&owner)
        .json(json!({ "key": uuid7(), "message": "hi" }))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_same_agent_routes_are_built_in_self_host_and_say_so_with_501(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;

    for path in AGENT_PATHS {
        app.get(path).acting_as(&owner).await.assert_status(501);
    }

    Ok(())
}

#[laravel::test]
fn the_local_server_address_must_be_http_and_never_set_on_the_platform() {
    let started = |mode: &str, url: &str| {
        app::testing::configure()
            .with_env("FACEDIVE_MODE", mode)
            .with_env("FACEDIVE_LOCAL_AI_URL", url)
            .try_create()
    };

    assert!(started("self-host", "http://localhost:11434/v1").is_ok());
    for refused in [
        started("self-host", "ftp://example.com"),
        started("self-host", "localhost:11434"),
        started("platform", "http://localhost:11434/v1"),
    ] {
        let Err(error) = refused else {
            panic!("the address must stop the server from starting");
        };
        assert!(error.to_string().contains("FACEDIVE_LOCAL_AI_URL"), "{error}");
    }
}

/// The shared props Inertia embeds in the calendar page, as the browser reads them.
async fn agent_prop(app: &Application, user: &User) -> serde_json::Value {
    let page = app.get("/calendar").acting_as(user).await;
    page.assert_ok();

    let html = page.text();
    let start =
        html.find(r#"type="application/json">"#).expect("an Inertia page") + r#"type="application/json">"#.len();
    let end = html[start..].find("</script>").expect("a closed script") + start;
    let embedded: serde_json::Value = serde_json::from_str(&html[start..end]).expect("page JSON");

    embedded["props"]["agent"].clone()
}

#[laravel::test(app = platform)]
async fn the_shared_prop_agent_is_null_on_the_platform(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;

    assert_eq!(agent_prop(&app, &owner).await, serde_json::Value::Null);

    Ok(())
}

#[laravel::test]
async fn the_shared_prop_agent_is_ready_once_a_key_is_saved(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    assert_eq!(agent_prop(&app, &owner).await, json!({ "ready": false, "model": null }));

    create!(AiKey {
        user: &owner,
        provider: Provider::Anthropic,
        secret: "sk-ant-test-1234",
        last_four: "1234",
    })
    .await?;
    let mut owner = owner;
    update!(owner {
        ai_provider: Some(Provider::Anthropic),
        ai_model: Some("claude-sonnet-5-5".to_owned()),
        ai_model_name: Some("Claude Sonnet 5.5".to_owned()),
    })
    .await?;

    assert_eq!(
        agent_prop(&app, &owner).await,
        json!({ "ready": true, "model": { "provider": "anthropic", "id": "claude-sonnet-5-5", "name": "Claude Sonnet 5.5" } })
    );

    // The database holds ciphertext, never the key (BR-AGT-29).
    let stored = db::query!("SELECT secret FROM ai_keys")
        .scalar::<String>()
        .await?
        .expect("a stored key");
    assert!(!stored.contains("sk-ant-test-1234"), "{stored}");

    Ok(())
}
