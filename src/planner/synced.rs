//! The event rows as Google Calendar's sync and connection write them, and what a change of ours leaves for the next
//! sync. The calls to Google, the lease and who wins stay in `google/`: every function here joins the caller's
//! transaction and trusts its locks.

use laravel::db;
use laravel::model::{create, update};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use crate::google::calendar::Shown;
use crate::google::link;
use crate::models::{Event, EventSource, PendingPush, User};
use crate::planner;

/// Leaves the change for the next sync, in the caller's transaction, so nothing is lost while Google is away. An event
/// that Google never had is sent only while connected, and from today on (BR-GOO-02).
pub(crate) async fn send_to_google(user: &User, event: &mut Event) -> laravel::Result<()> {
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

    wake(event).await
}

/// Brings the next sync forward for an event with something to send, once the change is committed.
pub(crate) async fn wake(event: &Event) -> laravel::Result<()> {
    let user_id = event.user_id;
    if event.push.is_some() {
        db::after_commit(async move || link::wake(user_id).await).await?;
    }

    Ok(())
}

/// A new event of Google's.
pub(crate) async fn add(user_id: Uuid, google_id: &str, etag: &str, shown: Shown) -> laravel::Result<()> {
    create!(Event {
        user_id: user_id,
        idempotency_key: uuid7(),
        title: shown.title,
        starts_at: shown.starts_at,
        ends_at: shown.ends_at,
        source: EventSource::Google,
        google_id: Some(google_id.to_owned()),
        google_etag: Some(etag.to_owned()),
        google_link: shown.link,
        all_day: shown.all_day,
        editable: shown.editable,
        read_only_why: shown.read_only_why,
    })
    .await?;

    Ok(())
}

/// Makes our row what Google's event shows.
pub(crate) async fn follow(event: &mut Event, shown: &Shown, etag: &str) -> laravel::Result<()> {
    update!(event {
        title: &shown.title,
        starts_at: shown.starts_at,
        ends_at: shown.ends_at,
        all_day: shown.all_day,
        editable: shown.editable,
        read_only_why: shown.read_only_why,
        google_link: shown.link.clone(),
        google_etag: Some(etag.to_owned()),
        push: None,
        push_tries: 0,
        deleted_at: None::<Timestamp>,
    })
    .await
}

/// Follows a deletion in Google. One of ours stays in the trash like any other deleted event.
pub(crate) async fn follow_deletion(mut event: Event) -> laravel::Result<()> {
    if event.source == EventSource::Google {
        return event.delete().await.map(drop);
    }

    let deleted_at = event.deleted_at.unwrap_or_else(|| laravel::now().timestamp());
    update!(event {
        push: None,
        push_tries: 0,
        google_etag: None::<String>,
        google_link: None::<String>,
        deleted_at: Some(deleted_at),
    })
    .await
}

/// Queues our events that end after `after` and that this Google account has not had yet.
pub(crate) async fn queue_unsent(user_id: Uuid, after: Timestamp) -> laravel::Result<()> {
    update!(Event::query().filter(
        Event::user_id.eq(user_id)
            & Event::source.eq(EventSource::Own)
            & Event::deleted_at.is_null()
            & Event::google_etag.is_null()
            & Event::push.is_null()
            & Event::ends_at.gt(after)
    ) {
        push: Some(PendingPush::Create),
        push_tries: 0,
    })
    .await?;

    Ok(())
}

/// Before anything is sent: counts the try and settles the id the event has in Google (BR-GOO-07).
pub(crate) async fn note_try(event: &mut Event) -> laravel::Result<()> {
    let google_id = event.google_id.clone().unwrap_or_else(|| event.id.simple().to_string());

    update!(event {
        google_id: Some(google_id),
        push_tries: event.push_tries.saturating_add(1),
        tried_at: Some(laravel::now().timestamp()),
    })
    .await
}

pub(crate) async fn set_tries(id: Uuid, tries: i16) -> laravel::Result<()> {
    update!(Event::query().filter(Event::id.eq(id)) { push_tries: tries }).await?;

    Ok(())
}

/// Google's copy now shows our event. `settled` is false when the person changed it again while it was being sent.
pub(crate) async fn record_sent(event: &mut Event, etag: &str, shown: &Shown, settled: bool) -> laravel::Result<()> {
    update!(event {
        google_etag: Some(etag.to_owned()),
        google_link: shown.link.clone(),
        editable: shown.editable,
        read_only_why: shown.read_only_why,
    })
    .await?;
    if settled {
        update!(event {
            push: None,
            push_tries: 0
        })
        .await?;
    }

    Ok(())
}

/// Google's copy is deleted, as asked.
pub(crate) async fn record_deleted(event: &mut Event) -> laravel::Result<()> {
    update!(event {
        push: None,
        push_tries: 0,
        google_etag: None::<String>
    })
    .await
}

/// The id belongs to a deleted event that Google does not bring back.
pub(crate) async fn replace_google_id(event: &mut Event) -> laravel::Result<()> {
    update!(event {
        google_id: Some(uuid7().simple().to_string()),
        google_etag: None::<String>,
        push_tries: 0,
    })
    .await
}

/// Disconnecting: Google's events go (BR-GOO-10). Our own keep their id in Google, so connecting again finds the copies
/// instead of making new ones (BR-GOO-07). Without an etag nobody knows whether the copy is there, so what waits is sent
/// as "make sure it exists".
pub(crate) async fn forget_google(user_id: Uuid) -> laravel::Result<()> {
    let of_person = || Event::query().filter(Event::user_id.eq(user_id));

    of_person()
        .filter(Event::source.eq(EventSource::Google))
        .delete()
        .await?;
    update!(of_person().filter(Event::push.eq(PendingPush::Change)) {
        push: Some(PendingPush::Create),
    })
    .await?;
    update!(of_person() {
        google_etag: None::<String>,
        google_link: None::<String>,
        editable: true,
        read_only_why: None,
        push_tries: 0,
    })
    .await?;

    Ok(())
}

/// Moves the all-day events to the same dates in the person's new zone.
pub(crate) async fn rezone_all_day(user: &User, old_zone: &str) -> laravel::Result<()> {
    let (id, zone) = (user.id, user.timezone.as_str());
    db::query!(
        "UPDATE events
         SET starts_at = (starts_at AT TIME ZONE {old_zone})::date::timestamp AT TIME ZONE {zone},
             ends_at = (ends_at AT TIME ZONE {old_zone})::date::timestamp AT TIME ZONE {zone}
         WHERE user_id = {id} AND all_day"
    )
    .statement()
    .await?;

    Ok(())
}
