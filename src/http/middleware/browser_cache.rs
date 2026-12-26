use laravel::auth::Auth;
use laravel::http::{Next, middleware};
use laravel::prelude::*;

use crate::models::User;

/// Back reopens a page that was loaded in full from the browser's own copy, without asking the server. A signed-in
/// person's pages must not leave such a copy behind (BR-ACC-08).
#[middleware]
pub async fn keep_out_of_browser_cache(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let signed_in = auth.check().await?;
    let response = next.run(request).await;

    Ok(if signed_in {
        response.with_header("cache-control", "no-store")
    } else {
        response
    })
}
