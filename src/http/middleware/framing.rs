use laravel::http::{Next, middleware};
use laravel::prelude::*;

/// No site may show a page of ours inside its own, where a person could press Allow without knowing it (BR-CON-08).
/// Stricter than the framework's `SAMEORIGIN`: nothing of ours frames our own pages either.
#[middleware]
pub async fn forbid_framing(request: Request, next: Next) -> Response {
    next.run(request).await.with_headers([
        ("content-security-policy", "frame-ancestors 'none'"),
        ("x-frame-options", "DENY"),
    ])
}
