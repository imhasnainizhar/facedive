//! Push our waiting changes, then pull what changed: who is due, and what wins. A step holds a lease on the account, and
//! stores nothing once the lease is not its own any more: the person may have disconnected or moved to another time zone.
//! No call to Google is made inside a transaction.

mod pull;
mod push;

use laravel::model::update;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::task;
use laravel::time::Timestamp;
use laravel::{cache, db};
use tokio::sync::Semaphore;

use super::calendar::Calendar;
use super::notices::{self, Notice};
use super::{Trouble, link, oauth};
use crate::config::integrations::Integrations;
use crate::models::{ConnectionTrouble, GoogleAccount, User};
use crate::planner;

const STEP_SECONDS: i64 = 120;
const LEASE_SECONDS: i64 = 150;
/// How often a calendar is read when nobody has Facedive open.
const IDLE_SYNC_MINUTES: i64 = 15;
/// A 403 for a reason we do not know is said to be trouble once it has lasted this long.
const REFUSED_HOURS: i64 = 24;
/// No step comes sooner than this after Google did not answer, whoever wakes the account.
const PAUSE_MINUTES: i64 = 1;
const RENEW_MINUTES: i64 = 5;

const _: () = assert!(STEP_SECONDS < LEASE_SECONDS && STEP_SECONDS < RENEW_MINUTES * 60);

/// How many calendars this process syncs at once.
static WORKERS: Semaphore = Semaphore::const_new(8);

/// Decides when the next step comes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Synced,
    NoAnswer,
    AccessLost,
    Unavailable,
    NotOnPro,
}

enum Halt {
    Trouble(Trouble),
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
    while let Some((user_id, until)) = lease().await? {
        match GoogleAccount::find(user_id).await {
            // Without the lease, a new zone or a reconnect has taken it since, and the account is due anew.
            Ok(account) => {
                if let Some(account) = account.filter(|account| account.lease_until == Some(until)) {
                    return Ok(Some(account));
                }
            }
            Err(error) if link::is_readable(user_id).await? => return Err(error),
            // A token this installation cannot read must not stop everybody else.
            Err(_) => {
                update!(GoogleAccount::query().filter(GoogleAccount::user_id.eq(user_id)) {
                    trouble: Some(ConnectionTrouble::AccessLost),
                    lease_until: None::<Timestamp>,
                })
                .await?;
            }
        }
    }

    Ok(None)
}

/// Reads no token column, so it works for every row. `next_sync_at` is set to the lease's end: a wake during the step
/// moves it back, which `finish` sees.
async fn lease() -> laravel::Result<Option<(Uuid, Timestamp)>> {
    db::transaction(async |_| {
        let now = now();
        let retried = GoogleAccount::trouble.is_null() | GoogleAccount::trouble.eq(ConnectionTrouble::Unavailable);
        let Some(user_id) = GoogleAccount::query()
            .filter(GoogleAccount::next_sync_at.le(now) & retried)
            .filter(GoogleAccount::lease_until.is_null() | GoogleAccount::lease_until.le(now))
            .order_by(GoogleAccount::next_sync_at)
            .lock_for_update()
            .skip_locked()
            .value(GoogleAccount::user_id)
            .await?
        else {
            return Ok(None);
        };

        let until = now + LEASE_SECONDS.seconds();
        update!(GoogleAccount::query().filter(GoogleAccount::user_id.eq(user_id)) {
            lease_until: Some(until),
            next_sync_at: until,
        })
        .await?;

        Ok(Some((user_id, until)))
    })
    .await
}

pub async fn step(mut account: GoogleAccount) -> laravel::Result<()> {
    let outcome = match User::find(account.user_id).await? {
        // Google Calendar is part of Pro: a person who left it keeps the connection, which rests.
        Some(user) if !user.limits_on() => sync(&mut account).await,
        _ => {
            // Time on Basic is no part of how long Google has refused.
            cache::forget(&refused_since(account.user_id)).await?;
            return finish(&account, End::NotOnPro).await;
        }
    };

    let end = match outcome {
        Ok(()) => {
            cache::forget(&refused_since(account.user_id)).await?;
            End::Synced
        }
        Err(Halt::Trouble(Trouble::AccessLost | Trouble::Unauthorized)) => End::AccessLost,
        Err(Halt::Trouble(Trouble::Unavailable)) => {
            tracing::error!("the Google Calendar API is not enabled for GOOGLE_CLIENT_ID");
            End::Unavailable
        }
        Err(Halt::Trouble(trouble)) => {
            if let Trouble::Refused(status) = trouble {
                tracing::error!(status, "Google refused to give a calendar");
            }
            if trouble == Trouble::Refused(403) && is_lasting(account.user_id).await? {
                End::Unavailable
            } else {
                End::NoAnswer
            }
        }
        Err(Halt::LeaseLost) => return Ok(()),
        Err(Halt::Failed(error)) => return Err(error),
    };

    finish(&account, end).await
}

pub(super) fn refused_since(user_id: Uuid) -> String {
    format!("google:refused:{user_id}")
}

/// Notes the first refusal since the last sync that worked, and tells whether it is a day old (BR-EXT-03).
async fn is_lasting(user_id: Uuid) -> laravel::Result<bool> {
    let key = refused_since(user_id);
    let now = now();
    cache::add(&key, now, 30.days()).await?;
    let since: Option<Timestamp> = cache::get(&key).await?;

    Ok(since.is_some_and(|since| since + REFUSED_HOURS.hours() <= now))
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
        let regular = now + IDLE_SYNC_MINUTES.minutes();
        // A change made while this step was at work has waited long enough.
        let waiting = push::next_due_at(account.user_id).await?.unwrap_or(regular);
        let woken = held.next_sync_at <= now;
        let next_sync_at = match end {
            End::Synced if woken => now,
            End::NotOnPro => regular,
            _ => waiting.min(regular).max(now),
        };
        // A pause is a lease that nobody holds, so a wake does not cut it.
        let lease_until = match end {
            End::NoAnswer => Some(now + PAUSE_MINUTES.minutes()),
            End::Unavailable => Some(regular),
            End::Synced | End::AccessLost | End::NotOnPro => None,
        };
        let trouble = match end {
            End::AccessLost => Some(ConnectionTrouble::AccessLost),
            End::Unavailable => Some(ConnectionTrouble::Unavailable),
            End::NoAnswer => held.trouble,
            End::Synced | End::NotOnPro => None,
        };
        if end == End::Unavailable && held.trouble != trouble {
            notices::leave(account.user_id, notices::UNREACHABLE.to_owned()).await?;
        }

        update!(held {
            next_sync_at,
            lease_until,
            trouble
        })
        .await?;
        if end == End::Synced {
            update!(held { synced_at: Some(now) }).await?;
        }

        Ok(())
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
