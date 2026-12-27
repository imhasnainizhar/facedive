use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::config::facedive::Facedive;

/// Self-host has no plans and no payments, so their routes answer the same 404 as an unknown path (BR-ACC-02).
#[middleware]
pub async fn billing_gate(request: Request, next: Next) -> laravel::Result<Response> {
    if !laravel::config().section::<Facedive>().shows_plans() {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}
