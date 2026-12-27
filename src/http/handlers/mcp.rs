//! POST /mcp and the methods it refuses (docs/architecture/connector.md, "Addresses"). Called by apps with a bearer
//! token, so it sits in `routes/connect.rs`, without a session or a CSRF check.

use laravel::prelude::*;

use crate::connect::not_built;

pub async fn post() -> laravel::Result<Response> {
    not_built()
}

/// GET and DELETE answer 405.
pub async fn refuse() -> laravel::Result<Response> {
    not_built()
}
