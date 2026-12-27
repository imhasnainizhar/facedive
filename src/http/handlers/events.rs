use laravel::prelude::*;

use crate::http::payloads::{ChangedInGooglePayload, EventEnvelope, EventPayload};
use crate::models::{Event, User};
use crate::planner::events::{self, Creation, EditEvent, NewEvent, Saved, Seen};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewEvent>,
) -> laravel::Result<Response> {
    Ok(match events::create(&user, &input).await? {
        Creation::Created(event) => shown(&event, StatusCode::CREATED),
        Creation::Repeated(event) => shown(&event, StatusCode::OK),
    })
}

/// The body of an update besides the fields of `EditEvent`.
#[laravel::input]
struct Panel {
    seen: Option<Seen>,
}

pub async fn update(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    request: Request,
) -> laravel::Result<Response> {
    let input: EditEvent = request.parse()?;
    let Panel { seen } = request.parse()?;

    let saved = match seen {
        Some(seen) => events::edit_seen(&user, &id, &input, &seen).await?,
        None => Saved::Edited(Box::new(events::edit(&user, &id, &input).await?)),
    };

    Ok(match saved {
        Saved::Edited(edited) => shown(&edited.after, StatusCode::OK),
        Saved::ChangedInGoogle(event) => (
            StatusCode::CONFLICT,
            Json(ChangedInGooglePayload {
                code: "changed_in_google",
                item: EventPayload::from(&*event),
            }),
        )
            .into_response(),
    })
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
