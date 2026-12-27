use laravel::http::{Middleware, Next, middleware};
use laravel::prelude::*;

use crate::agent::refusal;
use crate::config::facedive::Facedive;
use crate::models::{Feature, User};

/// Lets through only people who may use this feature; a Basic person gets 403 `pro_only` (BR-PLN-07).
pub struct Needs(pub Feature);

impl Middleware for Needs {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let user = request.user::<User>().await?.or_abort(401)?;
        if !user.can(self.0) {
            return Err(refusal::pro_only());
        }

        Ok(next.run(request).await)
    }
}

/// On the platform the AI uses Facedive's keys and nobody enters one, so the addresses of keys answer the same 404 as
/// an unknown path.
#[middleware]
pub async fn own_keys_gate(request: Request, next: Next) -> laravel::Result<Response> {
    if laravel::config().section::<Facedive>().pays_for_ai() {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}
