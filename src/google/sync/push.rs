use std::ops::ControlFlow;

use laravel::db;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use serde_json::json;

use super::{Halt, fence, now, tell, zone_of};
use crate::google::Trouble;
use crate::google::calendar::{Calendar, GoogleEvent, Shown, Written, differences, print, print_of};
use crate::google::notices::Notice;
use crate::models::{Event, GoogleAccount, PendingPush};
use crate::planner::synced;

/// How long a change waits after its first, second, third and every later try.
const WAIT_MINUTES: [i64; 4] = [1, 5, 15, 60];
/// How many changes one step sends, so that the first copy of a full calendar does not hold up reading.
const MOST: usize = 50;
/// Attempts at one change in one go while Google's copy disagrees.
const LAPS: usize = 3;
/// `push_tries` from here on: the person has been told that Google refuses this creation.
const TOLD: i16 = 100;

enum Sent {
    /// Google's copy shows our event.
    Stored(Box<GoogleEvent>, Shown),
    /// Google's version stays, with what the person must be told.
    KeptTheirs(Box<GoogleEvent>, Shown, Option<Notice>),
    /// Deleted there, as asked.
    Deleted,
    /// It was deleted in Google, or shown there in a way we do not copy.
    Vanished,
    /// The id belongs to a deleted event that Google does not bring back.
    Spent,
}

/// Sends up to `MOST` due changes. One that Google refuses does not hold up the others.
pub(super) async fn push(account: &GoogleAccount, calendar: &Calendar) -> Result<(), Halt> {
    // Read once: a new zone takes the lease away, so nothing worked out in the old one is stored or begun.
    let zone = zone_of(account).await?;
    adopt(account, &zone).await?;

    let now = now();
    let due = waiting(account.user_id)
        .await?
        .into_iter()
        .filter(|event| next_try(event) <= now)
        .take(MOST);

    for event in due {
        match push_one(account, calendar, event.id, &zone).await {
            // Google looked at nothing, so the count of tries starts over.
            Err(halt @ Halt::Trouble(Trouble::Unauthorized)) => {
                set_tries(account, event.id, 0).await?;
                return Err(halt);
            }
            other => other?,
        }
    }

    Ok(())
}

/// Says once that Google refuses a creation, and marks it so. A change the person made while it was on its way has set
/// the tries back to 0: it stays due at once, and nothing is said about what they have since corrected.
async fn refused(account: &GoogleAccount, was: &Event) -> Result<(), Halt> {
    if was.push != Some(PendingPush::Create) || was.push_tries > TOLD {
        return Ok(());
    }

    let marked = db::transaction(async |_| {
        if fence(account).await?.is_none() {
            return Ok(None);
        }
        let unchanged = lock(was.id)
            .await?
            .is_some_and(|event| event.push_tries == was.push_tries);
        if unchanged {
            synced::set_tries(was.id, TOLD).await?;
        }

        Ok(Some(unchanged))
    })
    .await?
    .ok_or(Halt::LeaseLost)?;
    if marked {
        tell(account, Notice::NotAdded, &was.title).await?;
    }

    Ok(())
}

async fn set_tries(account: &GoogleAccount, id: Uuid, tries: i16) -> Result<(), Halt> {
    db::transaction(async |_| {
        if fence(account).await?.is_none() {
            return Ok(None);
        }
        synced::set_tries(id, tries).await?;

        Ok(Some(()))
    })
    .await?
    .ok_or(Halt::LeaseLost)
}

pub(super) async fn next_due_at(user_id: Uuid) -> laravel::Result<Option<Timestamp>> {
    Ok(waiting(user_id).await?.iter().map(next_try).min())
}

async fn waiting(user_id: Uuid) -> laravel::Result<Vec<Event>> {
    Event::query()
        .filter(Event::user_id.eq(user_id) & Event::push.is_not_null())
        .order_by(Event::updated_at)
        .get()
        .await
}

/// A change by the person sets the tries to 0, which makes it due at once.
fn next_try(event: &Event) -> Timestamp {
    match (usize::try_from(event.push_tries), event.tried_at) {
        (Ok(tries), Some(at)) if tries > 0 => at + WAIT_MINUTES[tries.min(WAIT_MINUTES.len()) - 1].minutes(),
        _ => Timestamp::UNIX_EPOCH,
    }
}

/// Queues our events from today on that we hold no etag for (BR-GOO-02), also ones Google may already have after a
/// reconnect.
async fn adopt(account: &GoogleAccount, zone: &TimeZone) -> Result<(), Halt> {
    let today = now()
        .to_zoned_datetime(zone.clone())
        .start_of_day()
        .map_err(laravel::Error::from)?;

    db::transaction(async |_| {
        if fence(account).await?.is_none() {
            return Ok(None);
        }

        synced::queue_unsent(account.user_id, today.timestamp()).await?;

        Ok(Some(()))
    })
    .await?
    .ok_or(Halt::LeaseLost)
}

async fn push_one(account: &GoogleAccount, calendar: &Calendar, id: Uuid, zone: &TimeZone) -> Result<(), Halt> {
    let Some((event, never_sent)) = begin(account, id).await? else {
        return Ok(());
    };
    let sent = match send(calendar, &event, never_sent, zone).await {
        Err(Trouble::Refused(status)) => {
            tracing::error!(status, event = %event.id, "Google refused an event");
            return refused(account, &event).await;
        }
        sent => sent?,
    };

    if let Some(notice) = store(account, &event, sent).await? {
        tell(account, notice, &event.title).await?;
    }

    Ok(())
}

/// Notes the try and the id before anything is sent, so a retry finds what an earlier try made (BR-GOO-07). `true`
/// when nothing can have reached Google under that id.
async fn begin(account: &GoogleAccount, id: Uuid) -> Result<Option<(Event, bool)>, Halt> {
    db::transaction(async |_| {
        if fence(account).await?.is_none() {
            return Ok(None);
        }
        let Some(mut event) = lock(id).await?.filter(|event| event.push.is_some()) else {
            return Ok(Some(None));
        };
        let never_sent = event.google_id.is_none();
        synced::note_try(&mut event).await?;

        Ok(Some(Some((event, never_sent))))
    })
    .await?
    .ok_or(Halt::LeaseLost)
}

async fn lock(id: Uuid) -> laravel::Result<Option<Event>> {
    Event::query().filter(Event::id.eq(id)).lock_for_update().first().await
}

/// Looks at Google's copy, decides whose version stays and writes ours if it is ours, on the condition that the copy
/// is still the one we looked at.
async fn send(calendar: &Calendar, event: &Event, never_sent: bool, zone: &TimeZone) -> Result<Sent, Trouble> {
    let id = event.google_id.as_deref().unwrap_or_default();
    let push = event.push.unwrap_or(PendingPush::Change);
    let mut look = !never_sent;

    for _ in 0..LAPS {
        let there = if look { calendar.get(id).await? } else { None };
        look = true;

        let outcome = match there {
            None => match push {
                PendingPush::Delete => ControlFlow::Break(Sent::Deleted),
                PendingPush::Change => ControlFlow::Break(Sent::Vanished),
                PendingPush::Create => {
                    ControlFlow::Continue(calendar.insert(id, differences(event, None, zone)).await?)
                }
            },
            Some(there) if there.is_cancelled() => match push {
                PendingPush::Delete => ControlFlow::Break(Sent::Deleted),
                PendingPush::Change => ControlFlow::Break(Sent::Vanished),
                PendingPush::Create => revive(calendar, event, &there, zone).await?,
            },
            Some(there) => write_over(calendar, event, there, zone).await?,
        };

        match outcome {
            ControlFlow::Break(sent) => return Ok(sent),
            ControlFlow::Continue(Written::Done(stored)) => {
                let shown = stored.shown(zone).ok_or(Trouble::Later)?;
                return Ok(Sent::Stored(stored, shown));
            }
            ControlFlow::Continue(_) => {}
        }
    }

    Err(Trouble::Later)
}

/// Brings back the deleted event that holds our id.
async fn revive(
    calendar: &Calendar,
    event: &Event,
    there: &GoogleEvent,
    zone: &TimeZone,
) -> Result<ControlFlow<Sent, Written>, Trouble> {
    let mut fields = differences(event, None, zone);
    fields.insert("status".into(), json!("confirmed"));

    Ok(match calendar.patch(there, fields).await {
        Ok(Written::Done(back)) if !back.is_cancelled() => ControlFlow::Continue(Written::Done(back)),
        Ok(Written::Moved) => ControlFlow::Continue(Written::Moved),
        Ok(_) | Err(Trouble::Refused(_)) => ControlFlow::Break(Sent::Spent),
        Err(trouble) => return Err(trouble),
    })
}

/// Changes or deletes Google's copy, unless that copy is the one to keep.
async fn write_over(
    calendar: &Calendar,
    event: &Event,
    there: GoogleEvent,
    zone: &TimeZone,
) -> Result<ControlFlow<Sent, Written>, Trouble> {
    let Some(shown) = there.shown(zone) else {
        return Ok(ControlFlow::Break(Sent::Vanished));
    };
    if let Winner::Theirs(notice) = winner(event, &there, &shown) {
        return Ok(ControlFlow::Break(Sent::KeptTheirs(Box::new(there), shown, notice)));
    }

    let delete = event.push == Some(PendingPush::Delete);
    let written = if delete {
        calendar.delete(&there).await
    } else {
        let fields = differences(event, Some(&shown), zone);
        if fields.is_empty() {
            return Ok(ControlFlow::Break(Sent::Stored(Box::new(there), shown)));
        }
        calendar.patch(&there, fields).await
    };

    Ok(match written {
        Ok(Written::Gone) if delete => ControlFlow::Break(Sent::Deleted),
        Err(Trouble::Refused(status)) => {
            tracing::warn!(status, "Google did not accept a change to an event it has");
            ControlFlow::Break(Sent::KeptTheirs(Box::new(there), shown, Some(Notice::Refused)))
        }
        other => ControlFlow::Continue(other?),
    })
}

enum Winner {
    Ours,
    /// With what the person must be told.
    Theirs(Option<Notice>),
}

/// BR-GOO-06: the etag tells whether Google's copy changed since we last saw it, and the print we left there whether it
/// changed since we last wrote it.
fn winner(event: &Event, there: &GoogleEvent, shown: &Shown) -> Winner {
    let theirs = print(&shown.title, shown.starts_at, shown.ends_at);
    let ours = print_of(event);
    let same = event.push != Some(PendingPush::Delete) && ours == theirs;
    let ours_unchanged = event.push != Some(PendingPush::Delete) && there.last_print() == Some(&ours);

    if shown.editable && (event.google_etag.as_ref() == Some(&there.etag) || there.last_print() == Some(&theirs)) {
        return Winner::Ours;
    }

    Winner::Theirs((!same && !ours_unchanged).then_some(Notice::ChangedOnBothSides))
}

/// Stores the outcome. A change the person made while we were sending stays waiting, and is settled by the next step.
async fn store(account: &GoogleAccount, was: &Event, sent: Sent) -> Result<Option<Notice>, Halt> {
    let done = db::transaction(async |_| {
        if fence(account).await?.is_none() {
            return Ok(None);
        }
        let Some(event) = lock(was.id).await? else {
            return Ok(Some(None));
        };

        Ok(Some(settle(event, was, &sent).await?))
    })
    .await?;

    done.ok_or(Halt::LeaseLost)
}

async fn settle(mut event: Event, was: &Event, sent: &Sent) -> laravel::Result<Option<Notice>> {
    let untouched = (
        &event.title,
        event.starts_at,
        event.ends_at,
        event.deleted_at,
        event.push,
    ) == (&was.title, was.starts_at, was.ends_at, was.deleted_at, was.push);

    match sent {
        Sent::Stored(there, shown) => synced::record_sent(&mut event, &there.etag, shown, untouched).await?,
        _ if !untouched => {}
        Sent::KeptTheirs(there, shown, notice) => {
            synced::follow(&mut event, shown, &there.etag).await?;
            return Ok(*notice);
        }
        Sent::Deleted => synced::record_deleted(&mut event).await?,
        Sent::Vanished => {
            synced::follow_deletion(event).await?;
            return Ok((was.push != Some(PendingPush::Delete)).then_some(Notice::DeletedThere));
        }
        Sent::Spent => synced::replace_google_id(&mut event).await?,
    }

    Ok(None)
}
