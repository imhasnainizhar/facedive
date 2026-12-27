//! From our waiting changes to Google.

use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use serde_json::json;

use super::{Halt, drop_event, fence, now, take, tell, zone_of};
use crate::google::Trouble;
use crate::google::calendar::{Calendar, GoogleEvent, Shown, Written, differences, print, print_of};
use crate::google::notices::Notice;
use crate::models::{Event, EventSource, GoogleAccount, PendingPush};

/// How long a change waits after its first, second, third and every later try.
const WAIT_MINUTES: [i64; 4] = [1, 5, 15, 60];
/// How many changes one step sends, so that the first copy of a full calendar does not hold up reading.
const MOST: usize = 50;
/// How often one change is tried again at once because Google's copy moved in between.
const LAPS: usize = 3;

/// What came of sending one change.
enum Sent {
    /// Google's copy shows our event.
    Stored(Box<GoogleEvent>, Shown),
    /// Google's version stays, with what the person must be told.
    Googles(Box<GoogleEvent>, Shown, Option<Notice>),
    /// Deleted there, as asked.
    Deleted,
    /// It was deleted in Google, or shown there in a way we do not copy.
    Vanished,
    /// The id belongs to a deleted event that Google does not bring back.
    Spent,
}

/// Sends every change whose time has come. A change that Google refuses does not hold up the others.
pub(super) async fn push(account: &GoogleAccount, calendar: &Calendar) -> Result<(), Halt> {
    adopt(account).await?;

    let now = now();
    let due = waiting(account.user_id)
        .await?
        .into_iter()
        .filter(|event| next_try(event) <= now)
        .take(MOST);

    for event in due {
        match push_one(account, calendar, event.id).await {
            Err(Halt::Trouble(Trouble::Refused(status))) => {
                tracing::error!(status, event = %event.id, "Google refused an event");
            }
            // Google looked at nothing, so this try does not count: it is done again with the new token.
            Err(halt @ Halt::Trouble(Trouble::Unauthorized)) => {
                update!(Event::query().filter(Event::id.eq(event.id)) { push_tries: 0 }).await?;
                return Err(halt);
            }
            other => other?,
        }
    }

    Ok(())
}

/// When the next waiting change is due.
pub(super) async fn soonest(user_id: Uuid) -> laravel::Result<Option<Timestamp>> {
    Ok(waiting(user_id).await?.iter().map(next_try).min())
}

async fn waiting(user_id: Uuid) -> laravel::Result<Vec<Event>> {
    Event::query()
        .filter(Event::user_id.eq(user_id) & Event::push.is_not_null())
        .order_by(Event::updated_at)
        .get()
        .await
}

/// `updated_at` is the moment of the last try, or of a change made since, which also sets the tries to 0.
fn next_try(event: &Event) -> Timestamp {
    match usize::try_from(event.push_tries) {
        Ok(tries) if tries > 0 => event.updated_at + WAIT_MINUTES[tries.min(WAIT_MINUTES.len()) - 1].minutes(),
        _ => Timestamp::UNIX_EPOCH,
    }
}

/// Our own events from today on that this Google account has not had yet (BR-GOO-02): those from before connecting, and
/// one that was being made while the person connected.
async fn adopt(account: &GoogleAccount) -> Result<(), Halt> {
    let zone = zone_of(account).await?;
    let today = now()
        .to_zoned_datetime(zone)
        .start_of_day()
        .map_err(laravel::Error::from)?;

    db::transaction(async |_| {
        if fence(account).await?.is_none() {
            return Ok(None);
        }

        update!(Event::query().filter(
            Event::user_id.eq(account.user_id)
                & Event::source.eq(EventSource::Own)
                & Event::deleted_at.is_null()
                & Event::google_etag.is_null()
                & Event::push.is_null()
                & Event::ends_at.gt(today.timestamp())
        ) {
            push: Some(PendingPush::Create),
            push_tries: 0,
        })
        .await?;

        Ok(Some(()))
    })
    .await?
    .ok_or(Halt::LeaseLost)
}

async fn push_one(account: &GoogleAccount, calendar: &Calendar, id: Uuid) -> Result<(), Halt> {
    let Some((event, never_sent)) = begin(account, id).await? else {
        return Ok(());
    };
    let zone = zone_of(account).await?;
    let sent = send(calendar, &event, never_sent, &zone).await?;

    if let Some(notice) = store(account, &event, sent).await? {
        tell(account, notice, &event.title).await?;
    }

    Ok(())
}

/// Notes the try and the id before anything is sent, so that whatever happens next, the event keeps one id in Google
/// (BR-GOO-07). `true` when nothing can have reached Google under that id.
async fn begin(account: &GoogleAccount, id: Uuid) -> Result<Option<(Event, bool)>, Halt> {
    db::transaction(async |_| {
        if fence(account).await?.is_none() {
            return Ok(None);
        }
        let Some(mut event) = lock(id).await?.filter(|event| event.push.is_some()) else {
            return Ok(Some(None));
        };
        let never_sent = event.google_id.is_none();
        let google_id = event.google_id.clone().unwrap_or_else(|| event.id.simple().to_string());

        update!(event {
            google_id: Some(google_id),
            push_tries: event.push_tries.saturating_add(1),
            copied: event.source == EventSource::Own,
        })
        .await?;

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

        let written = match there {
            None if push == PendingPush::Delete => return Ok(Sent::Deleted),
            None if push == PendingPush::Change => return Ok(Sent::Vanished),
            None => calendar.insert(id, differences(event, None, zone)).await?,

            Some(there) if there.is_cancelled() => match push {
                PendingPush::Delete => return Ok(Sent::Deleted),
                PendingPush::Change => return Ok(Sent::Vanished),
                PendingPush::Create => {
                    let mut fields = differences(event, None, zone);
                    fields.insert("status".into(), json!("confirmed"));

                    match calendar.patch(&there, fields).await {
                        Ok(Written::Done(back)) if !back.is_cancelled() => Written::Done(back),
                        Ok(Written::Moved) => Written::Moved,
                        Ok(_) | Err(Trouble::Refused(_)) => return Ok(Sent::Spent),
                        Err(trouble) => return Err(trouble),
                    }
                }
            },

            Some(there) => {
                let Some(shown) = there.shown(zone) else {
                    return Ok(Sent::Vanished);
                };
                if let Some(notice) = googles_wins(event, &there, &shown) {
                    return Ok(Sent::Googles(Box::new(there), shown, notice));
                }

                let written = if push == PendingPush::Delete {
                    calendar.delete(&there).await
                } else {
                    let fields = differences(event, Some(&shown), zone);
                    if fields.is_empty() {
                        return Ok(Sent::Stored(Box::new(there), shown));
                    }
                    calendar.patch(&there, fields).await
                };

                match written {
                    Ok(Written::Gone) if push == PendingPush::Delete => return Ok(Sent::Deleted),
                    Err(Trouble::Refused(status)) => {
                        tracing::warn!(status, "Google did not accept a change to an event it has");
                        return Ok(Sent::Googles(Box::new(there), shown, Some(Notice::Refused)));
                    }
                    other => other?,
                }
            }
        };

        if let Written::Done(stored) = written {
            let shown = stored.shown(zone).ok_or(Trouble::Later)?;
            return Ok(Sent::Stored(stored, shown));
        }
    }

    Err(Trouble::Later)
}

/// BR-GOO-06: `Some` when Google's version stays, holding what the person must be told. The etag tells whether Google's
/// copy changed since we last saw it, and the print we left there whether it changed since we last wrote it.
fn googles_wins(event: &Event, there: &GoogleEvent, shown: &Shown) -> Option<Option<Notice>> {
    let theirs = print(&shown.title, shown.starts_at, shown.ends_at);
    let ours = print_of(event);
    let same = event.push != Some(PendingPush::Delete) && ours == theirs;
    let ours_unchanged = event.push != Some(PendingPush::Delete) && there.last_print() == Some(&ours);

    if shown.editable && (event.google_etag.as_ref() == Some(&there.etag) || there.last_print() == Some(&theirs)) {
        return None;
    }

    Some((!same && !ours_unchanged).then_some(Notice::ChangedOnBothSides))
}

/// Stores the outcome. A change the person made while we were sending stays waiting, and is settled by the next step.
async fn store(account: &GoogleAccount, was: &Event, sent: Sent) -> Result<Option<Notice>, Halt> {
    let done = db::transaction(async |_| {
        if fence(account).await?.is_none() {
            return Ok(None);
        }
        let Some(mut event) = lock(was.id).await? else {
            return Ok(Some(None));
        };
        let untouched = (
            &event.title,
            event.starts_at,
            event.ends_at,
            event.deleted_at,
            event.push,
        ) == (&was.title, was.starts_at, was.ends_at, was.deleted_at, was.push);

        let notice = match &sent {
            Sent::Stored(there, shown) => {
                update!(event {
                    google_etag: Some(there.etag.clone()),
                    google_link: shown.link.clone(),
                    editable: shown.editable,
                })
                .await?;
                if untouched {
                    update!(event {
                        push: None,
                        push_tries: 0
                    })
                    .await?;
                }
                None
            }
            _ if !untouched => None,
            Sent::Googles(there, shown, notice) => {
                take(&mut event, shown, &there.etag).await?;
                *notice
            }
            Sent::Deleted => {
                update!(event {
                    push: None,
                    push_tries: 0,
                    google_etag: None::<String>
                })
                .await?;
                None
            }
            Sent::Vanished => {
                let told = was.push != Some(PendingPush::Delete);
                drop_event(event).await?;
                told.then_some(Notice::DeletedThere)
            }
            Sent::Spent => {
                update!(event {
                    google_id: Some(uuid7().simple().to_string()),
                    google_etag: None::<String>,
                    push_tries: 0,
                })
                .await?;
                None
            }
        };

        Ok(Some(notice))
    })
    .await?;

    done.ok_or(Halt::LeaseLost)
}
