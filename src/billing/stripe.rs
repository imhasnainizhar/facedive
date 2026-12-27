//! The calls to Stripe and the check of its webhook signature. The only file that knows Stripe's shapes, read from its
//! OpenAPI file of this version.

use std::collections::HashMap;
use std::sync::LazyLock;

use hmac::{Hmac, KeyInit, Mac};
use laravel::http::Method;
use laravel::http::client::reqwest::redirect::Policy;
use laravel::http::client::{Backoff, Client, Error as HttpError, PendingRequest, Response};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::url;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use sha2::Sha256;

use super::CreditPack;
use super::sync::Refusal;
use crate::config::facedive::{Facedive, Payments};
use crate::models::{SubscriptionStatus, User};

pub const API_VERSION: &str = "2026-12-16.endive";

const MICROS_PER_CENT: i64 = 10_000;

/// How old a signed call may be, so that a recorded one is worth nothing later.
const SIGNATURE_SECONDS: i64 = 300;

/// The name under which a Checkout page carries what it sells. Pages without it were not opened by Facedive.
const SALE_FIELD: &str = "facedive_sale";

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

impl Sale {
    const ALL: [Self; 4] = [
        Self::Pro,
        Self::Credits(CreditPack::Ten),
        Self::Credits(CreditPack::Twenty),
        Self::Credits(CreditPack::Fifty),
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Pro => "pro",
            Self::Credits(CreditPack::Ten) => "credits_10",
            Self::Credits(CreditPack::Twenty) => "credits_20",
            Self::Credits(CreditPack::Fifty) => "credits_50",
        }
    }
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
    /// It can still be paid.
    pub open: bool,
    pub paid: bool,
    pub subscription_id: Option<String>,
    pub payment_intent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub id: String,
    pub customer_id: String,
    pub status: SubscriptionStatus,
    pub created_at: Timestamp,
    pub period_start: Timestamp,
    pub period_end: Timestamp,
    pub cancel_at_period_end: bool,
    pub latest_invoice: Option<String>,
}

/// `period_*` is that of its subscription line. `subscription_id` is `None` unless it is the bill of a whole month.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invoice {
    pub id: String,
    pub customer_id: String,
    pub subscription_id: Option<String>,
    pub payment_intent: Option<String>,
    pub paid: bool,
    pub paid_micros: i64,
    pub period_start: Timestamp,
    pub period_end: Timestamp,
}

/// Money that went back, by a refund or a dispute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Returned {
    pub id: String,
    pub payment_intent: Option<String>,
    pub micros: i64,
    /// `false` when the money is with us after all: the refund failed, the dispute was won or is only a question.
    pub away: bool,
}

#[derive(Deserialize)]
struct Listed<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
struct EventPage {
    data: Vec<Value>,
    has_more: bool,
}

#[derive(Deserialize)]
struct BillOfPayment {
    invoice: String,
}

#[derive(Deserialize)]
struct OnlyId {
    id: String,
}

#[derive(Deserialize)]
struct OnlyUrl {
    url: String,
}

#[derive(Deserialize)]
struct NewCheckout {
    id: String,
    url: String,
}

#[derive(Deserialize)]
struct SessionBody {
    status: Option<String>,
    payment_status: String,
    customer: Option<String>,
    subscription: Option<String>,
    payment_intent: Option<String>,
    metadata: Option<HashMap<String, String>>,
}

impl SessionBody {
    fn into_session(self) -> Option<Session> {
        let name = self.metadata?.remove(SALE_FIELD)?;

        Some(Session {
            customer_id: self.customer?,
            sale: Sale::ALL.into_iter().find(|sale| sale.name() == name)?,
            open: self.status.as_deref() == Some("open"),
            paid: self.payment_status == "paid",
            subscription_id: self.subscription,
            payment_intent: self.payment_intent,
        })
    }
}

#[derive(Deserialize)]
struct SubscriptionBody {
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
struct SubscriptionItem {
    current_period_start: i64,
    current_period_end: i64,
}

impl SubscriptionBody {
    fn into_subscription(self) -> laravel::Result<Subscription> {
        let item = self.items.data.first().ok_or_else(unreadable)?;

        Ok(Subscription {
            status: self.status,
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
struct InvoiceBody {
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
struct InvoiceParent {
    subscription_details: Option<InvoiceSubscription>,
}

#[derive(Deserialize)]
struct InvoiceSubscription {
    subscription: String,
}

#[derive(Deserialize)]
struct InvoiceLine {
    period: Period,
    parent: Option<LineParent>,
}

#[derive(Clone, Copy, Deserialize)]
struct Period {
    start: i64,
    end: i64,
}

#[derive(Deserialize)]
struct LineParent {
    subscription_item_details: Option<LineSubscription>,
}

#[derive(Deserialize)]
struct LineSubscription {
    proration: bool,
}

#[derive(Deserialize)]
struct InvoicePayment {
    status: String,
    payment: PaymentOfInvoice,
}

#[derive(Deserialize)]
struct PaymentOfInvoice {
    payment_intent: Option<String>,
}

impl InvoiceBody {
    fn into_invoice(self) -> laravel::Result<Invoice> {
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
            paid_micros: self.amount_paid * MICROS_PER_CENT,
            period_start: moment(period.start)?,
            period_end: moment(period.end)?,
        })
    }
}

/// While a refund has one of these states, its money left us or is about to.
fn refund_is_away(status: &str) -> bool {
    !matches!(status, "failed" | "canceled")
}

/// The `warning_` states are questions of the bank that take no money yet.
fn dispute_is_away(status: &str) -> bool {
    !matches!(status, "won" | "prevented") && !status.starts_with("warning_")
}

/// A refund and a dispute have these fields in common.
#[derive(Deserialize)]
struct ReturnedBody {
    id: String,
    amount: i64,
    currency: String,
    status: Option<String>,
    payment_intent: Option<String>,
}

impl ReturnedBody {
    fn into_returned(self, away: impl Fn(&str) -> bool) -> laravel::Result<Returned> {
        // Facedive sells in dollars only, so another currency cannot be counted in credits.
        if self.currency != "usd" {
            return Err(unreadable());
        }

        Ok(Returned {
            away: self.status.as_deref().is_none_or(away),
            id: self.id,
            payment_intent: self.payment_intent,
            micros: self.amount * MICROS_PER_CENT,
        })
    }
}

/// The event in a webhook call, or `None` when `signature` (the `Stripe-Signature` header) does not vouch for `body`.
pub fn read_event(body: &[u8], signature: &str, now: Timestamp) -> laravel::Result<Option<Event>> {
    let config = laravel::config();
    let Some(payments) = config.section::<Facedive>().payments() else {
        return Ok(None);
    };
    if !vouches(payments.webhook_secret, body, signature, now) {
        return Ok(None);
    }

    let event: Value = serde_json::from_slice(body).map_err(|_| laravel::abort(400))?;

    Ok(Some(event_of(&event).or_abort(400)?))
}

fn event_of(event: &Value) -> Option<Event> {
    let text = |value: &Value| value.as_str().map(str::to_owned);

    Some(Event {
        id: text(&event["id"])?,
        kind: text(&event["type"])?,
        // Some kinds are about an object without an id. None of them is carried out.
        object_id: text(&event["data"]["object"]["id"]).unwrap_or_default(),
    })
}

/// The header is `t=<seconds>,v1=<hex>`, with several `v1` while the secret is being changed. As in Stripe's own
/// libraries, any `v1` will do and only an old time is refused.
fn vouches(secret: &str, body: &[u8], signature: &str, now: Timestamp) -> bool {
    let parts = || signature.split(',').filter_map(|part| part.trim().split_once('='));
    let Some((_, time)) = parts().find(|(name, _)| *name == "t") else {
        return false;
    };
    if !time
        .parse::<i64>()
        .is_ok_and(|sent| sent >= now.as_second() - SIGNATURE_SECONDS)
    {
        return false;
    }

    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(time.as_bytes());
    mac.update(b".");
    mac.update(body);

    parts()
        .filter(|(name, _)| *name == "v1")
        .filter_map(|(_, hex)| from_hex(hex))
        .any(|given| mac.clone().verify_slice(&given).is_ok())
}

fn from_hex(hex: &str) -> Option<Vec<u8>> {
    hex.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

pub async fn create_customer(user: &User) -> laravel::Result<String> {
    let form = [
        ("email", user.email.clone()),
        ("metadata[facedive_user]", user.id.to_string()),
    ];
    let customer: OnlyId = read(
        call(Method::POST, "/v1/customers", "")?
            .header("idempotency-key", format!("customer:{}", user.id))
            .form(form),
    )
    .await?;

    Ok(customer.id)
}

/// `key` makes a double click open one page.
pub async fn open_checkout(customer_id: &str, sale: Sale, key: Uuid) -> laravel::Result<Checkout> {
    let mut form = vec![
        ("customer", customer_id.to_owned()),
        ("success_url", url::to("/settings/plan?payment=done")),
        ("cancel_url", url::to("/settings/plan?payment=cancelled")),
        ("line_items[0][quantity]", "1".to_owned()),
        // Credits count one to one in dollars, so the page must not turn the price into another currency.
        ("adaptive_pricing[enabled]", "false".to_owned()),
        ("metadata[facedive_sale]", sale.name().to_owned()),
    ];
    match sale {
        Sale::Pro => form.extend([
            ("mode", "subscription".to_owned()),
            (
                "line_items[0][price]",
                with_payments(|payments| payments.pro_price.to_owned())?,
            ),
        ]),
        Sale::Credits(pack) => form.extend([
            ("mode", "payment".to_owned()),
            ("line_items[0][price_data][currency]", "usd".to_owned()),
            (
                "line_items[0][price_data][unit_amount]",
                (pack.micros() / MICROS_PER_CENT).to_string(),
            ),
            ("line_items[0][price_data][product_data][name]", "AI credits".to_owned()),
        ]),
    }

    let page: NewCheckout = read(
        call(Method::POST, "/v1/checkout/sessions", "")?
            .header(
                "idempotency-key",
                format!("checkout:{customer_id}:{}:{key}", sale.name()),
            )
            .form(form),
    )
    .await?;

    Ok(Checkout {
        id: page.id,
        url: page.url,
    })
}

/// Makes sure that a page can no longer be paid. One that was paid or closed already is fine.
pub async fn expire_checkout(id: &str) -> laravel::Result<()> {
    match call(Method::POST, "/v1/checkout/sessions/{id}/expire", id)?.await {
        Ok(_) => Ok(()),
        Err(error) if refused(&error) && !session(id).await?.is_some_and(|page| page.open) => Ok(()),
        Err(error) => Err(unreachable(error)),
    }
}

/// The address of the page where the person manages the payment.
pub async fn open_portal(customer_id: &str) -> laravel::Result<String> {
    let form = [
        ("customer", customer_id.to_owned()),
        ("return_url", url::to("/settings/plan")),
    ];
    let portal: OnlyUrl = read(call(Method::POST, "/v1/billing_portal/sessions", "")?.form(form)).await?;

    Ok(portal.url)
}

/// `None` for a page that Facedive did not open.
pub async fn session(id: &str) -> laravel::Result<Option<Session>> {
    let body: SessionBody = read(call(Method::GET, "/v1/checkout/sessions/{id}", id)?).await?;

    Ok(body.into_session())
}

/// The page on which a payment was made, if it was one of Facedive's.
pub async fn session_of_payment(payment_intent: &str) -> laravel::Result<Option<Session>> {
    let found: Listed<SessionBody> =
        read(call(Method::GET, "/v1/checkout/sessions", "")?.query([("payment_intent", payment_intent)])).await?;

    Ok(found.data.into_iter().find_map(SessionBody::into_session))
}

pub async fn subscription(id: &str) -> laravel::Result<Subscription> {
    let body: SubscriptionBody = read(call(Method::GET, "/v1/subscriptions/{id}", id)?).await?;

    body.into_subscription()
}

/// All of a customer's subscriptions, ended ones too.
pub async fn subscriptions_of(customer_id: &str) -> laravel::Result<Vec<Subscription>> {
    let found: Listed<SubscriptionBody> = read(call(Method::GET, "/v1/subscriptions", "")?.query([
        ("customer", customer_id),
        ("status", "all"),
        ("limit", "100"),
    ]))
    .await?;

    found
        .data
        .into_iter()
        .map(SubscriptionBody::into_subscription)
        .collect()
}

pub async fn invoice(id: &str) -> laravel::Result<Invoice> {
    let body: InvoiceBody = read(call(Method::GET, "/v1/invoices/{id}", id)?.query([("expand[]", "payments")])).await?;

    body.into_invoice()
}

pub async fn refund(id: &str) -> laravel::Result<Returned> {
    let body: ReturnedBody = read(call(Method::GET, "/v1/refunds/{id}", id)?).await?;

    body.into_returned(refund_is_away)
}

pub async fn dispute(id: &str) -> laravel::Result<Returned> {
    let body: ReturnedBody = read(call(Method::GET, "/v1/disputes/{id}", id)?).await?;

    body.into_returned(dispute_is_away)
}

pub async fn refunds_of(payment_intent: &str) -> laravel::Result<Vec<Returned>> {
    returned_of("/v1/refunds", payment_intent, refund_is_away).await
}

pub async fn disputes_of(payment_intent: &str) -> laravel::Result<Vec<Returned>> {
    returned_of("/v1/disputes", payment_intent, dispute_is_away).await
}

async fn returned_of(path: &str, payment_intent: &str, away: fn(&str) -> bool) -> laravel::Result<Vec<Returned>> {
    let found: Listed<ReturnedBody> =
        read(call(Method::GET, path, "")?.query([("payment_intent", payment_intent), ("limit", "100")])).await?;

    found.data.into_iter().map(|body| body.into_returned(away)).collect()
}

/// The bill that a payment paid, if it paid one.
pub async fn invoice_of_payment(payment_intent: &str) -> laravel::Result<Option<Invoice>> {
    let found: Listed<BillOfPayment> = read(call(Method::GET, "/v1/invoice_payments", "")?.query([
        ("payment[type]", "payment_intent"),
        ("payment[payment_intent]", payment_intent),
    ]))
    .await?;

    match found.data.first() {
        Some(bill) => invoice(&bill.invoice).await.map(Some),
        None => Ok(None),
    }
}

/// The events of these kinds (at most 20) since a moment, the newest first. Stripe keeps them for 30 days.
pub async fn events_since(since: Timestamp, kinds: &[&str]) -> laravel::Result<Vec<Event>> {
    let mut events: Vec<Event> = Vec::new();

    loop {
        let mut query = vec![
            ("limit", "100".to_owned()),
            ("created[gte]", since.as_second().to_string()),
        ];
        query.extend(kinds.iter().map(|kind| ("types[]", (*kind).to_owned())));
        query.extend(events.last().map(|last| ("starting_after", last.id.clone())));

        let page: EventPage = read(call(Method::GET, "/v1/events", "")?.query(query)).await?;
        let known = events.len();
        for event in &page.data {
            events.push(event_of(event).ok_or_else(unreadable)?);
        }
        if !page.has_more || events.len() == known {
            return Ok(events);
        }
    }
}

/// Ends a subscription at once.
pub async fn cancel_subscription(id: &str) -> laravel::Result<()> {
    send(call(Method::DELETE, "/v1/subscriptions/{id}", id)?).await?;

    Ok(())
}

/// Gives a whole payment back. One that was given back before is fine.
pub async fn refund_payment(payment_intent: &str) -> laravel::Result<()> {
    let sent = call(Method::POST, "/v1/refunds", "")?
        .header("idempotency-key", format!("refund:{payment_intent}"))
        .form([("payment_intent", payment_intent)])
        .await;

    match sent {
        Ok(_) => Ok(()),
        Err(error) if error_code(&error).as_deref() == Some("charge_already_refunded") => Ok(()),
        Err(error) => Err(unreachable(error)),
    }
}

/// Follows no redirect: the key goes to Stripe and nowhere else.
static CLIENT: LazyLock<Client> =
    LazyLock::new(|| Client::new().configure_transport(|transport| transport.redirect(Policy::none())));

/// A request with the key, tried again as Stripe's own libraries do. `id` fills `{id}` of the path.
fn call(method: Method, path: &str, id: &str) -> laravel::Result<PendingRequest> {
    with_payments(|payments| {
        CLIENT
            .request(method, format!("{}{path}", payments.base_url))
            .url_parameters([("id", id)])
            .token(payments.secret_key)
            .header("stripe-version", API_VERSION)
            .timeout(10.seconds())
            .retry(3, Backoff::exponential(300.milliseconds()))
            .retry_when(|error, _| match error {
                HttpError::Connection(_) => true,
                HttpError::Status(response) => {
                    matches!(response.status().as_u16(), 409 | 429) || response.server_error()
                }
                _ => false,
            })
            .total_timeout(25.seconds())
    })
}

fn with_payments<T>(use_them: impl FnOnce(Payments<'_>) -> T) -> laravel::Result<T> {
    let config = laravel::config();
    let payments = config.section::<Facedive>().payments().ok_or(Refusal::PaymentsClosed)?;

    Ok(use_them(payments))
}

async fn send(request: PendingRequest) -> laravel::Result<Response> {
    request.await.map_err(unreachable)
}

async fn read<T: DeserializeOwned>(request: PendingRequest) -> laravel::Result<T> {
    send(request).await?.json().map_err(unreachable)
}

/// Whether Stripe understood the request and said no.
fn refused(error: &HttpError) -> bool {
    error.response().is_some_and(Response::client_error)
}

fn error_code(error: &HttpError) -> Option<String> {
    let body: Value = error.response()?.json().ok()?;

    body["error"]["code"].as_str().map(str::to_owned)
}

/// What happened goes to the log; the person reads that it did not work.
fn unreachable(error: HttpError) -> laravel::Error {
    laravel::report(error);

    laravel::abort_with(502, "The payment service could not be reached. Try again in a moment.")
}

fn unreadable() -> laravel::Error {
    laravel::abort_with(502, "The payment service sent something Facedive cannot read.")
}

fn moment(seconds: i64) -> laravel::Result<Timestamp> {
    Timestamp::from_second(seconds).map_err(|_| unreadable())
}
