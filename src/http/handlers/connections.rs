//! Settings > Connected apps (docs/architecture/connector.md, "Addresses").

use laravel::prelude::*;

use crate::connect::not_built;
use crate::models::User;

pub async fn show(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    not_built()
}

pub async fn destroy(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    not_built()
}
