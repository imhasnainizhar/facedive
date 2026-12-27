//! Calls from other companies' servers. They carry no session and no CSRF token, so each handler verifies the sender's
//! signature itself.

use laravel::prelude::*;

use crate::http::handlers::{billing, slack};
use crate::http::middleware::billing_gate;

pub fn routes(route: &mut Router) {
    route.post("/slack/command", slack::command);
    route.post("/slack/interact", slack::interact);
    route
        .post("/stripe/webhook", billing::receive_event)
        .middleware(billing_gate);
}
