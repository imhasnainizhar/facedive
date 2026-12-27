//! What Stripe's state means for a person: the plan, the month's allowance and credits. The only code that writes
//! `users.plan`.
//!
//! Signatures only: every call answers 501 until it is built.

use laravel::str::Uuid;

use super::CreditPack;
use super::stripe::Event;
use crate::models::User;

/// Carries an event out once, from what Stripe says now. The event's id and its effects are one transaction.
pub async fn receive(_event: &Event) -> laravel::Result<()> {
    not_built()
}

/// Asks Stripe itself, for a person who is back from paying before the webhook came.
pub async fn refresh(_user: &User) -> laravel::Result<()> {
    not_built()
}

/// The address of the page to pay for Pro, after closing the one opened earlier. 409 `already_pro`, 503
/// `payments_closed`.
pub async fn upgrade(_user: &User, _key: Uuid) -> laravel::Result<String> {
    not_built()
}

/// The address of the page to buy credits. 403 `pro_only`, 503 `payments_closed`.
pub async fn buy_credits(_user: &User, _pack: CreditPack, _key: Uuid) -> laravel::Result<String> {
    not_built()
}

/// The address of the page to manage the payment. 404 for a person who never paid.
pub async fn manage(_user: &User) -> laravel::Result<String> {
    not_built()
}

fn not_built<T>() -> laravel::Result<T> {
    Err(laravel::abort_with(501, "Payments are not built yet."))
}
