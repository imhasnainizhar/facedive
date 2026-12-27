use laravel::prelude::*;

use crate::http::handlers::{mcp, oauth};
use crate::http::middleware::connect_gate;

/// The addresses that apps call. Registered with `routes`, not `web`: no session, no cookies, no CSRF check and no
/// prefix, because an app has no cookie and no token of ours before it signs in. Each one proves who calls it itself:
/// a bearer token on /mcp, a code and a verifier on /oauth/token. Handlers that answer 501 are not built yet.
pub fn routes(route: &mut Router) {
    route.middleware(connect_gate).group(|route| {
        route.get("/.well-known/oauth-protected-resource", oauth::protected_resource);
        route.get("/.well-known/oauth-protected-resource/mcp", oauth::protected_resource);
        route.get("/.well-known/oauth-authorization-server", oauth::authorization_server);

        route.post("/oauth/register", oauth::register);
        route.post("/oauth/token", oauth::token);

        route.post("/mcp", mcp::post);
        route.get("/mcp", mcp::refuse);
        route.delete("/mcp", mcp::refuse);
    });
}
