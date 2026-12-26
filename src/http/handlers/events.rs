use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Sometimes};

use crate::http::payloads::{EventEnvelope, EventPayload};
use crate::models::{Event, EventSource, User};
use crate::planner::{self, OUTSIDE_CALENDAR};

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewEvent {
    #[validate(required)]
    pub key: Uuid,
    #[validate(required, max_length(200))]
    pub title: String,
    #[validate(required)]
    pub starts_at: Timestamp,
    #[validate(required, after(starts_at))]
    pub ends_at: Timestamp,
}

/// An absent field is unchanged; none of them may be cleared.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct EditEvent {
    #[validate(required, max_length(200))]
    pub title: Sometimes<String>,
    #[validate(required)]
    pub starts_at: Sometimes<Timestamp>,
    #[validate(required)]
    pub ends_at: Sometimes<Timestamp>,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewEvent>,
) -> laravel::Result<Response> {
    check_times(&user, input.starts_at, input.ends_at)?;

    if let Some(event) = repeat_of(&user, input.key).await? {
        return Ok(shown(&event, StatusCode::OK));
    }

    let event = create!(Event {
        user: &user,
        idempotency_key: input.key,
        title: &input.title,
        starts_at: input.starts_at,
        ends_at: input.ends_at,
        source: EventSource::Own,
    })
    .await;

    match event {
        Ok(event) => Ok(shown(&event, StatusCode::CREATED)),
        // The key was used after the look above: the same request arrived twice at once, or was sent again.
        Err(error) if db::is_unique_violation(&error) => match repeat_of(&user, input.key).await? {
            Some(event) => Ok(shown(&event, StatusCode::OK)),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}

pub async fn update(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<EditEvent>,
) -> laravel::Result<Response> {
    let event = db::transaction(async |_| {
        let mut event = Event::lock_live(&user, &id).await?;
        only_own(&event)?;

        let title = input.title.present().cloned().unwrap_or_else(|| event.title.clone());
        let starts_at = input.starts_at.present().copied().unwrap_or(event.starts_at);
        let ends_at = input.ends_at.present().copied().unwrap_or(event.ends_at);

        check_times(&user, starts_at, ends_at)?;

        update!(event {
            title,
            starts_at,
            ends_at
        })
        .await?;

        Ok(event)
    })
    .await?;

    Ok(shown(&event, StatusCode::OK))
}

pub async fn destroy(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let mut event = Event::find_live(&user, &id).await?;
    only_own(&event)?;

    update!(event {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn restore(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let mut event = Event::find_restorable(&user, &id).await?;
    only_own(&event)?;

    update!(event {
        deleted_at: None::<Timestamp>
    })
    .await?;

    Ok(shown(&event, StatusCode::OK))
}

/// Checks the whole result, not only the fields that were sent.
fn check_times(user: &User, starts_at: Timestamp, ends_at: Timestamp) -> laravel::Result<()> {
    let zone = planner::zone(user);
    let mut errors = InvalidInput::new();

    for (field, moment) in [("startsAt", starts_at), ("endsAt", ends_at)] {
        if !planner::in_calendar(moment.to_zoned_datetime(zone.clone()).date()) {
            errors.add(field, OUTSIDE_CALENDAR);
        }
    }
    if ends_at <= starts_at {
        errors.add("endsAt", "The end must be after the start.");
    }

    if !errors.is_empty() {
        return Err(errors.into());
    }

    Ok(())
}

/// Events that came from Google Calendar are changed there, not here.
fn only_own(event: &Event) -> laravel::Result<()> {
    if event.source == EventSource::Google {
        return Err(laravel::abort(403));
    }

    Ok(())
}

async fn repeat_of(user: &User, key: Uuid) -> laravel::Result<Option<Event>> {
    let prior = Event::query()
        .filter(Event::user_id.eq(user.id) & Event::idempotency_key.eq(key))
        .first()
        .await?;

    if prior.as_ref().is_some_and(|event| event.deleted_at.is_some()) {
        return Err(laravel::abort(404));
    }

    Ok(prior)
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
