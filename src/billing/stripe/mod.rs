//! The calls to Stripe and the check of its webhook signature. The only module that knows Stripe's shapes, read from its
//! OpenAPI file of this version.

mod shapes;
mod webhook;

use std::fmt::Display;
use std::sync::LazyLock;

use laravel::cache;
use laravel::http::Method;
use laravel::http::client::reqwest::redirect::Policy;
use laravel::http::client::{Backoff, Client, Error as HttpError, PendingRequest, Response};
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use laravel::url;
use serde::de::DeserializeOwned;
use serde_json::Value;

use self::shapes::{
    BillOfPayment, EventPage, InvoiceBody, Listed, OnlyId, OnlyUrl, ReversalBody, SALE_FIELD, SECOND_FIELD,
    SessionBody, SubscriptionBody, dispute_is_away, refund_is_away,
};
pub use self::shapes::{Checkout, Invoice, Reversal, Sale, Session, Subscription};
use self::webhook::event_of;
pub use self::webhook::{Event, read_event};
use super::refusal::refusal;
use crate::config::facedive::{Facedive, Payments};
use crate::models::User;

pub const API_VERSION: &str = "2026-12-16.endive";

pub(super) const MICROS_PER_CENT: i64 = 10_000;

const UNREACHABLE: &str = "The payment service could not be reached. Try again in a moment.";

pub async fn create_customer(user: &User) -> laravel::Result<String> {
    let form = [
        ("email", user.email.clone()),
        ("metadata[facedive_user]", user.id.to_string()),
    ];
    let customer: OnlyId = read(
        call(Method::POST, "/v1/customers", "")?
            .header("idempotency-key", fresh_key("customer", user.id))
            .form(form),
    )
    .await?;

    Ok(customer.id)
}

pub async fn open_checkout(customer_id: &str, sale: Sale, key: Uuid) -> laravel::Result<Checkout> {
    let sale_field = format!("metadata[{SALE_FIELD}]");
    let mut form = vec![
        ("customer", customer_id.to_owned()),
        ("success_url", url::to("/settings/plan?payment=done")),
        ("cancel_url", url::to("/settings/plan?payment=cancelled")),
        ("line_items[0][quantity]", "1".to_owned()),
        // Credits count one to one in dollars, so the page must not turn the price into another currency.
        ("adaptive_pricing[enabled]", "false".to_owned()),
        (sale_field.as_str(), sale.name()),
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

    // Stripe repeats a 5xx answer to its key for a day, so the next try of this press gets another key.
    let press = format!("checkout:{customer_id}:{}:{key}", sale.name());
    let failures: u32 = cache::get(&press).await?.unwrap_or_default();
    let sent = call(Method::POST, "/v1/checkout/sessions", "")?
        .header("idempotency-key", format!("{press}:{failures}"))
        .form(form)
        .await;
    if let Err(error) = &sent
        && error.response().is_some_and(Response::server_error)
    {
        cache::put(&press, failures + 1, 24.hours()).await?;
    }

    sent.map_err(failed)?.json().map_err(failed)
}

/// Makes sure that a page can no longer be paid. One that was paid or closed already is fine.
pub async fn expire_checkout(id: &str) -> laravel::Result<()> {
    match call(Method::POST, "/v1/checkout/sessions/{id}/expire", id)?.await {
        Ok(_) => Ok(()),
        Err(error) if refused(&error) && !session(id).await?.is_some_and(|page| page.open) => Ok(()),
        Err(error) => Err(failed(error)),
    }
}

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

pub async fn session_of_payment(payment_intent: &str) -> laravel::Result<Option<Session>> {
    let found: Listed<SessionBody> =
        read(call(Method::GET, "/v1/checkout/sessions", "")?.query([("payment_intent", payment_intent)])).await?;

    Ok(found.data.into_iter().find_map(SessionBody::into_session))
}

pub async fn subscription(id: &str) -> laravel::Result<Subscription> {
    let body: SubscriptionBody = read(call(Method::GET, "/v1/subscriptions/{id}", id)?).await?;

    with_payments(|payments| body.into_subscription(payments.pro_price))?
}

/// Up to 100 of a customer's subscriptions, ended ones too.
pub async fn subscriptions_of(customer_id: &str) -> laravel::Result<Vec<Subscription>> {
    let found: Listed<SubscriptionBody> = read(call(Method::GET, "/v1/subscriptions", "")?.query([
        ("customer", customer_id),
        ("status", "all"),
        ("limit", "100"),
    ]))
    .await?;

    with_payments(|payments| {
        found
            .data
            .into_iter()
            .map(|body| body.into_subscription(payments.pro_price))
            .collect()
    })?
}

pub async fn invoice(id: &str) -> laravel::Result<Invoice> {
    let body: InvoiceBody = read(call(Method::GET, "/v1/invoices/{id}", id)?.query([("expand[]", "payments")])).await?;

    body.into_invoice()
}

pub async fn refund(id: &str) -> laravel::Result<Reversal> {
    let body: ReversalBody = read(call(Method::GET, "/v1/refunds/{id}", id)?).await?;

    Ok(body.into_reversal(refund_is_away))
}

pub async fn dispute(id: &str) -> laravel::Result<Reversal> {
    let body: ReversalBody = read(call(Method::GET, "/v1/disputes/{id}", id)?).await?;

    Ok(body.into_reversal(dispute_is_away))
}

pub async fn refunds_of(payment_intent: &str) -> laravel::Result<Vec<Reversal>> {
    reversals_of("/v1/refunds", payment_intent, refund_is_away).await
}

pub async fn disputes_of(payment_intent: &str) -> laravel::Result<Vec<Reversal>> {
    reversals_of("/v1/disputes", payment_intent, dispute_is_away).await
}

async fn reversals_of(path: &str, payment_intent: &str, away: fn(&str) -> bool) -> laravel::Result<Vec<Reversal>> {
    let found: Listed<ReversalBody> =
        read(call(Method::GET, path, "")?.query([("payment_intent", payment_intent), ("limit", "100")])).await?;

    Ok(found.data.into_iter().map(|body| body.into_reversal(away)).collect())
}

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

/// Ends a subscription at once. `false` when Stripe refused to, which is in the log.
pub async fn cancel_subscription(id: &str) -> laravel::Result<bool> {
    accepted(call(Method::DELETE, "/v1/subscriptions/{id}", id)?.await)
}

/// Gives back the whole payment of a second subscription; one that was given back before is fine. `false` when Stripe
/// refused to, which is in the log. The refund is marked, so that it is known again if it fails later.
pub async fn refund_payment(payment_intent: &str) -> laravel::Result<bool> {
    let sent = call(Method::POST, "/v1/refunds", "")?
        .header("idempotency-key", fresh_key("refund", payment_intent))
        .form([
            ("payment_intent", payment_intent.to_owned()),
            (&format!("metadata[{SECOND_FIELD}]"), "1".to_owned()),
        ])
        .await;

    match sent {
        Err(error) if error_field(&error, "code").as_deref() == Some("charge_already_refunded") => Ok(true),
        sent => accepted(sent),
    }
}

/// Another key for each call, for a request that does no harm when it is made twice: Stripe repeats the first answer to
/// a key for a day, a failure too. The tries of one call share it.
fn fresh_key(what: &str, of: impl Display) -> String {
    format!("{what}:{of}:{}", uuid7())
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
            .token(payments.secret_key.as_str())
            .header("stripe-version", API_VERSION)
            .timeout(10.seconds())
            .retry(3, Backoff::exponential(300.milliseconds()))
            .retry_when(|error, _| tried_again(error))
            .total_timeout(25.seconds())
    })
}

fn tried_again(error: &HttpError) -> bool {
    match error {
        HttpError::Connection(_) => true,
        HttpError::Status(response) => matches!(response.status().as_u16(), 409 | 429) || response.server_error(),
        _ => false,
    }
}

/// 503 `payments_closed` while Facedive has no keys.
pub fn ensure_open() -> laravel::Result<()> {
    with_payments(|_| ())
}

fn with_payments<T>(use_them: impl FnOnce(Payments<'_>) -> T) -> laravel::Result<T> {
    let config = laravel::config();
    let payments = config.section::<Facedive>().payments().ok_or_else(|| {
        refusal(
            StatusCode::SERVICE_UNAVAILABLE,
            "payments_closed",
            "Payment is not open yet.",
        )
    })?;

    Ok(use_them(payments))
}

async fn read<T: DeserializeOwned>(request: PendingRequest) -> laravel::Result<T> {
    request.await.map_err(failed)?.json().map_err(failed)
}

fn accepted(sent: Result<Response, HttpError>) -> laravel::Result<bool> {
    match sent {
        Ok(_) => Ok(true),
        Err(error) if refused(&error) => {
            laravel::report(Failure::of(&error));
            Ok(false)
        }
        Err(error) => Err(failed(error)),
    }
}

/// Any 4xx answer, rate limits and bad keys included.
fn refused(error: &HttpError) -> bool {
    error.response().is_some_and(Response::client_error)
}

fn error_field(error: &HttpError, field: &str) -> Option<String> {
    let body: Value = error.response()?.json().ok()?;

    body["error"][field].as_str().map(str::to_owned)
}

/// What the log says of a failed call. Stripe's own sentence can repeat an address or a name, so it is left out.
#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error("Stripe gave no answer")]
    NoAnswer,
    #[error("Stripe answered {status} (type {kind:?}, code {code:?}, request {request:?})")]
    Status {
        status: StatusCode,
        kind: Option<String>,
        code: Option<String>,
        request: Option<String>,
    },
    #[error("Stripe's answer has another shape than expected")]
    Shape,
    #[error("the request to Stripe could not be made")]
    Request,
}

impl Failure {
    fn of(error: &HttpError) -> Self {
        match error {
            HttpError::Connection(_) => Self::NoAnswer,
            HttpError::Status(response) => Self::Status {
                status: response.status(),
                kind: error_field(error, "type"),
                code: error_field(error, "code"),
                request: response.header("request-id").map(str::to_owned),
            },
            HttpError::Decode(_) => Self::Shape,
            _ => Self::Request,
        }
    }
}

fn failed(error: HttpError) -> laravel::Error {
    laravel::report(Failure::of(&error));

    if matches!(error, HttpError::Decode(_)) {
        return unreadable();
    }
    let for_good = refused(&error) && !tried_again(&error);
    laravel::abort_with(
        502,
        if for_good {
            "The payment service did not accept this. Trying again will not help."
        } else {
            UNREACHABLE
        },
    )
}

/// Whether a call failed because Stripe could not be reached, so that the same call may work a little later.
pub fn unreachable(error: &laravel::Error) -> bool {
    error.to_string() == UNREACHABLE
}

fn unreadable() -> laravel::Error {
    laravel::abort_with(502, "The payment service sent something Facedive cannot read.")
}
