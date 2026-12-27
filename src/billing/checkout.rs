//! A person's way to Stripe's pages: to pay for Pro, to buy credits, to manage the payment.

use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};

use super::refusal::refusal;
use super::stripe::{self, Checkout, Sale};
use super::sync::{live_subscription, settle_page, sync_plan, wallet_of};
use super::{CreditPack, wallet};
use crate::models::{User, Wallet};

/// The address of the page to pay for Pro, after closing the one opened earlier. 409 `already_pro` or
/// `other_subscription`, 503 `payments_closed`.
pub async fn upgrade(user: &User, key: Uuid) -> laravel::Result<String> {
    stripe::ensure_open()?;

    let customer_id = customer_of(user).await?;
    must_have_no_subscription(user.id, &customer_id).await?;

    let page = hand_out(user.id, &customer_id, Sale::Pro, key).await?;
    // The page closed just now may have been paid a moment earlier.
    must_have_no_subscription(user.id, &customer_id).await?;

    Ok(page.url)
}

/// The address of the page to buy credits. 403 `pro_only`, 503 `payments_closed`.
pub async fn buy_credits(user: &User, pack: CreditPack, key: Uuid) -> laravel::Result<String> {
    stripe::ensure_open()?;
    if user.limits_on() {
        return Err(refusal(
            StatusCode::FORBIDDEN,
            "pro_only",
            "Credits need Pro. Upgrade first.",
        ));
    }

    let customer_id = customer_of(user).await?;

    Ok(hand_out(user.id, &customer_id, Sale::Credits(pack), key).await?.url)
}

/// The address of the page to manage the payment. 404 for a person who never started a payment.
pub async fn manage(user: &User) -> laravel::Result<String> {
    stripe::ensure_open()?;
    let customer_id = wallet_of(user.id)
        .await?
        .and_then(|wallet| wallet.stripe_customer_id)
        .or_abort(404)?;

    stripe::open_portal(&customer_id).await
}

/// Asks Stripe: also a subscription that gives no Pro refuses a second one (BR-PLN-09).
async fn must_have_no_subscription(user_id: Uuid, customer_id: &str) -> laravel::Result<()> {
    let can_still_charge = sync_plan(user_id, customer_id).await?;
    if live_subscription(user_id).await?.is_some() {
        return Err(refusal(StatusCode::CONFLICT, "already_pro", "You are on Pro already."));
    }
    if can_still_charge {
        return Err(refusal(
            StatusCode::CONFLICT,
            "other_subscription",
            "You already have a subscription. Open Manage payment to change or end it.",
        ));
    }

    Ok(())
}

/// The person's customer at Stripe, made on the first try to pay. Of two made at once, the first one stored stays.
async fn customer_of(user: &User) -> laravel::Result<String> {
    if let Some(known) = wallet_of(user.id).await?.and_then(|wallet| wallet.stripe_customer_id) {
        return Ok(known);
    }
    let made = stripe::create_customer(user).await?;

    db::transaction(async |_| {
        let mut wallet = wallet::lock(user.id).await?;
        if let Some(known) = wallet.stripe_customer_id {
            return Ok(known);
        }
        update!(wallet {
            stripe_customer_id: Some(made.clone())
        })
        .await?;

        Ok(made)
    })
    .await
}

/// Opens a page to pay on and closes the one before it, so that a person has one at a time (BR-PLN-09).
async fn hand_out(user_id: Uuid, customer_id: &str, sale: Sale, key: Uuid) -> laravel::Result<Checkout> {
    let mut page = stripe::open_checkout(customer_id, sale, key).await?;
    // The same key gives the same page again, even one that was paid or closed since.
    if !stripe::session(&page.id).await?.is_some_and(|page| page.open) {
        settle_page(&page.id).await?;
        page = stripe::open_checkout(customer_id, sale, uuid7()).await?;
    }

    // Another tab may store its page between the two steps; then that one is closed as well.
    loop {
        let earlier = wallet_of(user_id).await?.and_then(|wallet| wallet.open_checkout_id);
        match earlier {
            Some(earlier) if earlier == page.id => return Ok(page),
            Some(earlier) => {
                stripe::expire_checkout(&earlier).await?;
                settle_page(&earlier).await?;
            }
            None => {
                update!(Wallet::query().filter(Wallet::user_id.eq(user_id) & Wallet::open_checkout_id.is_null()) {
                    open_checkout_id: Some(page.id.clone()),
                })
                .await?;
            }
        }
    }
}
