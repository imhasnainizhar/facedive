//! From Google to our rows. A row with a change of ours waiting is left alone: sending that change looks at Google's
//! copy and settles whose version stays.

use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;

use super::{Halt, fence, now, zone_of};
use crate::google::calendar::{Calendar, Changes, GoogleEvent, Shown};
use crate::models::{Event, EventSource, GoogleAccount};
use crate::planner::synced;

/// BR-GOO-01.
const BACK_DAYS: i64 = 30;
const AHEAD_DAYS: i64 = 365;
/// The window moves with the days, so everything is read again this often.
const FULL_EVERY_DAYS: i64 = 7;

type Window = (Timestamp, Timestamp);

pub(super) async fn pull(account: &GoogleAccount, calendar: &Calendar) -> Result<(), Halt> {
    let now = now();
    let window = (now - (BACK_DAYS * 24).hours(), now + (AHEAD_DAYS * 24).hours());

    let recent = account
        .full_sync_at
        .is_some_and(|at| at > now - (FULL_EVERY_DAYS * 24).hours());
    let since = match account.sync_token.as_deref().filter(|_| recent) {
        Some(token) => calendar.read_since(token).await?,
        None => None,
    };
    let full = since.is_none();
    let changes = match since {
        Some(changes) => changes,
        None => calendar.read_window(window).await?,
    };

    let doubtful = doubtful(account, &changes, full.then_some(window)).await?;
    let mut found: HashMap<String, Option<GoogleEvent>> = changes
        .items
        .into_iter()
        .map(|item| (item.id.clone(), Some(item)))
        .collect();
    for id in doubtful {
        let there = calendar.get(&id).await?;
        found.insert(id, there);
    }

    store(account, &found, changes.sync_token, full, window).await
}

/// Our own events that Google seems to have deleted. It may also have moved them out of the window or made a series of
/// them, so each is asked for before anything of the person's is removed.
async fn doubtful(account: &GoogleAccount, changes: &Changes, full: Option<Window>) -> laravel::Result<Vec<String>> {
    let listed: HashSet<&str> = changes
        .items
        .iter()
        .filter(|item| !item.is_cancelled())
        .map(|item| item.id.as_str())
        .collect();
    let suspects: HashSet<&str> = changes
        .items
        .iter()
        .flat_map(|item| {
            let cancelled = item.is_cancelled().then_some(item.id.as_str());
            [cancelled, item.recurring_event_id.as_deref()]
        })
        .flatten()
        .collect();

    let mut ours = Event::query()
        .filter(Event::user_id.eq(account.user_id) & Event::source.eq(EventSource::Own))
        .filter(Event::deleted_at.is_null() & Event::push.is_null() & Event::google_etag.is_not_null());
    if full.is_none() {
        ours = ours.filter(Event::google_id.is_in(suspects.iter().map(|id| (*id).to_owned())));
    }

    Ok(ours
        .get()
        .await?
        .into_iter()
        .filter_map(|event| {
            let id = event.google_id?;
            let missing = full.is_some_and(|window| {
                !listed.contains(id.as_str()) && is_inside(event.starts_at, event.ends_at, window)
            });

            (missing || suspects.contains(id.as_str())).then_some(id)
        })
        .collect())
}

fn is_inside(starts_at: Timestamp, ends_at: Timestamp, (from, to): Window) -> bool {
    ends_at > from && starts_at < to
}

/// Stores all of it with the new sync token in one transaction, so a step that dies is done again from the old token.
async fn store(
    account: &GoogleAccount,
    found: &HashMap<String, Option<GoogleEvent>>,
    sync_token: Option<String>,
    full: bool,
    window: Window,
) -> Result<(), Halt> {
    let stored = db::transaction(async |_| {
        let Some(mut held) = fence(account).await? else {
            return Ok(None);
        };
        // Read with the account locked: a person who changes their zone locks it too.
        let zone = zone_of(account).await?;

        // Google may name a deleted series alone; its days are `<series>_<moment>`. UNVERIFIED with real Google, so the
        // weekly full read stays.
        let series = found
            .iter()
            .filter(|(_, item)| item.as_ref().is_some_and(GoogleEvent::is_cancelled))
            .map(|(id, _)| Event::google_id.starts_with(format!("{id}_")));
        let mut rows = Event::query().filter(Event::user_id.eq(account.user_id) & Event::google_id.is_not_null());
        if !full {
            let named = Event::google_id.is_in(found.keys().cloned());
            rows = rows.filter(series.fold(named, |wanted, day| wanted | day));
        }
        let mut rows: HashMap<String, Event> = rows
            .order_by(Event::id)
            .lock_for_update()
            .get()
            .await?
            .into_iter()
            .filter_map(|event| Some((event.google_id.clone()?, event)))
            // The query's prefix also matches a series split off from the deleted one, `<series>_R<date>`: it stays.
            .filter(|(id, _)| full || found.contains_key(id) || is_day_of_cancelled(id, found))
            .collect();

        for (id, item) in found {
            apply(account.user_id, id, rows.remove(id), item.as_ref(), &zone, window).await?;
        }

        // Left over: the days of a deleted series, or what a full reading did not name. Of the latter, Google's events
        // are gone or outside the window; our own were asked for one by one.
        for event in rows.into_values() {
            if event.push.is_none() && (!full || event.source == EventSource::Google) {
                leave(event).await?;
            }
        }
        if full {
            update!(held {
                full_sync_at: Some(now())
            })
            .await?;
        }
        update!(held { sync_token }).await?;

        Ok(Some(()))
    })
    .await?;

    stored.ok_or(Halt::LeaseLost)
}

/// Whether `id` is `<series>_<date>` of a series that Google named as deleted.
fn is_day_of_cancelled(id: &str, found: &HashMap<String, Option<GoogleEvent>>) -> bool {
    id.rsplit_once('_').is_some_and(|(series, date)| {
        date.starts_with(|first: char| first.is_ascii_digit())
            && found
                .get(series)
                .is_some_and(|item| item.as_ref().is_some_and(GoogleEvent::is_cancelled))
    })
}

/// What one id of a reading does to the row that has it, if any.
async fn apply(
    user_id: Uuid,
    id: &str,
    row: Option<Event>,
    item: Option<&GoogleEvent>,
    zone: &TimeZone,
    window: Window,
) -> laravel::Result<()> {
    let shown = item.and_then(|item| Some((item, item.shown(zone)?)));

    match (row, shown) {
        (Some(event), _) if event.push.is_some() => {}
        (Some(mut event), Some((item, shown))) if follows(&event, &shown, window) => {
            if !is_same(&event, item, &shown) {
                synced::follow(&mut event, &shown, &item.etag).await?;
            }
        }
        (Some(event), _) => leave(event).await?,
        (None, Some((item, shown))) if is_inside(shown.starts_at, shown.ends_at, window) => {
            synced::add(user_id, id, &item.etag, shown).await?;
        }
        (None, _) => {}
    }

    Ok(())
}

/// An event of ours is followed wherever it goes; Google's only inside the window.
fn follows(event: &Event, shown: &Shown, window: Window) -> bool {
    event.source == EventSource::Own || is_inside(shown.starts_at, shown.ends_at, window)
}

/// An event already in the trash stays there as it is: Undo may still bring it back.
async fn leave(event: Event) -> laravel::Result<()> {
    if event.deleted_at.is_some() {
        return Ok(());
    }

    synced::follow_deletion(event).await
}

/// The etag alone does not tell: in a new time zone the same all-day event has other moments.
fn is_same(event: &Event, item: &GoogleEvent, shown: &Shown) -> bool {
    event.deleted_at.is_none()
        && event.google_etag.as_ref() == Some(&item.etag)
        && (event.starts_at, event.ends_at) == (shown.starts_at, shown.ends_at)
}
