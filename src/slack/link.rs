//! Which Slack person is which Facedive account (BR-SLK-04), and whether its workspace's access still works. Adding a
//! link, and finding that a workspace has none left, both hold its row, so a token is given back only when nobody uses it.

use laravel::model::{create, row, update};
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use laravel::{cache, crypt, db, task};

use super::oauth::{self, Grant};
use super::{AT_ONCE, plan};
use crate::models::{ConnectionTrouble, SlackLink, SlackWorkspace, User};

pub enum Connected {
    Yes,
    /// This Slack person belongs to another Facedive account.
    Taken,
}

/// The Facedive person behind a Slack person. The same person id in another workspace is someone else.
pub async fn person(team_id: &str, slack_user_id: &str) -> laravel::Result<Option<User>> {
    let Some(workspace) = SlackWorkspace::query()
        .filter(SlackWorkspace::team_id.eq(team_id))
        .first()
        .await?
    else {
        return Ok(None);
    };
    let Some(link) = SlackLink::query()
        .filter(SlackLink::workspace_id.eq(workspace.id) & SlackLink::slack_user_id.eq(slack_user_id))
        .first()
        .await?
    else {
        return Ok(None);
    };

    User::find(link.user_id).await
}

/// Stores the token and the link. Connecting again keeps the plan time, and brings everyone of the workspace back whose
/// access had stopped.
pub async fn connect(user: &User, grant: &Grant) -> laravel::Result<Connected> {
    let token = crypt::encrypt_string(&grant.token)?;
    let stored = db::transaction(async |_| {
        SlackWorkspace::upsert(
            row!([SlackWorkspace {
                id: uuid7(),
                team_id: &grant.team_id,
                team_name: &grant.team_name,
                bot_user_id: &grant.bot_user_id,
                token: &token,
                created_at: laravel::now().timestamp(),
            }]),
            [SlackWorkspace::team_id],
            (
                SlackWorkspace::team_name,
                SlackWorkspace::bot_user_id,
                SlackWorkspace::token,
            ),
        )
        .await?;
        let workspace = SlackWorkspace::query()
            .filter(SlackWorkspace::team_id.eq(&grant.team_id))
            .first()
            .await?
            .or_abort(404)?;
        update!(SlackLink::query().filter(SlackLink::workspace_id.eq(workspace.id)) { trouble: None }).await?;

        let Some(mut link) = lock(user.id).await? else {
            create!(SlackLink {
                user_id: user.id,
                workspace_id: workspace.id,
                slack_user_id: &grant.slack_user_id,
            })
            .await?;

            return Ok(None);
        };
        let left = (link.workspace_id != workspace.id).then_some(link.workspace_id);
        let plan_next_at = match link.plan_minute {
            Some(minute) => Some(plan::next_after_now(user, minute)?),
            None => None,
        };
        update!(link {
            workspace_id: workspace.id,
            slack_user_id: &grant.slack_user_id,
            plan_next_at,
            trouble: None,
        })
        .await?;

        Ok(left)
    })
    .await;

    match stored {
        Ok(left) => {
            if let Some(workspace_id) = left {
                leave(workspace_id).await?;
            }
            Ok(Connected::Yes)
        }
        Err(error) if db::is_unique_violation(&error) => Ok(Connected::Taken),
        Err(error) => Err(error),
    }
}

/// Also answers for a person who is not connected.
pub async fn disconnect(user: &User) -> laravel::Result<()> {
    let left = db::transaction(async |_| {
        let Some(link) = lock(user.id).await? else {
            return Ok(None);
        };
        let workspace_id = link.workspace_id;
        link.delete().await?;

        Ok(Some(workspace_id))
    })
    .await?;

    match left {
        Some(workspace_id) => leave(workspace_id).await,
        None => Ok(()),
    }
}

/// Gives back access that was granted and is not going to be used, unless others of the workspace work with it.
pub async fn give_back(grant: &Grant) -> laravel::Result<()> {
    let used = SlackWorkspace::query()
        .filter(SlackWorkspace::team_id.eq(&grant.team_id))
        .exists()
        .await?;
    if !used {
        revoke(&grant.team_id, &grant.token).await?;
    }

    Ok(())
}

/// The last link to go takes the workspace and its token with it (BR-EXT-02).
async fn leave(workspace_id: Uuid) -> laravel::Result<()> {
    let gone = db::transaction(async |_| {
        let Some(workspace) = SlackWorkspace::query()
            .filter(SlackWorkspace::id.eq(workspace_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(None);
        };
        let used = SlackLink::query()
            .filter(SlackLink::workspace_id.eq(workspace_id))
            .exists()
            .await?;
        if used {
            return Ok(None);
        }
        let gone = workspace.bot_token().map(|token| (workspace.team_id.clone(), token));
        workspace.delete().await?;

        Ok(gone)
    })
    .await?;

    if let Some((team_id, token)) = gone {
        revoke(&team_id, &token).await?;
    }

    Ok(())
}

async fn revoke(team_id: &str, token: &str) -> laravel::Result<()> {
    oauth::revoke(token).await;

    // Someone may have connected the workspace meanwhile, and Slack may have given them this very token.
    let connected_again = SlackWorkspace::query()
        .filter(SlackWorkspace::team_id.eq(team_id))
        .first()
        .await?;
    match connected_again {
        Some(workspace) => mark_lost(&workspace).await,
        None => Ok(()),
    }
}

/// Notices access that Slack has taken back, also where no plan is ever sent (BR-EXT-03): every workspace is asked once
/// a day. A token that cannot be read is lost without asking.
pub async fn check_access() -> laravel::Result<()> {
    let workspaces = SlackWorkspace::query().get().await?;
    task::map(workspaces, AT_ONCE, async |workspace| {
        // One that fails does not hold up the others.
        if let Err(error) = check(workspace).await {
            laravel::report(error);
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;

    Ok(())
}

async fn check(workspace: SlackWorkspace) -> laravel::Result<()> {
    let Some(token) = workspace.bot_token() else {
        return mark_lost(&workspace).await;
    };
    // A token from the last day was good when it was granted.
    if workspace.created_at > laravel::now().timestamp() - 24.hours() {
        return Ok(());
    }
    // Slack rests while everyone of the workspace is on Basic (BR-PLN-07).
    if !is_used_on_pro(workspace.id).await? {
        return Ok(());
    }
    if !cache::add(&format!("slack-access:{}", workspace.id), true, 24.hours()).await? {
        return Ok(());
    }

    if oauth::is_lost(&token).await {
        mark_lost(&workspace).await?;
    }

    Ok(())
}

async fn is_used_on_pro(workspace_id: Uuid) -> laravel::Result<bool> {
    let people: Vec<Uuid> = SlackLink::query()
        .filter(SlackLink::workspace_id.eq(workspace_id))
        .pluck(SlackLink::user_id)
        .await?;
    let users = User::query().filter(User::id.is_in(people)).get().await?;

    Ok(users.iter().any(|user| !user.limits_on()))
}

/// Marks everyone of the workspace, unless it has been given another token since `workspace` was read.
pub(super) async fn mark_lost(workspace: &SlackWorkspace) -> laravel::Result<()> {
    db::transaction(async |_| {
        let unchanged = SlackWorkspace::query()
            .filter(SlackWorkspace::id.eq(workspace.id) & SlackWorkspace::token.eq(&workspace.token))
            .lock_for_update()
            .first()
            .await?;
        if unchanged.is_some() {
            update!(SlackLink::query().filter(SlackLink::workspace_id.eq(workspace.id)) {
                trouble: Some(ConnectionTrouble::AccessLost)
            })
            .await?;
        }

        Ok(())
    })
    .await
}

/// Switches the daily plan on at `minute`, or off. `false` when the person has not connected Slack.
pub async fn set_plan(user: &User, minute: Option<i16>) -> laravel::Result<bool> {
    let plan_next_at = match minute {
        Some(minute) => Some(plan::next_after_now(user, minute)?),
        None => None,
    };

    db::transaction(async |_| {
        let Some(mut link) = lock(user.id).await? else {
            return Ok(false);
        };
        update!(link {
            plan_minute: minute,
            plan_next_at,
        })
        .await?;

        Ok(true)
    })
    .await
}

/// Keeps the plan at its clock time in the person's new zone. A day whose plan was sent does not get another one.
pub async fn rezone(user: &User, old_zone: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        let Some(mut link) = lock(user.id).await? else {
            return Ok(());
        };
        let Some((minute, next_at)) = link.plan_minute.zip(link.plan_next_at) else {
            return Ok(());
        };
        let first_day = next_at
            .to_zoned_datetime(TimeZone::get(old_zone).unwrap_or(TimeZone::UTC))
            .date();
        let plan_next_at: Option<Timestamp> = Some(plan::next_from(user, minute, first_day)?);

        update!(link { plan_next_at }).await
    })
    .await
}

async fn lock(user_id: Uuid) -> laravel::Result<Option<SlackLink>> {
    SlackLink::query()
        .filter(SlackLink::user_id.eq(user_id))
        .lock_for_update()
        .first()
        .await
}
