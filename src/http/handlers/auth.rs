use laravel::config::Section;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::config::facedive::{Facedive, Mode};
use crate::models::User;

/// The sign-in form (BR-ACC-04). Not wired to `login` yet; the auth slice does that.
#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    pub email: String,
    #[validate(required)]
    pub password: Password,
    #[serde(default)]
    pub remember: bool,
}

#[laravel::auth::page(login)]
pub async fn show_login() -> Page {
    inertia::render("auth/Login", props! {})
}

/// Platform sign-up is always open. Self-host lets the first person in, then only when whoever runs it opens it
/// (BR-ACC-07).
pub async fn show_register(facedive: Section<Facedive>) -> laravel::Result<Page> {
    let signup_open = facedive.mode == Mode::Platform || facedive.open_signup || !User::query().exists().await?;

    Ok(inertia::render("auth/Register", props! { signupOpen => signup_open }))
}

pub async fn show_forgot() -> Page {
    inertia::render("auth/Forgot", props! {})
}

#[laravel::auth::page(reset_password)]
pub async fn show_reset() -> Page {
    inertia::render("auth/Reset", props! {})
}

pub async fn login() -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn register() -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn logout() -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn forgot_password() -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn reset_password() -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
