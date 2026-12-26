use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::prelude::*;

use crate::http::handlers::{auth, done_tasks, events, pages, settings, tasks};

/// Every route of docs/architecture/interface-contract.md. Handlers that answer 501 are not built yet.
pub fn routes(route: &mut Router) {
    route.get("/", pages::landing);

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", auth::show_login);
        route.get("/register", auth::show_register);
        route.get("/forgot-password", auth::show_forgot);

        route.post("/login", auth::login);
        route.post("/register", auth::register);
        route.post("/forgot-password", auth::forgot_password);
    });

    // Open to signed-in people too: a reset link may be opened on a device that is signed in.
    route.get("/reset-password", auth::show_reset);
    route.post("/reset-password", auth::reset_password);

    route.middleware(Authenticate).group(|route| {
        route.post("/logout", auth::logout);

        route.get("/calendar", pages::calendar);
        route.get("/settings/{section}", settings::show);

        route.post("/tasks", tasks::store);
        route.get("/tasks/done", done_tasks::index);
        route.patch("/tasks/{id}", tasks::update);
        route.delete("/tasks/{id}", tasks::destroy);
        route.post("/tasks/{id}/restore", tasks::restore);

        route.post("/events", events::store);
        route.patch("/events/{id}", events::update);
        route.delete("/events/{id}", events::destroy);
        route.post("/events/{id}/restore", events::restore);

        route.patch("/settings/appearance", settings::update_appearance);
        route.patch("/settings/account", settings::update_account);
    });

    route.fallback(async || laravel::abort(404));
}
