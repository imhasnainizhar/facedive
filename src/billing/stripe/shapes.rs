//! What Stripe answers, read from its OpenAPI file, and what Facedive takes from it.

use std::collections::HashMap;
use std::iter::once;

use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::Value;

use super::unreadable;
use crate::billing::CreditPack;
use crate::models::SubscriptionStatus;

/// The name under which a Checkout page carries what it sells. Pages without it were not opened by Facedive.
pub(super) const SALE_FIELD: &str = "facedive_sale";

/// Marks a refund that Facedive made of a second subscription's bill.
pub(super) const SECOND_FIELD: &str = "facedive_second";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sale {
    Pro,
    Credits(CreditPack),
}

impl Sale {
    pub(super) fn name(self) -> String {
        match self {
            Self::Pro => "pro".to_owned(),
            Self::Credits(pack) => format!("credits_{}", pack.dollars()),
        }
    }

    fn named(name: &str) -> Option<Self> {
        once(Self::Pro)
            .chain(CreditPack::ALL.map(Self::Credits))
            .find(|sale| sale.name() == name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Checkout {
    pub id: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub customer_id: String,
    pub sale: Sale,
    pub open: bool,
    pub paid: bool,
    /// The price with its tax, once Stripe has worked it out.
    pub total_cents: Option<i64>,
    pub subscription_id: Option<String>,
    pub payment_intent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub id: String,
    pub customer_id: String,
    pub status: SubscriptionStatus,
    /// It is paid at the price of Pro (`STRIPE_PRO_PRICE`).
    pub is_pro: bool,
    pub created_at: Timestamp,
    pub period_start: Timestamp,
    pub period_end: Timestamp,
    pub cancel_at_period_end: bool,
    pub latest_invoice: Option<String>,
}

/// `period_*` is that of its whole-month subscription line; without one it is the invoice's own, and `subscription_id`
/// is `None`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invoice {
    pub id: String,
    pub customer_id: String,
    pub subscription_id: Option<String>,
    pub payment_intent: Option<String>,
    pub paid: bool,
    pub paid_cents: i64,
    pub period_start: Timestamp,
    pub period_end: Timestamp,
}

/// A refund or a dispute; `away` says whether its money has left us.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reversal {
    pub payment_intent: Option<String>,
    /// `None` when Stripe does not say how many dollars it is about; then it counts as the whole payment.
    pub cents: Option<i64>,
    /// See `refund_is_away` and `dispute_is_away`.
    pub away: bool,
    /// A refund of a second subscription that Stripe accepted and that failed after all.
    pub our_refund_failed: bool,
}

#[derive(Deserialize)]
pub(super) struct Listed<T> {
    pub(super) data: Vec<T>,
}

#[derive(Deserialize)]
pub(super) struct EventPage {
    pub(super) data: Vec<Value>,
    pub(super) has_more: bool,
}

#[derive(Deserialize)]
pub(super) struct BillOfPayment {
    pub(super) invoice: String,
}

#[derive(Deserialize)]
pub(super) struct OnlyId {
    pub(super) id: String,
}

#[derive(Deserialize)]
pub(super) struct OnlyUrl {
    pub(super) url: String,
}

#[derive(Deserialize)]
pub(super) struct SessionBody {
    status: Option<String>,
    payment_status: String,
    amount_total: Option<i64>,
    customer: Option<String>,
    subscription: Option<String>,
    payment_intent: Option<String>,
    metadata: Option<HashMap<String, String>>,
}

impl SessionBody {
    pub(super) fn into_session(self) -> Option<Session> {
        let name = self.metadata?.remove(SALE_FIELD)?;

        Some(Session {
            customer_id: self.customer?,
            sale: Sale::named(&name)?,
            open: self.status.as_deref() == Some("open"),
            paid: self.payment_status == "paid",
            total_cents: self.amount_total,
            subscription_id: self.subscription,
            payment_intent: self.payment_intent,
        })
    }
}

#[derive(Deserialize)]
pub(super) struct SubscriptionBody {
    id: String,
    customer: String,
    status: SubscriptionStatus,
    created: i64,
    cancel_at_period_end: bool,
    cancel_at: Option<i64>,
    latest_invoice: Option<String>,
    items: Listed<SubscriptionItem>,
}

/// The period stands on the item, not on the subscription.
#[derive(Deserialize)]
pub(super) struct SubscriptionItem {
    current_period_start: i64,
    current_period_end: i64,
    price: OnlyId,
}

impl SubscriptionBody {
    pub(super) fn into_subscription(self, pro_price: &str) -> laravel::Result<Subscription> {
        let items = &self.items.data;
        let item = items
            .iter()
            .find(|item| item.price.id == pro_price)
            .or(items.first())
            .ok_or_else(unreadable)?;

        Ok(Subscription {
            status: self.status,
            is_pro: item.price.id == pro_price,
            created_at: moment(self.created)?,
            period_start: moment(item.current_period_start)?,
            period_end: moment(item.current_period_end)?,
            // Stripe's portal may set either of the two when a person cancels.
            cancel_at_period_end: self.cancel_at_period_end || self.cancel_at.is_some(),
            latest_invoice: self.latest_invoice,
            id: self.id,
            customer_id: self.customer,
        })
    }
}

#[derive(Deserialize)]
pub(super) struct InvoiceBody {
    id: String,
    customer: String,
    status: Option<String>,
    amount_paid: i64,
    period_start: i64,
    period_end: i64,
    parent: Option<InvoiceParent>,
    lines: Listed<InvoiceLine>,
    payments: Option<Listed<InvoicePayment>>,
}

#[derive(Deserialize)]
pub(super) struct InvoiceParent {
    subscription_details: Option<InvoiceSubscription>,
}

#[derive(Deserialize)]
pub(super) struct InvoiceSubscription {
    subscription: String,
}

#[derive(Deserialize)]
pub(super) struct InvoiceLine {
    period: Period,
    parent: Option<LineParent>,
}

#[derive(Clone, Copy, Deserialize)]
pub(super) struct Period {
    start: i64,
    end: i64,
}

#[derive(Deserialize)]
pub(super) struct LineParent {
    subscription_item_details: Option<LineSubscription>,
}

#[derive(Deserialize)]
pub(super) struct LineSubscription {
    proration: bool,
}

#[derive(Deserialize)]
pub(super) struct InvoicePayment {
    status: String,
    payment: PaymentOfInvoice,
}

#[derive(Deserialize)]
pub(super) struct PaymentOfInvoice {
    payment_intent: Option<String>,
}

impl InvoiceBody {
    pub(super) fn into_invoice(self) -> laravel::Result<Invoice> {
        // A line for a part of a month, after a change in the middle of it, is not a month of its own.
        let month = self
            .lines
            .data
            .iter()
            .find(|line| {
                line.parent
                    .as_ref()
                    .and_then(|parent| parent.subscription_item_details.as_ref())
                    .is_some_and(|details| !details.proration)
            })
            .map(|line| line.period);
        let subscription = self.parent.and_then(|parent| parent.subscription_details);
        let period = month.unwrap_or(Period {
            start: self.period_start,
            end: self.period_end,
        });

        Ok(Invoice {
            id: self.id,
            customer_id: self.customer,
            subscription_id: month.and(subscription).map(|details| details.subscription),
            payment_intent: self
                .payments
                .into_iter()
                .flat_map(|payments| payments.data)
                .find(|payment| payment.status == "paid")
                .and_then(|payment| payment.payment.payment_intent),
            paid: self.status.as_deref() == Some("paid"),
            paid_cents: self.amount_paid,
            period_start: moment(period.start)?,
            period_end: moment(period.end)?,
        })
    }
}

/// In any state but these two the money left us or is about to.
pub(super) fn refund_is_away(status: &str) -> bool {
    !matches!(status, "failed" | "canceled")
}

/// The `warning_` states are questions of the bank that take no money yet.
pub(super) fn dispute_is_away(status: &str) -> bool {
    !matches!(status, "won" | "prevented") && !status.starts_with("warning_")
}

#[derive(Deserialize)]
pub(super) struct ReversalBody {
    amount: i64,
    currency: String,
    status: Option<String>,
    payment_intent: Option<String>,
    metadata: Option<HashMap<String, String>>,
    /// Of a dispute: what Stripe took from our balance for it, and put back.
    balance_transactions: Option<Vec<BalanceTransaction>>,
}

#[derive(Deserialize)]
pub(super) struct BalanceTransaction {
    amount: i64,
    currency: String,
}

impl ReversalBody {
    pub(super) fn into_reversal(self, away: impl Fn(&str) -> bool) -> Reversal {
        Reversal {
            cents: self.cents(),
            away: self.status.as_deref().is_none_or(away),
            our_refund_failed: self.status.as_deref() == Some("failed")
                && self.metadata.is_some_and(|marks| marks.contains_key(SECOND_FIELD)),
            payment_intent: self.payment_intent,
        }
    }

    /// Facedive sells in dollars only, but a bank can dispute the payment in the currency of the card.
    fn cents(&self) -> Option<i64> {
        if self.currency == "usd" {
            return Some(self.amount);
        }
        let moved = self.balance_transactions.as_deref()?;
        if moved.iter().any(|one| one.currency != "usd") {
            return None;
        }

        Some(-moved.iter().map(|one| one.amount).sum::<i64>()).filter(|taken| *taken > 0)
    }
}

fn moment(seconds: i64) -> laravel::Result<Timestamp> {
    Timestamp::from_second(seconds).map_err(|_| unreadable())
}
