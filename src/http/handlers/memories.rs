//! Memories and Settings > Memory (docs/architecture/memory.md, "Types and routes").

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::agent::refusal;
use crate::http::payloads::{MemoryEnvelope, MemoryPagePayload, MemoryPayload};
use crate::memory::habits;
use crate::memory::store::{self, MemoryInput, MemorySwitches, NewMemory};
use crate::models::{Feature, Memory, User};

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let page = MemoryPagePayload {
        settings: store::settings(&user).await?,
        online: habits::hours_kept(&user).await?,
    };

    Ok(inertia::render("Settings", props! { memorySettings => page }))
}

pub async fn update_settings(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<MemorySwitches>,
) -> laravel::Result<StatusCode> {
    let switches_on = input.learns == Some(true) || input.uses == Some(true);
    if switches_on && !user.can(Feature::Memory) {
        return Err(refusal::pro_only());
    }

    store::switch(&user, &input).await?;

    Ok(StatusCode::OK)
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewMemory>,
) -> laravel::Result<Response> {
    let added = store::add(&user, &input).await?;
    let status = if added.repeated {
        StatusCode::OK
    } else {
        StatusCode::CREATED
    };

    Ok((status, shown(&added.memory)).into_response())
}

pub async fn update(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<MemoryInput>,
) -> laravel::Result<Json<MemoryEnvelope>> {
    Ok(shown(&store::edit(&user, &id, &input).await?))
}

pub async fn destroy(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<StatusCode> {
    store::delete(&user, &id).await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn destroy_all(Authenticated(user): Authenticated<User>) -> laravel::Result<StatusCode> {
    store::delete_all(&user).await?;

    Ok(StatusCode::NO_CONTENT)
}

fn shown(memory: &Memory) -> Json<MemoryEnvelope> {
    Json(MemoryEnvelope {
        memory: MemoryPayload::from(memory),
    })
}
