//! The connector's sign-in: discovery, registration, consent and tokens (docs/architecture/connector.md, "Addresses").
//! Registration and tokens are called by apps, so they sit in `routes/connect.rs`, without a session or a CSRF check.

use laravel::prelude::*;

use crate::connect::not_built;
use crate::models::User;

pub async fn protected_resource() -> laravel::Result<Response> {
    not_built()
}

pub async fn authorization_server() -> laravel::Result<Response> {
    not_built()
}

pub async fn register() -> laravel::Result<Response> {
    not_built()
}

pub async fn show_authorize(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    not_built()
}

pub async fn decide(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    not_built()
}

pub async fn token() -> laravel::Result<Response> {
    not_built()
}
