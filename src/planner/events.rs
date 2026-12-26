//! The only code that creates, edits, deletes and restores an event. See `tasks` for how callers use a transaction.

use laravel::db;
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Sometimes, Validate};

use crate::models::{Event, EventSource, User};
use crate::planner::{self, Edited, OUTSIDE_CALENDAR};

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

pub enum Creation {
    Created(Event),
    /// The key was used before: the event it made, unchanged.
    Repeated(Event),
}

pub async fn create(user: &User, input: &NewEvent) -> laravel::Result<Creation> {
    input.validate().await?;
    check_times(user, input.starts_at, input.ends_at)?;

    if let Some(event) = repeat_of(user, input.key).await? {
        return Ok(Creation::Repeated(event));
    }

    // Its own savepoint inside a caller's transaction: a repeated key must not spoil the caller's.
    let event = db::transaction(async |_| {
        create!(Event {
            user: user,
            idempotency_key: input.key,
            title: &input.title,
            starts_at: input.starts_at,
            ends_at: input.ends_at,
            source: EventSource::Own,
        })
        .await
    })
    .await;

    match event {
        Ok(event) => Ok(Creation::Created(event)),
        // The key was used after the look above: the same request arrived twice at once, or was sent again.
        Err(error) if db::is_unique_violation(&error) => match repeat_of(user, input.key).await? {
            Some(event) => Ok(Creation::Repeated(event)),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// The event as it was and as it is now. 403 for an event that came from Google Calendar.
pub async fn edit(user: &User, id: &str, input: &EditEvent) -> laravel::Result<Edited<Event>> {
    input.validate().await?;

    db::transaction(async |_| {
        let before = Event::lock_live(user, id).await?;
        only_own(&before)?;
        let mut event = before.clone();

        let title = input.title.present().cloned().unwrap_or_else(|| event.title.clone());
        let starts_at = input.starts_at.present().copied().unwrap_or(event.starts_at);
        let ends_at = input.ends_at.present().copied().unwrap_or(event.ends_at);

        check_times(user, starts_at, ends_at)?;

        update!(event {
            title,
            starts_at,
            ends_at
        })
        .await?;

        Ok(Edited { before, after: event })
    })
    .await
}

pub async fn delete(user: &User, id: &str) -> laravel::Result<Event> {
    let mut event = Event::find_live(user, id).await?;
    only_own(&event)?;

    update!(event {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;

    Ok(event)
}

/// Also answers with an event that is not deleted, so a double click on Undo is harmless.
pub async fn restore(user: &User, id: &str) -> laravel::Result<Event> {
    let mut event = Event::find_restorable(user, id).await?;
    only_own(&event)?;

    update!(event {
        deleted_at: None::<Timestamp>
    })
    .await?;

    Ok(event)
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
