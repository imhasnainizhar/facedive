//! Agent runs on the calendar (docs/architecture/runs.md, "Routes").

use laravel::prelude::*;
use laravel::time::civil::Date;

use crate::models::User;
use crate::runs::plans::RunKey;

#[laravel::query]
pub struct RunsQuery {
    from: Date,
    to: Date,
}

pub async fn index(
    Authenticated(_user): Authenticated<User>,
    Query(_query): Query<RunsQuery>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn show(Params(_id): Params<String>, Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn stop(Params(_id): Params<String>, Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn again(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<RunKey>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
