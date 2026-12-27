//! The shapes of docs/architecture/billing.md, "Types and routes".

use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::billing::{sync, wallet};
use crate::config::facedive::Facedive;
use crate::models::{CreditEntry, CreditKind, Plan, SubscriptionStatus, User};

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
    pub allowance: Option<AllowancePayload>,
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
}

impl PlanPayload {
    pub async fn of(user: &User) -> laravel::Result<Self> {
        let live = sync::live_subscription(user.id).await?;
        let left = wallet::left(user.id).await?;
        let purchases = CreditEntry::query()
            .filter(CreditEntry::user_id.eq(user.id) & CreditEntry::kind.eq(CreditKind::Purchase))
            .order_by(CreditEntry::created_at.desc())
            .get()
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
            allowance: left
                .allowance
                .filter(|_| !user.limits_on())
                .map(|month| AllowancePayload {
                    used_micros: month.used_micros,
                    granted_micros: month.granted_micros,
                }),
            credit_micros: left.credit_micros,
            held_micros: left.held_micros,
            purchases: purchases
                .iter()
                .map(|bought| PurchasePayload {
                    id: bought.id,
                    micros: bought.micros,
                    bought_at: bought.created_at,
                })
                .collect(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MoneyState {
    Ok,
    Low,
    Paused,
}

/// The shared prop `money`: what is left for AI (BH-PLN-21).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoneyPayload {
    pub state: MoneyState,
    pub left_micros: i64,
}

impl MoneyPayload {
    /// `None` in self-host and on Basic.
    pub async fn of(user: &User) -> laravel::Result<Option<Self>> {
        if !laravel::config().section::<Facedive>().shows_plans() || user.limits_on() {
            return Ok(None);
        }

        let left = wallet::left(user.id).await?;
        // A month that is not paid yet has no allowance, so all of it counts as used.
        let mostly_used = left
            .allowance
            .is_none_or(|month| month.used_micros * 100 >= month.granted_micros * 80);
        let state = match left.micros {
            0 => MoneyState::Paused,
            _ if mostly_used => MoneyState::Low,
            _ => MoneyState::Ok,
        };

        Ok(Some(Self {
            state,
            left_micros: left.micros,
        }))
    }
}
