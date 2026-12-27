use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// What a person holds at Stripe and in credits. Its row is locked first in every change of money; `credit_micros`
/// is changed only by `billing::wallet`.
#[model]
pub struct Wallet {
    #[key]
    pub user_id: Uuid,
    pub stripe_customer_id: Option<String>,
    /// Below zero after credits that were used already were taken back (BR-PLN-18).
    #[default]
    pub credit_micros: i64,
    /// The Checkout page the person was last sent to, to be closed before another one opens.
    pub open_checkout_id: Option<String>,
    pub updated_at: Timestamp,
}
