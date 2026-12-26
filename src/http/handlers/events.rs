use laravel::prelude::*;

use crate::http::payloads::{EventEnvelope, EventPayload};
use crate::models::{Event, User};
use crate::planner::events::{self, Creation, EditEvent, NewEvent};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewEvent>,
) -> laravel::Result<Response> {
    Ok(match events::create(&user, &input).await? {
        Creation::Created(event) => shown(&event, StatusCode::CREATED),
        Creation::Repeated(event) => shown(&event, StatusCode::OK),
    })
}

pub async fn update(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<EditEvent>,
) -> laravel::Result<Response> {
    let edited = events::edit(&user, &id, &input).await?;

    Ok(shown(&edited.after, StatusCode::OK))
}

pub async fn destroy(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    events::delete(&user, &id).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn restore(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let event = events::restore(&user, &id).await?;

    Ok(shown(&event, StatusCode::OK))
}

fn shown(event: &Event, status: StatusCode) -> Response {
    (
        status,
        Json(EventEnvelope {
            event: EventPayload::from(event),
        }),
    )
        .into_response()
}
