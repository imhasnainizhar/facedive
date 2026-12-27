use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

use crate::agent;
use crate::config::facedive::Facedive;
use crate::connect;
use crate::http::payloads::{MoneyPayload, UserPayload};
use crate::models::User;
use crate::runs;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    /// Inertia keeps visited pages for Back. With the key dropped at sign-out, it cannot show a signed-out person's pages (BR-ACC-08).
    fn configure(&self, config: inertia::Config) -> inertia::Config {
        config.encrypt_history(true)
    }

    /// The shared props of the contract: `mode`, `user`, `agent`, `runs`, `money`, `connections` and `flash`, on every page.
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let user: Option<User> = request.user().await?;
        let mode = laravel::config().section::<Facedive>().mode;
        let status = request
            .session()
            .ok()
            .and_then(|session| session.get::<String>("status"));

        let (agent, runs, money, connections) = match &user {
            Some(user) => (
                agent::shared(user).await?,
                Some(runs::shared(user).await?),
                MoneyPayload::of(user).await?,
                Some(connect::shared(user).await?),
            ),
            None => (None, None, None, None),
        };

        Ok(props! {
            mode,
            user => user.as_ref().map(UserPayload::from),
            agent,
            runs,
            money,
            connections,
            flash => json!({ "status": status }),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
