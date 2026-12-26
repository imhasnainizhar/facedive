use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::config::facedive::Facedive;

/// Nothing about the agent exists on the platform, so every one of its routes answers the same 404 as an unknown path
/// (BR-AGT-34).
#[middleware]
pub async fn agent_gate(request: Request, next: Next) -> laravel::Result<Response> {
    if !laravel::config().section::<Facedive>().agent_on() {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}

/// The connector's addresses answer 404 on the platform, signed in or not (BR-CON-01).
#[middleware]
pub async fn connect_gate(request: Request, next: Next) -> laravel::Result<Response> {
    if !laravel::config().section::<Facedive>().connector_on() {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}
