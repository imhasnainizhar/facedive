//! Fixtures the agent tests share. Each test file takes the ones it uses, so the rest look unused to it.
#![allow(dead_code)]

use app::agent::tools::PlannerAgent;
use app::models::{AiChat, AiTurn, Provider, User};
use laravel::model::create;
use laravel::str::uuid7;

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
