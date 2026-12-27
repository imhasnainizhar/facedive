use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CreditKind {
    Purchase,
    Refund,
    Dispute,
    /// Undoes a refund that failed or a dispute that was won (BR-PLN-18).
    Returned,
    Use,
}

/// One change of a person's credits: above zero for a purchase or a return, below zero for the rest. Never updated.
#[model]
pub struct CreditEntry {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: CreditKind,
    pub micros: i64,
    /// Unique per kind: Stripe's id of the payment, refund or dispute (also for its return), or the kind and source of the usage entry.
    pub source: String,
    pub created_at: Timestamp,
}
