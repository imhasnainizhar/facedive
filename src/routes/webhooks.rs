use laravel::prelude::*;

use crate::http::handlers::billing;
use crate::http::middleware::billing_gate;

/// Calls from other servers. They have no session and no CSRF token; each handler checks the sender's signature.
pub fn routes(route: &mut Router) {
    route
        .post("/stripe/webhook", billing::receive_event)
        .middleware(billing_gate);
}
