use laravel::inertia;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::billing::refusal::pro_only;
use crate::config::integrations::Integrations;
use crate::google::oauth::{self, Answer, Refusal};
use crate::google::{link, notices};
use crate::http::handlers::connections::back_to_settings;
use crate::models::User;

const PART_OF_PRO: &str = "Google Calendar is part of Pro.";

pub async fn connect(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Response> {
    let config = laravel::config();
    let integrations = config.section::<Integrations>();
    let app = integrations.google().or_abort(404)?;
    if user.limits_on() {
        return Ok(back_to_settings(PART_OF_PRO));
    }

    Ok(inertia::location(oauth::start(&session, app, &user, route!(callback)?))?.into_response())
}

/// Google sends the person back here. Every answer from Google, a refusal too, lands in Settings with a sentence.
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
            link::give_back(&grant.sub, &grant.refresh).await?;
            PART_OF_PRO.to_owned()
        }
        Ok(grant) => {
            link::connect(&user, &grant).await?;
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

    Ok(back_to_settings(&sentence))
}

pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<StatusCode> {
    link::disconnect(&user).await?;

    Ok(StatusCode::NO_CONTENT)
}

/// The calendar asks on opening and every minute while in use, and hears what the person must be told (BR-GOO-06).
pub async fn sync(Authenticated(user): Authenticated<User>) -> laravel::Result<(StatusCode, Json<Value>)> {
    if user.limits_on() {
        return Err(pro_only(PART_OF_PRO));
    }
    link::wake(user.id).await?;

    let mut told = notices::take(user.id).await?;
    // It can wait long for the calendar to ask, and is not said once it is over.
    if !link::is_unavailable(user.id).await? {
        told.retain(|sentence| sentence != notices::UNREACHABLE);
    }

    Ok((StatusCode::ACCEPTED, Json(json!({ "told": told }))))
}
