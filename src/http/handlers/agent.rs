//! The agent's HTTP routes (docs/architecture/agent.md, "Routes").

use laravel::http::sse::{Event, EventStream};
use laravel::prelude::*;

use crate::agent::{self, NewTurn, Sent, changes, providers, run};
use crate::http::payloads::{
    ChangeEnvelope, ChatPayload, ChatWithTurnsPayload, ChatsPayload, StartedTurnPayload, TurnEnvelope,
};
use crate::models::{AiChat, AiTurn, User};

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteAnswer {
    #[validate(required)]
    pub delete: bool,
}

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

pub async fn undo_turn(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    Ok(Json(changes::undo_all(&user, &id).await?).into_response())
}

pub async fn undo_change(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    Ok(Json(ChangeEnvelope {
        change: changes::undo(&user, &id).await?,
    })
    .into_response())
}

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

pub async fn index_chats(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let chats = agent::latest_chats(&user).await?;

    Ok(Json(ChatsPayload {
        chats: chats.iter().map(ChatPayload::from).collect(),
    })
    .into_response())
}

pub async fn show_chat(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let chat = AiChat::find_own(&user, &id).await?;
    AiTurn::close_dead(user.id).await?;

    let turns = run::shown_all(&chat.turns().await?).await?;

    Ok(Json(ChatWithTurnsPayload {
        chat: ChatPayload::from(&chat),
        turns,
    })
    .into_response())
}

pub async fn destroy_chat(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    agent::delete_chat(AiChat::find_own(&user, &id).await?).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn index_models(Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    Ok(Json(providers::models(&user).await?).into_response())
}
