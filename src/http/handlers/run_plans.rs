//! What a person planned (docs/architecture/runs.md, "Routes"). Apart from `runs.rs` so two people can work at once.

use laravel::prelude::*;

use crate::models::User;
use crate::runs::plans::{EditRunPlan, NewRunPlan, RunKey};

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<NewRunPlan>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn show(Params(_id): Params<String>, Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn update(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<EditRunPlan>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn destroy(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn restore(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn cancel_day(
    Params((_id, _day)): Params<(String, String)>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn restore_day(
    Params((_id, _day)): Params<(String, String)>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn start(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<RunKey>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
