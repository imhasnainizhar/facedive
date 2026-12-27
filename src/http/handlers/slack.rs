//! Connecting Slack, the plan time, and what Slack sends.

use laravel::inertia;
use laravel::prelude::*;
use laravel::task;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::config::integrations::Integrations;
use crate::models::User;
use crate::slack::link::{self, Connected};
use crate::slack::oauth::{self, Answer, Refusal};
use crate::slack::{command as commands, signature};

const PART_OF_PRO: &str = "Slack is part of Pro.";

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct PlanTime {
    /// Minutes after midnight; `null` switches the plan off.
    #[validate(min_value(0), max_value(1439))]
    pub plan_minute: Option<i16>,
}

/// Sends the person to Slack. 404 on an installation without a Slack app.
pub async fn connect(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Response> {
    let config = laravel::config();
    let integrations = config.section::<Integrations>();
    let app = integrations.slack().or_abort(404)?;
    if user.limits_on() {
        return Ok(back_to_settings(PART_OF_PRO));
    }

    Ok(inertia::location(oauth::start(&session, app, &user, route!(callback)?))?.into_response())
}

/// Slack sends the person back here. Whatever happened, they land in Settings with a sentence about it.
pub async fn callback(
    Authenticated(user): Authenticated<User>,
    session: Session,
    Query(answer): Query<Answer>,
) -> laravel::Result<Response> {
    let config = laravel::config();
    let integrations = config.section::<Integrations>();
    let app = integrations.slack().or_abort(404)?;

    let grant = match oauth::finish(&session, app, &user, answer).await {
        Ok(grant) => grant,
        Err(refusal) => {
            return Ok(back_to_settings(match refusal {
                Refusal::Cancelled => "Slack was not connected.",
                Refusal::Stale => "This link to connect Slack is no longer valid. Press Connect again.",
                Refusal::Failed => "Slack did not finish the connection. Try again in a minute.",
            }));
        }
    };
    let refused = if user.limits_on() {
        Some(PART_OF_PRO)
    } else if grant.rotates {
        Some("This Slack app has token rotation on, which Facedive does not support. Use an app without it.")
    } else {
        None
    };
    if let Some(sentence) = refused {
        link::give_back(&grant).await?;
        return Ok(back_to_settings(sentence));
    }

    Ok(match link::connect(&user, &grant).await? {
        Connected::Yes => back_to_settings(&format!("Slack is connected to {}.", grant.team_name)),
        Connected::Taken => back_to_settings(
            "You are already connected in Slack to another Facedive account. Disconnect Slack there first.",
        ),
    })
}

fn back_to_settings(sentence: &str) -> Response {
    Redirect::to("/settings/connections")
        .with("status", sentence)
        .into_response()
}

pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<StatusCode> {
    link::disconnect(&user).await?;

    Ok(StatusCode::NO_CONTENT)
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<PlanTime>,
) -> laravel::Result<Json<Value>> {
    if !link::set_plan(&user, input.plan_minute).await? {
        invalid!(plan_minute => "Connect Slack first.");
    }

    Ok(Json(json!({ "planMinute": input.plan_minute })))
}

pub async fn command(request: Request) -> laravel::Result<Json<Value>> {
    let answer = commands::typed(signature::trusted_body(&request)?).await?;

    Ok(Json(commands::private(&answer)))
}

/// The answer follows in the background: Slack ignores the body here and waits three seconds at most.
pub async fn interact(request: Request) -> laravel::Result<StatusCode> {
    if let Some(reply) = commands::pointed_at(signature::trusted_body(&request)?).await? {
        task::background(reply.send())?;
    }

    Ok(StatusCode::OK)
}
