//! Push our waiting changes, then pull what changed: who is due, and what wins. A step holds a lease on the account, and
//! stores nothing once the lease is not its own any more: the person may have disconnected or moved to another time zone.
//! No call to Google is made inside a transaction.

mod pull;
mod push;

use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::task;
use laravel::time::Timestamp;
use tokio::sync::Semaphore;

use super::calendar::{Calendar, Shown};
use super::notices::{self, Notice};
use super::{Trouble, oauth};
use crate::config::integrations::Integrations;
use crate::models::{ConnectionTrouble, Event, EventSource, GoogleAccount, User};
use crate::planner;

const STEP_SECONDS: i64 = 120;
const LEASE_SECONDS: i64 = 150;
/// How often a calendar is read when nobody has Facedive open.
const EVERY_MINUTES: i64 = 15;
/// The soonest next step after Google did not answer.
const PAUSE_MINUTES: i64 = 1;
/// An access token is renewed when it has less than this left, which is longer than a step.
const RENEW_MINUTES: i64 = 5;

const _: () = assert!(STEP_SECONDS < LEASE_SECONDS && STEP_SECONDS < RENEW_MINUTES * 60);

/// How many calendars this process syncs at once.
static WORKERS: Semaphore = Semaphore::const_new(8);

/// How a step ended, which decides when the next one comes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Synced,
    NoAnswer,
    AccessLost,
    /// The person is not on Pro at the moment.
    Rested,
}

/// Why a step stopped before its end.
enum Halt {
    Trouble(Trouble),
    /// The lease is no longer ours: whatever took it goes on from here.
    LeaseLost,
    Failed(laravel::Error),
}

impl From<Trouble> for Halt {
    fn from(trouble: Trouble) -> Self {
        Halt::Trouble(trouble)
    }
}

impl From<laravel::Error> for Halt {
    fn from(error: laravel::Error) -> Self {
        Halt::Failed(error)
    }
}

/// One tick: every account whose `sync_at` has passed. The steps run in the background.
pub async fn tick() -> laravel::Result<()> {
    if laravel::config().section::<Integrations>().google().is_none() {
        return Ok(());
    }

    while let Ok(worker) = WORKERS.try_acquire() {
        let Some(account) = lease_next().await? else {
            break;
        };

        task::background(async move {
            let _worker = worker;
            let mut next = Some(account);
            while let Some(account) = next {
                // A step that takes too long keeps its lease, which is its pause; what it already stored stands.
                task::timeout(STEP_SECONDS.seconds(), step(account)).await??;
                next = lease_next().await?;
            }

            Ok(())
        })?;
    }

    Ok(())
}

/// Takes the lease of the account that has waited longest, or `None` when nothing is due.
pub async fn lease_next() -> laravel::Result<Option<GoogleAccount>> {
    db::transaction(async |_| {
        let now = now();
        let Some(mut account) = GoogleAccount::query()
            .filter(GoogleAccount::sync_at.le(now) & GoogleAccount::trouble.is_null())
            .filter(GoogleAccount::lease_until.is_null() | GoogleAccount::lease_until.le(now))
            .order_by(GoogleAccount::sync_at)
            .lock_for_update()
            .skip_locked()
            .first()
            .await?
        else {
            return Ok(None);
        };

        update!(account {
            lease_until: Some(now + LEASE_SECONDS.seconds())
        })
        .await?;

        Ok(Some(account))
    })
    .await
}

/// Syncs one leased account.
pub async fn step(mut account: GoogleAccount) -> laravel::Result<()> {
    let outcome = match User::find(account.user_id).await? {
        // Google Calendar is part of Pro: a person who left it keeps the connection, which rests.
        Some(user) if !user.limits_on() => sync(&mut account).await,
        _ => return finish(&account, End::Rested).await,
    };

    let end = match outcome {
        Ok(()) => End::Synced,
        Err(Halt::Trouble(Trouble::AccessLost | Trouble::Unauthorized)) => End::AccessLost,
        Err(Halt::Trouble(trouble)) => {
            if let Trouble::Refused(status) = trouble {
                tracing::error!(status, "Google refused to give a calendar");
            }
            End::NoAnswer
        }
        Err(Halt::LeaseLost) => return Ok(()),
        Err(Halt::Failed(error)) => return Err(error),
    };

    finish(&account, end).await
}

/// A token that Google stops accepting before its time is renewed once.
async fn sync(account: &mut GoogleAccount) -> Result<(), Halt> {
    let renewed = account.expires_at <= now() + RENEW_MINUTES.minutes();
    if renewed {
        renew(account).await?;
    }

    match push_and_pull(account).await {
        Err(Halt::Trouble(Trouble::Unauthorized)) if !renewed => {
            renew(account).await?;
            push_and_pull(account).await
        }
        outcome => outcome,
    }
}

async fn push_and_pull(account: &GoogleAccount) -> Result<(), Halt> {
    let calendar = Calendar {
        access: account.access_token.to_string(),
    };

    push::push(account, &calendar).await?;
    pull::pull(account, &calendar).await
}

async fn renew(account: &mut GoogleAccount) -> Result<(), Halt> {
    let fresh = oauth::refresh(&account.refresh_token).await?;

    let stored = db::transaction(async |_| {
        let Some(mut held) = fence(account).await? else {
            return Ok(None);
        };
        update!(held {
            access_token: &fresh.access,
            expires_at: fresh.expires_at
        })
        .await?;
        if let Some(refresh) = &fresh.refresh {
            update!(held { refresh_token: refresh }).await?;
        }

        Ok(Some(held))
    })
    .await?;
    *account = stored.ok_or(Halt::LeaseLost)?;

    Ok(())
}

/// The account, locked until the transaction ends, or `None` when this step's lease was taken away.
async fn fence(account: &GoogleAccount) -> laravel::Result<Option<GoogleAccount>> {
    GoogleAccount::query()
        .filter(GoogleAccount::user_id.eq(account.user_id) & GoogleAccount::lease_until.eq(account.lease_until))
        .lock_for_update()
        .first()
        .await
}

async fn finish(account: &GoogleAccount, end: End) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(mut held) = fence(account).await? else {
            return Ok(());
        };
        let now = now();
        let regular = now + EVERY_MINUTES.minutes();
        // A change made while this step was at work has waited long enough.
        let waiting = push::soonest(account.user_id).await?.unwrap_or(regular);
        let earliest = match end {
            End::Synced => now,
            End::NoAnswer | End::AccessLost => now + PAUSE_MINUTES.minutes(),
            End::Rested => regular,
        };

        update!(held {
            sync_at: waiting.min(regular).max(earliest),
            lease_until: None::<Timestamp>,
            trouble: (end == End::AccessLost).then_some(ConnectionTrouble::AccessLost),
        })
        .await?;
        if end == End::Synced {
            update!(held { synced_at: Some(now) }).await?;
        }

        Ok(())
    })
    .await
}

/// Makes our row what Google's event shows.
async fn take(event: &mut Event, shown: &Shown, etag: &str) -> laravel::Result<()> {
    update!(event {
        title: &shown.title,
        starts_at: shown.starts_at,
        ends_at: shown.ends_at,
        all_day: shown.all_day,
        editable: shown.editable,
        google_link: shown.link.clone(),
        google_etag: Some(etag.to_owned()),
        push: None,
        push_tries: 0,
        deleted_at: None::<Timestamp>,
    })
    .await
}

/// Follows a deletion in Google. One of ours stays in the trash like any other deleted event.
async fn drop_event(mut event: Event) -> laravel::Result<()> {
    if event.source == EventSource::Google {
        return event.delete().await.map(drop);
    }

    let deleted_at = event.deleted_at.unwrap_or_else(now);
    update!(event {
        push: None,
        push_tries: 0,
        google_etag: None::<String>,
        google_link: None::<String>,
        deleted_at: Some(deleted_at),
    })
    .await
}

async fn tell(account: &GoogleAccount, notice: Notice, title: &str) -> laravel::Result<()> {
    notices::leave(account.user_id, notice.about(title)).await
}

async fn zone_of(account: &GoogleAccount) -> laravel::Result<laravel::time::tz::TimeZone> {
    let user = User::find(account.user_id).await?.or_abort(404)?;

    Ok(planner::zone(&user))
}

/// As exact as the database stores it, so a lease that was read back equals the one that was written.
fn now() -> Timestamp {
    let now = laravel::now().timestamp();

    Timestamp::from_microsecond(now.as_microsecond()).unwrap_or(now)
}
