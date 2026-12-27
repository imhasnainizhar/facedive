//! Settings > Connected apps (docs/architecture/connector.md, "Addresses").

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::connect::{self, grants};
use crate::models::User;

/// `after` is the `more` of the page before this one.
#[laravel::query]
pub struct AppsQuery {
    after: Option<String>,
}

pub async fn show(Authenticated(user): Authenticated<User>, Query(query): Query<AppsQuery>) -> laravel::Result<Page> {
    let app_settings = connect::settings(&user, query.after.as_deref()).await?;

    Ok(inertia::render("Settings", props! { appSettings => app_settings }))
}

/// Where connecting Google or Slack ends, with a sentence for the person.
pub(super) fn back_to_settings(sentence: &str) -> Response {
    Redirect::to("/settings/connections")
        .with("status", sentence.to_owned())
        .into_response()
}

pub async fn destroy(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    grants::end(&user, &id).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}
