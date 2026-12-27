//! The shapes of docs/architecture/billing.md, "Types and routes".

use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::billing::sync;
use crate::billing::wallet::{self, MoneyState};
use crate::config::facedive::Facedive;
use crate::models::{CreditEntry, CreditKind, Plan, SubscriptionStatus, User, Wallet};

/// `PlanInfo` of the contract: what Settings > Plan shows (BH-PLN-20).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanPayload {
    pub plan: Plan,
    pub payments_open: bool,
    /// The next payment; `None` on Basic and once the person has cancelled.
    pub renews_at: Option<Timestamp>,
    /// The end of Pro after the person has cancelled (BR-PLN-06).
    pub ends_at: Option<Timestamp>,
    pub payment_failed: bool,
    /// There are invoices and a payment to manage at Stripe, on Basic too.
    pub has_customer: bool,
    pub allowance: Option<AllowancePayload>,
    /// What new AI work may spend, as in `money`.
    pub left_micros: i64,
    pub credit_micros: i64,
    pub held_micros: i64,
    pub purchases: Vec<PurchasePayload>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllowancePayload {
    pub used_micros: i64,
    pub granted_micros: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchasePayload {
    pub id: Uuid,
    pub micros: i64,
    pub bought_at: Timestamp,
    /// The part of the pack taken back by a refund or a dispute.
    pub refunded_micros: i64,
}

impl PlanPayload {
    pub async fn of(user: &User) -> laravel::Result<Self> {
        let live = sync::live_subscription(user.id).await?;
        let left = wallet::left(user.id).await?;
        let credits = CreditEntry::query()
            .filter(CreditEntry::user_id.eq(user.id) & CreditEntry::kind.ne(CreditKind::Use))
            .order_by(CreditEntry::created_at.desc())
            .get()
            .await?;
        let has_customer = Wallet::query()
            .filter(Wallet::user_id.eq(user.id) & Wallet::stripe_customer_id.is_not_null())
            .exists()
            .await?;
        let (renews_at, ends_at) = match &live {
            Some(live) if live.cancel_at_period_end => (None, Some(live.period_end)),
            Some(live) => (Some(live.period_end), None),
            None => (None, None),
        };

        Ok(Self {
            plan: user.plan,
            payments_open: laravel::config().section::<Facedive>().payments().is_some(),
            renews_at,
            ends_at,
            payment_failed: live.is_some_and(|live| live.status == SubscriptionStatus::PastDue),
            has_customer,
            allowance: left.allowance.map(|month| AllowancePayload {
                used_micros: month.used_micros,
                granted_micros: month.granted_micros,
            }),
            left_micros: left.micros,
            credit_micros: left.credit_micros,
            held_micros: left.held_micros,
            purchases: credits
                .iter()
                .filter(|entry| entry.kind == CreditKind::Purchase)
                .map(|bought| {
                    // What is taken back or returned is named after its payment.
                    let of_purchase = format!("{}:", bought.source);
                    let changes = credits.iter().filter(|entry| entry.source.starts_with(&of_purchase));

                    PurchasePayload {
                        id: bought.id,
                        micros: bought.micros,
                        bought_at: bought.created_at,
                        refunded_micros: -changes.map(|entry| entry.micros).sum::<i64>(),
                    }
                })
                .collect(),
        })
    }
}

/// The shared prop `money`: what is left for AI (BH-PLN-21).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoneyPayload {
    pub state: MoneyState,
    pub left_micros: i64,
}

impl MoneyPayload {
    pub async fn of(user: &User) -> laravel::Result<Option<Self>> {
        if !laravel::config().section::<Facedive>().shows_plans() || user.limits_on() {
            return Ok(None);
        }

        let left = wallet::left(user.id).await?;

        Ok(Some(Self {
            state: left.state(),
            left_micros: left.micros,
        }))
    }
}
