use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// The AI usage one paid month includes, and how much of it is used (BR-PLN-03, BR-PLN-10).
#[model]
pub struct Allowance {
    pub id: Uuid,
    pub user_id: Uuid,
    pub period_start: Timestamp,
    pub period_end: Timestamp,
    pub granted_micros: i64,
    #[default]
    pub used_micros: i64,
    pub invoice_id: String,
    /// Its bill was refunded or disputed in full (BR-PLN-18).
    pub ended_at: Option<Timestamp>,
}
