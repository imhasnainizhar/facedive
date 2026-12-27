use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{
    agent, ai_settings, auth, billing, connections, done_tasks, events, memories, oauth, online, pages, run_plans,
    run_settings, runs, settings, suggestions, tasks, week_draft,
};
use crate::http::middleware::{agent_gate, billing_gate, connect_gate};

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

    // Nothing about the agent, its runs or its memory exists on the platform: the gate answers 404 before anything else, signed in or not.
    route.middleware(agent_gate).group(|route| {
        route.middleware(Authenticate).group(|route| {
            route.post("/agent/turns", agent::store_turn);
            route.get("/agent/turns/{id}/events", agent::watch_turn);
            route.post("/agent/turns/{id}/stop", agent::stop_turn);
            route.post("/agent/turns/{id}/undo", agent::undo_turn);
            route.post("/agent/changes/{id}/undo", agent::undo_change);
            route.post("/agent/changes/{id}/answer", agent::answer_change);
            route.get("/agent/chats", agent::index_chats);
            route.get("/agent/chats/{id}", agent::show_chat);
            route.delete("/agent/chats/{id}", agent::destroy_chat);
            route.get("/agent/models", agent::index_models);

            route.get("/settings/ai", ai_settings::show);
            route.put("/settings/ai/keys/{provider}", ai_settings::save_key);
            route.delete("/settings/ai/keys/{provider}", ai_settings::remove_key);
            route.patch("/settings/ai", ai_settings::choose_model);

            route.get("/runs", runs::index);
            route.get("/runs/{id}", runs::show);
            route.post("/runs/{id}/stop", runs::stop);
            route.post("/runs/{id}/again", runs::again);

            route.post("/run-plans", run_plans::store);
            route.get("/run-plans/{id}", run_plans::show);
            route.patch("/run-plans/{id}", run_plans::update);
            route.delete("/run-plans/{id}", run_plans::destroy);
            route.post("/run-plans/{id}/restore", run_plans::restore);
            route.delete("/run-plans/{id}/days/{date}", run_plans::cancel_day);
            route.post("/run-plans/{id}/days/{date}/restore", run_plans::restore_day);
            route.post("/run-plans/{id}/start", run_plans::start);

            route.get("/settings/runs", run_settings::show);
            route.post("/settings/runs/routines", run_settings::save_routine);
            route.delete("/settings/runs/routines/{id}", run_settings::remove_routine);

            route.get("/settings/memory", memories::show);
            route.patch("/settings/memory", memories::update_settings);
            route.post("/memories", memories::store);
            route.patch("/memories/{id}", memories::update);
            route.delete("/memories/{id}", memories::destroy);
            route.delete("/memories", memories::destroy_all);
            route.post("/online", online::store);

            route.post("/week-draft", week_draft::store);
            route.get("/suggestions", suggestions::index);
            route.post("/suggestions/accept", suggestions::accept);
            route.post("/suggestions/dismiss", suggestions::dismiss);
        });
    });

    // The pages of the connector that need a person: consent and the list of connected apps. What apps call is in
    // `routes/connect.rs`.
    route.middleware(connect_gate).group(|route| {
        route.middleware(Authenticate).group(|route| {
            route.get("/oauth/authorize", oauth::show_authorize);
            route.post("/oauth/authorize", oauth::decide);

            route.get("/settings/apps", connections::show);
            route.delete("/settings/apps/{id}", connections::destroy);
        });
    });

    // Plans exist only on the platform: in self-host the gate answers 404 before anything else (BR-ACC-02).
    route.middleware(billing_gate).group(|route| {
        route.middleware(Authenticate).group(|route| {
            route.get("/settings/plan", billing::show);

            // Each of these asks Stripe, which counts our calls for everyone together.
            route
                .middleware(Throttle::per_minute(30).bucket("billing"))
                .group(|route| {
                    route.post("/billing/upgrade", billing::upgrade);
                    route.post("/billing/credits", billing::buy_credits);
                    route.post("/billing/portal", billing::open_portal);
                    route.post("/billing/refresh", billing::refresh);
                });
        });
    });

    route.fallback(async || laravel::abort(404));
}
