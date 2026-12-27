//! Settings > Plan, the way to Stripe's pages, and Stripe's calls (docs/architecture/billing.md, "Types and routes").

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde_json::{Value, json};

use crate::billing::{CreditPack, checkout, stripe, sync};
use crate::http::payloads::PlanPayload;
use crate::models::User;

/// `key` is the same for a double click, which then opens one page.
#[laravel::input]
#[validate(authenticated)]
pub struct Upgrade {
    pub key: Uuid,
}

#[laravel::input]
#[validate(authenticated)]
pub struct BuyCredits {
    pub key: Uuid,
    pub dollars: u32,
}

pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let plan_settings = PlanPayload::of(&user).await?;

    Ok(inertia::render("Settings", props! { planSettings => plan_settings }))
}

pub async fn upgrade(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<Upgrade>,
) -> laravel::Result<Json<Value>> {
    let url = checkout::upgrade(&user, input.key).await?;

    Ok(Json(json!({ "url": url })))
}

pub async fn buy_credits(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<BuyCredits>,
) -> laravel::Result<Json<Value>> {
    let asked = CreditPack::ALL.into_iter().find(|pack| pack.dollars() == input.dollars);
    let Some(pack) = asked else {
        invalid!(dollars => "Choose 10, 20 or 50 dollars.");
    };
    let url = checkout::buy_credits(&user, pack, input.key).await?;

    Ok(Json(json!({ "url": url })))
}

pub async fn open_portal(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    Ok(Json(json!({ "url": checkout::manage(&user).await? })))
}

pub async fn refresh(Authenticated(user): Authenticated<User>) -> laravel::Result<Json<Value>> {
    sync::refresh(user.id).await?;
    let user = User::find(user.id).await?.or_abort(404)?;

    Ok(Json(json!({ "plan": PlanPayload::of(&user).await? })))
}

/// Any answer but a 2xx makes Stripe send the event again.
pub async fn receive_event(request: Request) -> laravel::Result<StatusCode> {
    let signature = request.header("stripe-signature").unwrap_or_default();
    let body = request.content().map_or(&[][..], |body| body);

    let event = stripe::read_event(body, signature, laravel::now().timestamp())?.or_abort(400)?;
    sync::receive(&event).await?;

    Ok(StatusCode::OK)
}
