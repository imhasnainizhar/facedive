use laravel::auth::{Auth, Authenticated};
use laravel::inertia::{self, props};
use laravel::prelude::*;

use crate::models::User;

/// Signed out: the landing page. Signed in: the calendar (BH-ACC-12).
pub async fn landing(auth: Auth<User>) -> laravel::Result<Response> {
    if auth.check().await? {
        return Ok(Redirect::to("/calendar").into_response());
    }

    Ok(inertia::render("Landing", props! {}).into_response())
}

#[laravel::auth::page(home)]
pub async fn calendar(_user: Authenticated<User>) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn settings(_user: Authenticated<User>) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
