//! The agent's HTTP routes (docs/architecture/agent.md, "Routes").

use laravel::http::sse::{Event, EventStream};
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::agent::{self, Sent, changes, providers, run};
use crate::http::payloads::{
    ChangeEnvelope, ChatPayload, ChatWithTurnsPayload, ChatsPayload, StartedTurnPayload, TurnEnvelope,
};
use crate::models::{AiChat, AiTurn, Provider, User};

/// A model picked for one chat. It must be one the provider offers, or typed by name (BH-AGT-26).
#[laravel::input]
#[validate(authenticated)]
pub struct ModelChoice {
    pub provider: Provider,
    #[validate(required, max_length(120))]
    pub id: String,
}

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewTurn {
    #[validate(required)]
    pub key: Uuid,
    pub chat_id: Option<Uuid>,
    #[validate(required, max_length(4000))]
    pub message: String,
    pub model: Option<ModelChoice>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteAnswer {
    #[validate(required)]
    pub delete: bool,
}

/// POST /agent/turns
pub async fn store_turn(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewTurn>,
) -> laravel::Result<Response> {
    let Sent { chat, turn, repeated } = agent::send(&user, &input).await?;
    let status = if repeated { StatusCode::OK } else { StatusCode::CREATED };

    Ok((
        status,
        Json(StartedTurnPayload {
            chat: ChatPayload::from(&chat),
            turn: run::shown(&turn).await?,
        }),
    )
        .into_response())
}

/// GET /agent/turns/{id}/events
pub async fn watch_turn(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let mut watched = run::watch(&AiTurn::find_own(&user, &id).await?);

    Ok(EventStream::channel(async move |sender| {
        while let Some(turn) = watched.next().await? {
            sender.send(Event::new("turn", Json(turn))).await?;
        }
        Ok(())
    })
    .without_end_event()
    .into_response())
}

/// POST /agent/turns/{id}/stop
pub async fn stop_turn(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let turn = AiTurn::find_own(&user, &id).await?;
    run::stop(&turn).await?;

    Ok(Json(TurnEnvelope {
        turn: run::shown(&AiTurn::find_own(&user, &id).await?).await?,
    })
    .into_response())
}

/// POST /agent/turns/{id}/undo
pub async fn undo_turn(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    Ok(Json(changes::undo_all(&user, &id).await?).into_response())
}

/// POST /agent/changes/{id}/undo
pub async fn undo_change(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    Ok(Json(ChangeEnvelope {
        change: changes::undo(&user, &id).await?,
    })
    .into_response())
}

/// POST /agent/changes/{id}/answer
pub async fn answer_change(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<DeleteAnswer>,
) -> laravel::Result<Response> {
    Ok(Json(ChangeEnvelope {
        change: changes::answer(&user, &id, input.delete).await?,
    })
    .into_response())
}

/// GET /agent/chats
pub async fn index_chats(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let chats = agent::latest_chats(&user).await?;

    Ok(Json(ChatsPayload {
        chats: chats.iter().map(ChatPayload::from).collect(),
    })
    .into_response())
}

/// GET /agent/chats/{id}
pub async fn show_chat(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let chat = AiChat::find_own(&user, &id).await?;
    AiTurn::close_dead(user.id).await?;

    let mut turns = Vec::new();
    for turn in chat.turns().await? {
        turns.push(run::shown(&turn).await?);
    }

    Ok(Json(ChatWithTurnsPayload {
        chat: ChatPayload::from(&chat),
        turns,
    })
    .into_response())
}

/// DELETE /agent/chats/{id}
pub async fn destroy_chat(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    agent::delete_chat(AiChat::find_own(&user, &id).await?).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

/// GET /agent/models
pub async fn index_models(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    Ok(Json(providers::models(&user).await?).into_response())
}
