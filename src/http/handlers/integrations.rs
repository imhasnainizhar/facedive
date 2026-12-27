//! Settings > Connections: Google Calendar, Drive and Slack (docs/architecture/slack-and-google.md, "Types and routes").

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::{crypt, db};

use crate::config::facedive::Facedive;
use crate::config::integrations::Integrations;
use crate::google::link;
use crate::http::payloads::{DrivePayload, GoogleConnectionPayload, IntegrationsPayload, SlackConnectionPayload};
use crate::models::{ConnectionTrouble, GoogleAccount, SlackLink, SlackWorkspace, User};

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let config = laravel::config();
    let apps = config.section::<Integrations>();
    // Column by column: a row whose token cannot be read must still show, as access lost.
    let google = GoogleAccount::query().filter(GoogleAccount::user_id.eq(user.id));
    let email = google.value(GoogleAccount::email).await?;
    let trouble = google.value(GoogleAccount::trouble).await?.flatten();
    let lost =
        trouble == Some(ConnectionTrouble::AccessLost) || (email.is_some() && !link::is_readable(user.id).await?);
    let slack = SlackLink::find(user.id).await?;
    let team = match &slack {
        Some(link) => {
            SlackWorkspace::query()
                .filter(SlackWorkspace::id.eq(link.workspace_id))
                .value(SlackWorkspace::team_name)
                .await?
        }
        None => None,
    };
    let token: Option<String> = match &slack {
        Some(link) => {
            db::table("slack_workspaces")
                .filter(db::col("id").eq(link.workspace_id))
                .value("token")
                .await?
        }
        None => None,
    };
    let unreadable = token.is_some_and(|token| crypt::decrypt_string(&token).is_err());

    Ok(inertia::render(
        "Settings",
        props! {
            connectionSettings => IntegrationsPayload {
                google: GoogleConnectionPayload {
                    ready: apps.google().is_some(),
                    trouble: lost,
                    unavailable: !lost && trouble == Some(ConnectionTrouble::Unavailable),
                    synced_at: google.value(GoogleAccount::synced_at).await?.flatten(),
                    email,
                },
                drive: drive(apps),
                slack: SlackConnectionPayload {
                    ready: apps.slack().is_some(),
                    team,
                    trouble: unreadable || slack.as_ref().is_some_and(|link| link.trouble.is_some()),
                    plan_minute: slack.and_then(|link| link.plan_minute),
                },
            },
        },
    ))
}

/// Without a Drive app, self-host is told that it is missing and the platform is told nothing.
fn drive(apps: &Integrations) -> Option<DrivePayload> {
    match apps.drive() {
        Some(app) => Some(DrivePayload {
            ready: true,
            picker_key: app.picker_key.to_owned(),
            project_number: app.project_number.to_owned(),
            client_id: app.client_id.to_owned(),
        }),
        None if laravel::config().section::<Facedive>().shows_plans() => None,
        None => Some(DrivePayload {
            ready: false,
            picker_key: String::new(),
            project_number: String::new(),
            client_id: String::new(),
        }),
    }
}
