//! The calls to Stripe and the check of its webhook signature. The only file that knows Stripe's shapes.
//!
//! Signatures only: every call answers 501 until it is built.

use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::CreditPack;
use crate::models::{SubscriptionStatus, User};

pub const API_VERSION: &str = "2026-12-16.endive";

/// A hint that something changed. What changed is read fresh from Stripe by `object_id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub kind: String,
    pub object_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sale {
    Pro,
    Credits(CreditPack),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub id: String,
    pub url: String,
}

/// A Checkout page as it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub customer_id: String,
    pub sale: Sale,
    pub paid: bool,
    pub subscription_id: Option<String>,
    pub payment_intent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub id: String,
    pub customer_id: String,
    pub status: SubscriptionStatus,
    pub period_start: Timestamp,
    pub period_end: Timestamp,
    pub cancel_at_period_end: bool,
}

/// `period_*` is that of its subscription line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invoice {
    pub id: String,
    pub customer_id: String,
    pub subscription_id: Option<String>,
    pub payment_intent: Option<String>,
    pub paid: bool,
    pub period_start: Timestamp,
    pub period_end: Timestamp,
}

/// Money that went back, by a refund or a dispute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Returned {
    pub id: String,
    pub payment_intent: String,
    pub micros: i64,
}

/// The event in a webhook call, or `None` when `signature` (the `Stripe-Signature` header) does not vouch for `body`.
pub fn read_event(_body: &[u8], _signature: &str, _now: Timestamp) -> laravel::Result<Option<Event>> {
    not_built()
}

pub async fn create_customer(_user: &User) -> laravel::Result<String> {
    not_built()
}

/// `key` makes a double click open one page.
pub async fn open_checkout(_customer_id: &str, _sale: Sale, _key: Uuid) -> laravel::Result<Checkout> {
    not_built()
}

pub async fn expire_checkout(_id: &str) -> laravel::Result<()> {
    not_built()
}

/// The address of the page where the person manages the payment.
pub async fn open_portal(_customer_id: &str) -> laravel::Result<String> {
    not_built()
}

pub async fn session(_id: &str) -> laravel::Result<Session> {
    not_built()
}

pub async fn subscription(_id: &str) -> laravel::Result<Subscription> {
    not_built()
}

pub async fn subscriptions_of(_customer_id: &str) -> laravel::Result<Vec<Subscription>> {
    not_built()
}

pub async fn invoice(_id: &str) -> laravel::Result<Invoice> {
    not_built()
}

pub async fn refund(_id: &str) -> laravel::Result<Returned> {
    not_built()
}

pub async fn dispute(_id: &str) -> laravel::Result<Returned> {
    not_built()
}

pub async fn cancel_subscription(_id: &str) -> laravel::Result<()> {
    not_built()
}

pub async fn refund_payment(_payment_intent: &str) -> laravel::Result<()> {
    not_built()
}

fn not_built<T>() -> laravel::Result<T> {
    Err(laravel::abort_with(501, "Payments are not built yet."))
}
