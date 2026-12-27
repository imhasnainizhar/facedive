use laravel::db;
use laravel::inertia::{self, Page, props};
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Sometimes, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::google;
use crate::http::payloads::UserPayload;
use crate::models::{Accent, User};
use crate::runs;
use crate::slack;

/// The sections of the settings page. Any other name in the URL is a 404.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SettingsSection {
    Appearance,
    Account,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAppearance {
    pub accent: Accent,
}

/// Only these two can change here. Email, plan and anything else sent along is ignored.
#[laravel::input(fills = User)]
#[validate(authenticated)]
pub struct UpdateAccount {
    #[validate(required, max_length(100).message("Use at most :max characters."))]
    pub name: Sometimes<String>,
    #[validate(required)]
    pub timezone: Sometimes<String>,
}

pub async fn show(Params(_section): Params<SettingsSection>) -> Page {
    inertia::render("Settings", props! {})
}

pub async fn update_appearance(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdateAppearance>,
) -> laravel::Result<Json<Value>> {
    update!(user { accent: form.accent }).await?;

    Ok(Json(json!({ "accent": user.accent })))
}

pub async fn update_account(
    Authenticated(mut user): Authenticated<User>,
    Valid(mut form): Valid<UpdateAccount>,
) -> laravel::Result<Json<Value>> {
    if let Some(asked) = form.timezone.present() {
        let Some(known) = User::known_timezone(asked) else {
            invalid!(timezone => "Choose a time zone from the list.");
        };
        form.timezone = Sometimes::Present(known);
    }

    let zone_changed = form.timezone.present().is_some_and(|zone| *zone != user.timezone);
    let old_zone = user.timezone.clone();

    // Together, so no plan or all-day event keeps moments worked out for the zone the person has left.
    db::transaction(async |_| {
        if zone_changed {
            runs::plans::hold_all(&user).await?;
        }
        update!(user { ..form }).await?;
        if zone_changed {
            runs::plans::rezone(&user).await?;
            google::link::rezone(&user, &old_zone).await?;
            slack::link::rezone(&user, &old_zone).await?;
        }

        Ok(())
    })
    .await?;

    Ok(Json(json!({ "user": UserPayload::from(&user) })))
}
