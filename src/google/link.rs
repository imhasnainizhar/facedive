//! What connecting, disconnecting and a new time zone do to the rows. Every transaction that writes both takes the
//! account before the events, as the sync does.

use laravel::db;
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::oauth::Grant;
use crate::models::{GoogleAccount, User};
use crate::planner::synced;

pub async fn is_connected(user_id: Uuid) -> laravel::Result<bool> {
    GoogleAccount::query()
        .filter(GoogleAccount::user_id.eq(user_id))
        .exists()
        .await
}

async fn lock(user_id: Uuid) -> laravel::Result<Option<GoogleAccount>> {
    GoogleAccount::query()
        .filter(GoogleAccount::user_id.eq(user_id))
        .lock_for_update()
        .first()
        .await
}

/// Stores new access. Connecting the same Google account again goes on where it was; another one starts from nothing,
/// and the answer is then the old access, to be given back.
pub async fn connect(user: &User, grant: &Grant) -> laravel::Result<Option<String>> {
    db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let mut replaced = None;

        if let Some(mut account) = lock(user.id).await? {
            if account.google_sub == grant.sub {
                update!(account {
                    email: &grant.email,
                    access_token: &grant.access,
                    refresh_token: &grant.refresh,
                    expires_at: grant.expires_at,
                    trouble: None,
                    sync_at: now,
                    lease_until: None::<Timestamp>,
                })
                .await?;

                return Ok(None);
            }

            replaced = Some(account.refresh_token.to_string());
            remove(account).await?;
        }

        create!(GoogleAccount {
            user_id: user.id,
            google_sub: &grant.sub,
            email: &grant.email,
            access_token: &grant.access,
            refresh_token: &grant.refresh,
            expires_at: grant.expires_at,
            sync_at: now,
        })
        .await?;

        Ok(replaced)
    })
    .await
}

/// Removes the connection and Google's events (BR-GOO-10), and answers with the access to give back.
pub async fn disconnect(user: &User) -> laravel::Result<Option<String>> {
    db::transaction(async |_| {
        let Some(account) = lock(user.id).await? else {
            return Ok(None);
        };
        let refresh = account.refresh_token.to_string();
        remove(account).await?;

        Ok(Some(refresh))
    })
    .await
}

async fn remove(account: GoogleAccount) -> laravel::Result<()> {
    synced::forget_google(account.user_id).await?;
    account.delete().await?;

    Ok(())
}

/// Makes the next sync come with the next tick.
pub async fn wake(user_id: Uuid) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    update!(GoogleAccount::query().filter(GoogleAccount::user_id.eq(user_id) & GoogleAccount::sync_at.gt(now)) {
        sync_at: now,
    })
    .await?;

    Ok(())
}

/// Moves the all-day events to the same dates in the person's new zone, and reads everything from Google again. A sync
/// that is under way still works in the old zone: taking its lease away makes it write nothing more.
pub async fn rezone(user: &User, old_zone: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        if let Some(mut account) = lock(user.id).await? {
            update!(account {
                sync_token: None::<String>,
                sync_at: laravel::now().timestamp(),
                lease_until: None::<Timestamp>,
            })
            .await?;
        }

        synced::rezone_all_day(user, old_zone).await
    })
    .await
}
