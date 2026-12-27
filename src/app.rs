use laravel::foundation::ApplicationBuilder;
use laravel::http::client::Client;
use laravel::prelude::*;
use laravel::{inertia, model};

use crate::agent;
use crate::billing;
use crate::config::facedive::{BRAND, Facedive};
use crate::config::integrations::Integrations;
use crate::google;
use crate::http::middleware::{HandleInertiaRequests, forbid_framing, keep_out_of_browser_cache};
use crate::memory;
use crate::models::User;
use crate::routes;
use crate::runs;
use crate::slack;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_config(|_, env| {
            Facedive::check_env(env);
            Integrations::check_env(env);
        })
        .with_schema(laravel::db::schema!("database/schema"))
        .with_services(|app| {
            // The longest silence of any server we ask, counted again with each piece of a stream: a model can think
            // for a minute or two before it writes.
            app.instance(Client::new().timeout(120.seconds()));
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .routes(routes::webhooks::routes)
                .routes(routes::connect::routes)
                .channels(routes::channels::routes)
                .health("/up");
        })
        .with_ticks(|ticks, _| {
            ticks
                .every(5.seconds(), runs::driver::tick)
                .name("runs")
                .when(|host| host.is_server());
            ticks
                .every(5.seconds(), google::sync::tick)
                .name("google-sync")
                .when(|host| host.is_server());
            ticks
                .every(30.seconds(), slack::plan::tick)
                .name("slack-plan")
                .when(|host| host.is_server());
            ticks
                .every(30.seconds(), memory::learn::tick)
                .name("learning")
                .when(|host| host.is_server());
            ticks
                .every(5.minutes(), billing::sync::tick)
                .name("billing")
                .when(|host| host.is_server());
            ticks
                .every(24.hours(), billing::sync::catch_up)
                .name("billing-news")
                .immediately()
                .when(|host| host.is_server());
        })
        .with_errors(|errors, _| {
            agent::refusal::render(errors);
            billing::sync::render(errors);
        })
        .with_views(|views, _| {
            views.share("brand", BRAND);
        })
        .with_middleware(|middleware, config| {
            config.section::<Facedive>().trusted_proxies.trust_in(middleware);
            middleware.web(|web| {
                web.append(forbid_framing);
                web.append(keep_out_of_browser_cache);
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
