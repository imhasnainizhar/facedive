//! Connecting Google Calendar, and asking for a sync.

use laravel::inertia;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::config::integrations::Integrations;
use crate::google::oauth::{self, Answer, Refusal};
use crate::google::{link, notices};
use crate::models::User;

const PART_OF_PRO: &str = "Google Calendar is part of Pro.";

/// Sends the person to Google. 404 on an installation without a Google app.
pub async fn connect(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Response> {
    let config = laravel::config();
    let integrations = config.section::<Integrations>();
    let app = integrations.google().or_abort(404)?;
    if user.limits_on() {
        return Ok(back_to_settings(PART_OF_PRO.to_owned()));
    }

    Ok(inertia::location(oauth::start(&session, app, &user, route!(callback)?))?.into_response())
}

/// Google sends the person back here. Whatever happened, they land in Settings with a sentence about it.
pub async fn callback(
    Authenticated(user): Authenticated<User>,
    session: Session,
    Query(answer): Query<Answer>,
) -> laravel::Result<Response> {
    let config = laravel::config();
    let integrations = config.section::<Integrations>();
    let app = integrations.google().or_abort(404)?;

    let sentence = match oauth::finish(&session, app, &user, answer).await {
        Ok(grant) if user.limits_on() => {
            oauth::revoke(&grant.refresh).await;
            PART_OF_PRO.to_owned()
        }
        Ok(grant) => {
            if let Some(replaced) = link::connect(&user, &grant).await? {
                oauth::revoke(&replaced).await;
            }
            format!("Google Calendar is connected as {}.", grant.email)
        }
        Err(refusal) => match refusal {
            Refusal::Cancelled => "Google Calendar was not connected.",
            Refusal::Stale => "This link to connect Google Calendar is no longer valid. Press Connect again.",
            Refusal::NoCalendar => {
                "Facedive needs access to your events. Press Connect again and tick that box at Google."
            }
            Refusal::Failed => "Google did not finish the connection. Try again in a minute.",
        }
        .to_owned(),
    };

    Ok(back_to_settings(sentence))
}

fn back_to_settings(sentence: String) -> Response {
    Redirect::to("/settings/connections")
        .with("status", sentence)
        .into_response()
}

pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<StatusCode> {
    if let Some(access) = link::disconnect(&user).await? {
        oauth::revoke(&access).await;
    }

    Ok(StatusCode::NO_CONTENT)
}

/// The calendar asks on opening and every minute while in use, and hears what the person must be told (BR-GOO-06).
pub async fn sync(Authenticated(user): Authenticated<User>) -> laravel::Result<(StatusCode, Json<Value>)> {
    link::wake(user.id).await?;

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({ "told": notices::take(user.id).await? })),
    ))
}
