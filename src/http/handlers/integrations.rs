//! Settings > Connections: Google Calendar, Drive and Slack (docs/architecture/slack-and-google.md, "Types and routes").

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::config::facedive::Facedive;
use crate::config::integrations::Integrations;
use crate::http::payloads::{DrivePayload, GoogleConnectionPayload, IntegrationsPayload, SlackConnectionPayload};
use crate::models::{GoogleAccount, SlackLink, SlackWorkspace, User};

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let config = laravel::config();
    let apps = config.section::<Integrations>();
    let google = GoogleAccount::find(user.id).await?;
    let slack = SlackLink::find(user.id).await?;
    let team = match &slack {
        Some(link) => SlackWorkspace::find(link.workspace_id).await?,
        None => None,
    };

    Ok(inertia::render(
        "Settings",
        props! {
            connectionSettings => IntegrationsPayload {
                google: GoogleConnectionPayload {
                    ready: apps.google().is_some(),
                    trouble: google.as_ref().is_some_and(|account| account.trouble.is_some()),
                    synced_at: google.as_ref().and_then(|account| account.synced_at),
                    email: google.map(|account| account.email),
                },
                drive: drive(apps),
                slack: SlackConnectionPayload {
                    ready: apps.slack().is_some(),
                    team: team.map(|workspace| workspace.team_name),
                    trouble: slack.as_ref().is_some_and(|link| link.trouble.is_some()),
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
