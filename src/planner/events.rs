//! The only code that creates, edits, deletes and restores an event. See `tasks` for how callers use a transaction.

use laravel::db;
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, Sometimes, Validate};

use crate::google::link;
use crate::models::{Event, EventSource, PendingPush, User};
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

    let connected = link::is_connected(user.id).await?;

    // Its own savepoint inside a caller's transaction: a repeated key must not spoil the caller's.
    let event = db::transaction(async |_| {
        create!(Event {
            user: user,
            idempotency_key: input.key,
            title: &input.title,
            starts_at: input.starts_at,
            ends_at: input.ends_at,
            source: EventSource::Own,
            push: connected.then_some(PendingPush::Create),
        })
        .await
    })
    .await;

    match event {
        Ok(event) => {
            wake_for(&event).await?;
            Ok(Creation::Created(event))
        }
        // The key was used after the look above: the same request arrived twice at once, or was sent again.
        Err(error) if db::is_unique_violation(&error) => match repeat_of(user, input.key).await? {
            Some(event) => Ok(Creation::Repeated(event)),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// The event as it was and as it is now. 403 for an event that can only be changed in Google Calendar.
pub async fn edit(user: &User, id: &str, input: &EditEvent) -> laravel::Result<Edited<Event>> {
    input.validate().await?;

    db::transaction(async |_| {
        let before = Event::lock_live(user, id).await?;
        only_editable(&before)?;
        let mut event = before.clone();

        let title = input.title.present().cloned().unwrap_or_else(|| event.title.clone());
        let starts_at = input.starts_at.present().copied().unwrap_or(event.starts_at);
        let ends_at = input.ends_at.present().copied().unwrap_or(event.ends_at);

        check_times(user, starts_at, ends_at)?;
        if event.all_day {
            check_midnights(user, starts_at, ends_at)?;
        }

        update!(event {
            title,
            starts_at,
            ends_at
        })
        .await?;
        if (&event.title, event.starts_at, event.ends_at) != (&before.title, before.starts_at, before.ends_at) {
            send_to_google(user, &mut event).await?;
        }

        Ok(Edited { before, after: event })
    })
    .await
}

pub async fn delete(user: &User, id: &str) -> laravel::Result<Event> {
    db::transaction(async |_| {
        let mut event = Event::lock_live(user, id).await?;
        only_editable(&event)?;

        update!(event {
            deleted_at: Some(laravel::now().timestamp()),
            push: event.google_id.is_some().then_some(PendingPush::Delete),
            push_tries: 0,
        })
        .await?;
        wake_for(&event).await?;

        Ok(event)
    })
    .await
}

/// Also answers with an event that is not deleted, so a double click on Undo is harmless.
pub async fn restore(user: &User, id: &str) -> laravel::Result<Event> {
    db::transaction(async |_| {
        // Locked before it is read, or a sync that is storing a deletion could be overwritten.
        Event::query()
            .filter(Event::user_id.eq(user.id) & Event::id.eq(planner::parse_id(id)?))
            .lock_for_update()
            .first()
            .await?;
        let mut event = Event::find_restorable(user, id).await?;
        only_editable(&event)?;

        if event.deleted_at.is_some() {
            update!(event {
                deleted_at: None::<Timestamp>
            })
            .await?;
            send_to_google(user, &mut event).await?;
        }

        Ok(event)
    })
    .await
}

/// Leaves the change for the next sync, in the caller's transaction, so nothing is lost while Google is away. An event
/// that Google never had is sent only while connected, and from today on (BR-GOO-02).
async fn send_to_google(user: &User, event: &mut Event) -> laravel::Result<()> {
    let today = planner::local_now(user).start_of_day()?.timestamp();
    if event.google_id.is_none() && !(event.ends_at > today && link::is_connected(user.id).await?) {
        return Ok(());
    }

    // Google surely has a live copy only while we hold its etag and no creation or deletion waits.
    let is_there = event.google_etag.is_some() && matches!(event.push, None | Some(PendingPush::Change));
    update!(event {
        push: Some(if is_there {
            PendingPush::Change
        } else {
            PendingPush::Create
        }),
        push_tries: 0,
    })
    .await?;

    wake_for(event).await
}

async fn wake_for(event: &Event) -> laravel::Result<()> {
    let user_id = event.user_id;
    if event.push.is_some() {
        db::after_commit(async move || link::wake(user_id).await).await?;
    }

    Ok(())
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

/// Google's days of a series, and events with guests or made by someone else, are changed there (BR-GOO-04, 08).
fn only_editable(event: &Event) -> laravel::Result<()> {
    if !event.editable {
        return Err(laravel::abort(403));
    }

    Ok(())
}

fn check_midnights(user: &User, starts_at: Timestamp, ends_at: Timestamp) -> laravel::Result<()> {
    let zone = planner::zone(user);
    let mut errors = InvalidInput::new();

    for (field, moment) in [("startsAt", starts_at), ("endsAt", ends_at)] {
        if moment.to_zoned_datetime(zone.clone()).start_of_day()?.timestamp() != moment {
            errors.add(field, "An all-day event starts and ends at midnight.");
        }
    }

    if !errors.is_empty() {
        return Err(errors.into());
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
