use laravel::model::model;
use laravel::time::Timestamp;

/// An event of Stripe that was carried out, by Stripe's own id, so a repeat changes nothing (BR-PLN-19).
#[model]
pub struct StripeEvent {
    pub id: String,
    #[column("type")]
    pub kind: String,
    pub created_at: Timestamp,
}
