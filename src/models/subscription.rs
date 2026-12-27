use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

/// Stripe's own words for the state of a subscription.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SubscriptionStatus {
    Incomplete,
    IncompleteExpired,
    Trialing,
    Active,
    PastDue,
    Canceled,
    Unpaid,
    Paused,
}

/// A subscription as Stripe described it at `synced_at`. A person has one that gives Pro at most (BR-PLN-09).
#[model]
pub struct Subscription {
    pub id: Uuid,
    pub user_id: Uuid,
    pub stripe_id: String,
    pub status: SubscriptionStatus,
    pub period_start: Timestamp,
    pub period_end: Timestamp,
    #[default]
    pub cancel_at_period_end: bool,
    pub synced_at: Timestamp,
}
