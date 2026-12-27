//! Calls from other companies' servers. They carry no session and no CSRF token, so each handler verifies the sender's
//! signature itself.

use laravel::prelude::*;

use crate::http::handlers::slack;

pub fn routes(route: &mut Router) {
    route.post("/slack/command", slack::command);
    route.post("/slack/interact", slack::interact);
}
