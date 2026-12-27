//! What connecting, disconnecting and a new time zone do to the rows. Every transaction that writes both takes the
//! account before the events, as the sync does. Nothing here needs a stored token to be readable: after a lost
//! `APP_KEY` the person can still disconnect or connect again.

use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{cache, crypt, db};

use super::oauth::{self, Grant};
use super::sync::refused_since;
use crate::models::{ConnectionTrouble, GoogleAccount, User};
use crate::planner::synced;

pub async fn is_connected(user_id: Uuid) -> laravel::Result<bool> {
    GoogleAccount::query()
        .filter(GoogleAccount::user_id.eq(user_id))
        .exists()
        .await
}

pub async fn is_unavailable(user_id: Uuid) -> laravel::Result<bool> {
    GoogleAccount::query()
        .filter(GoogleAccount::user_id.eq(user_id) & GoogleAccount::trouble.eq(ConnectionTrouble::Unavailable))
        .exists()
        .await
}

/// Locks the person's account until the transaction ends, and answers with whose it is at Google.
async fn lock(user_id: Uuid) -> laravel::Result<Option<String>> {
    GoogleAccount::query()
        .filter(GoogleAccount::user_id.eq(user_id))
        .lock_for_update()
        .value(GoogleAccount::google_sub)
        .await
}

/// `None` when the stored token was sealed with a key this installation no longer has.
async fn opened(user_id: Uuid, column: &str) -> laravel::Result<Option<String>> {
    let sealed: Option<String> = db::table("google_accounts")
        .filter(db::col("user_id").eq(user_id))
        .value(column)
        .await?;

    Ok(sealed.and_then(|sealed| crypt::decrypt_string(&sealed).ok()))
}

pub async fn is_readable(user_id: Uuid) -> laravel::Result<bool> {
    Ok(opened(user_id, "access").await?.is_some() && opened(user_id, "refresh").await?.is_some())
}

/// Google takes access back by person and app, so a token is given back only when no stored connection, of this account
/// or another, is the same Google person's.
pub async fn give_back(sub: &str, token: &str) -> laravel::Result<()> {
    let stored = GoogleAccount::query()
        .filter(GoogleAccount::google_sub.eq(sub))
        .exists()
        .await?;
    if !stored {
        oauth::revoke(token).await;
    }

    Ok(())
}

/// Stores new access. Connecting the same Google account again goes on where it was; another one starts from nothing,
/// and the old access is given back.
pub async fn connect(user: &User, grant: &Grant) -> laravel::Result<()> {
    cache::forget(&refused_since(user.id)).await?;

    let replaced = db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let mut replaced = None;

        if let Some(sub) = lock(user.id).await? {
            if sub == grant.sub {
                update!(GoogleAccount::query().filter(GoogleAccount::user_id.eq(user.id)) {
                    email: &grant.email,
                    access_token: &grant.access,
                    refresh_token: &grant.refresh,
                    expires_at: grant.expires_at,
                    trouble: None,
                    next_sync_at: now,
                    lease_until: None::<Timestamp>,
                })
                .await?;

                return Ok(None);
            }

            replaced = opened(user.id, "refresh").await?.map(|token| (sub, token));
            remove(user.id).await?;
        }

        create!(GoogleAccount {
            user_id: user.id,
            google_sub: &grant.sub,
            email: &grant.email,
            access_token: &grant.access,
            refresh_token: &grant.refresh,
            expires_at: grant.expires_at,
            next_sync_at: now,
        })
        .await?;

        Ok(replaced)
    })
    .await?;

    if let Some((sub, token)) = replaced {
        give_back(&sub, &token).await?;
    }

    Ok(())
}

/// Removes the connection and Google's events (BR-GOO-10), and gives the access back.
pub async fn disconnect(user: &User) -> laravel::Result<()> {
    let removed = db::transaction(async |_| {
        let Some(sub) = lock(user.id).await? else {
            return Ok(None);
        };
        let token = opened(user.id, "refresh").await?;
        remove(user.id).await?;

        Ok(token.map(|token| (sub, token)))
    })
    .await?;

    if let Some((sub, token)) = removed {
        give_back(&sub, &token).await?;
    }

    Ok(())
}

async fn remove(user_id: Uuid) -> laravel::Result<()> {
    synced::forget_google(user_id).await?;
    GoogleAccount::query()
        .filter(GoogleAccount::user_id.eq(user_id))
        .delete()
        .await?;

    Ok(())
}

/// Pulls the next step forward to now; during a step, `sync::finish` sees it and ends due again.
pub async fn wake(user_id: Uuid) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    update!(GoogleAccount::query().filter(GoogleAccount::user_id.eq(user_id) & GoogleAccount::next_sync_at.gt(now)) {
        next_sync_at: now,
    })
    .await?;

    Ok(())
}

/// Moves the all-day events to the same dates in the person's new zone, and reads everything from Google again. A sync
/// that is under way still works in the old zone: taking its lease away makes it write nothing more.
pub async fn rezone(user: &User, old_zone: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        update!(GoogleAccount::query().filter(GoogleAccount::user_id.eq(user.id)) {
            sync_token: None::<String>,
            next_sync_at: laravel::now().timestamp(),
            lease_until: None::<Timestamp>,
        })
        .await?;

        synced::rezone_all_day(user, old_zone).await
    })
    .await
}
