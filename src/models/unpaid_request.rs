use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// A request sent to a provider on Facedive's own keys that is not charged yet. The row is written before the request
/// leaves and goes with the charge, so one that is old was left behind by a crash.
#[model]
pub struct UnpaidRequest {
    pub id: Uuid,
    pub user_id: Uuid,
    /// The step of a turn; both are `None` for a learning request.
    pub turn_id: Option<Uuid>,
    pub step: Option<i32>,
    pub model: String,
    /// What the prompt alone costs, worked out before it was sent.
    pub micros: i64,
    pub created_at: Timestamp,
}
