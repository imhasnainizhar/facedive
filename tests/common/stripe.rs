//! The stand-in for Stripe, and the people who pay it.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard};

use app::billing::MICROS_PER_DOLLAR;
use app::billing::wallet::{self, Cost, Work};
use app::models::{Allowance, Plan, PowerKind, Repeats, Run, RunPlan, RunState, User, Wallet};
use hmac::{Hmac, KeyInit, Mac};
use laravel::http::Method;
use laravel::http::client::{self, FakeResponse, Request};
use laravel::model::create;
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use serde_json::Value;
use sha2::Sha256;

use super::common::person;

pub const DOLLAR: i64 = MICROS_PER_DOLLAR;
pub const SECRET: &str = "whsec_test";
pub const JANUARY: &str = "2027-01-01T00:00:00Z";
pub const FEBRUARY: &str = "2027-02-01T00:00:00Z";
pub const MARCH: &str = "2027-03-01T00:00:00Z";

pub fn platform() -> Application {
    app::testing::configure()
        .with_envs([
            ("FACEDIVE_MODE", "platform"),
            ("STRIPE_SECRET_KEY", "sk_test_1"),
            ("STRIPE_WEBHOOK_SECRET", SECRET),
            ("STRIPE_PRO_PRICE", "price_pro"),
        ])
        .create()
}

/// The stand-in for Stripe. It keeps objects in the shapes of Stripe's OpenAPI file and answers our calls from them.
#[derive(Clone, Default)]
pub struct Shop(Arc<Mutex<Books>>);

#[derive(Default)]
pub struct Books {
    pub objects: BTreeMap<String, Value>,
    pub answers: BTreeMap<String, Value>,
    pub refunded: Vec<String>,
    pub count: usize,
    pub down: Option<&'static str>,
    /// A method and path that is answered with a 400 and this code.
    pub refuses: Option<(&'static str, &'static str)>,
    /// Keys whose first answer was a 503. Stripe repeats it for them.
    broken: BTreeSet<String>,
}

impl Books {
    fn next(&mut self, prefix: &str) -> String {
        self.count += 1;
        format!("{prefix}_{:03}", self.count)
    }

    fn all(&self, prefix: &str, field: &str, value: &str) -> Value {
        let mut data: Vec<_> = self
            .objects
            .iter()
            .filter(|(id, object)| id.starts_with(prefix) && object[field] == value)
            .map(|(_, object)| object.clone())
            .collect();
        data.reverse();

        json!({ "object": "list", "data": data, "has_more": false })
    }
}

fn no(status: u16, code: &str) -> FakeResponse {
    client::response()
        .status(status)
        .json(json!({ "error": { "code": code, "message": code } }))
}

fn yes(body: Value) -> FakeResponse {
    client::response().json(body)
}

impl Shop {
    pub fn open() -> (Self, client::HttpFake) {
        let shop = Self::default();
        let stripe = shop.clone();
        let http = client::fake()
            .with("https://api.stripe.com/*", move |request: &Request| {
                stripe.answer(request)
            })
            .prevent_stray_requests();

        (shop, http)
    }

    pub fn books(&self) -> MutexGuard<'_, Books> {
        self.0.lock().expect("no test panics while holding the books")
    }

    pub fn down(&self, part: impl Into<Option<&'static str>>) {
        self.books().down = part.into();
    }

    pub fn refuses(&self, refused: impl Into<Option<(&'static str, &'static str)>>) {
        self.books().refuses = refused.into();
    }

    pub fn set(&self, id: &str, changes: Value) {
        let mut books = self.books();
        let object = books.objects.get_mut(id).expect("a known object");
        for (field, value) in changes.as_object().expect("fields") {
            object[field] = value.clone();
        }
    }

    pub fn add(&self, id: &str, object: Value) {
        self.books().objects.insert(id.to_owned(), object);
    }

    pub fn get(&self, id: &str) -> Value {
        self.books().objects[id].clone()
    }

    pub fn ids(&self, prefix: &str) -> Vec<String> {
        let books = self.books();
        books
            .objects
            .keys()
            .filter(|id| id.starts_with(prefix))
            .cloned()
            .collect()
    }

    fn answer(&self, request: &Request) -> FakeResponse {
        let address = request
            .url()
            .trim_start_matches("https://api.stripe.com/v1/")
            .to_owned();
        let (path, query) = address.split_once('?').unwrap_or((&address, ""));
        let query = query.replace("%5B", "[").replace("%5D", "]");
        let parts: Vec<&str> = path.split('/').collect();
        let mut books = self.books();

        if !request.has_header("authorization", "Bearer sk_test_1")
            || !request.has_header("stripe-version", "2026-12-16.endive")
        {
            return no(401, "unauthorized");
        }
        let asked_for = format!("{} {path}", request.method());
        let key = request.header("idempotency-key").map(str::to_owned);
        if books.down.is_some_and(|down| asked_for.contains(down)) {
            books.broken.extend(key);
            return client::response().status(503);
        }
        if key.as_ref().is_some_and(|key| books.broken.contains(key)) {
            return client::response().status(503);
        }
        if let Some((_, code)) = books.refuses.filter(|(part, _)| asked_for.contains(part)) {
            return no(400, code);
        }

        if request.method() == Method::GET {
            let every = |name: &str| -> Vec<&str> {
                let pairs = query.split('&').filter_map(|pair| pair.split_once('='));
                pairs.filter(|(key, _)| *key == name).map(|(_, value)| value).collect()
            };
            let asked = |name: &str| every(name).first().copied().unwrap_or_default().to_owned();
            return match parts[..] {
                ["checkout", "sessions"] => yes(books.all("cs", "payment_intent", &asked("payment_intent"))),
                ["subscriptions"] if asked("status") == "all" => yes(books.all("sub", "customer", &asked("customer"))),
                ["refunds"] => yes(books.all("re", "payment_intent", &asked("payment_intent"))),
                ["disputes"] => yes(books.all("du", "payment_intent", &asked("payment_intent"))),
                ["invoice_payments"] => {
                    let payment = asked("payment[payment_intent]");
                    let bills = books
                        .objects
                        .values()
                        .filter(|object| object["payments"]["data"][0]["payment"]["payment_intent"] == json!(payment));
                    let data: Vec<_> = bills
                        .map(|bill| json!({ "invoice": bill["id"], "status": "paid" }))
                        .collect();
                    yes(json!({ "data": data, "has_more": false }))
                }
                // Pages of two, so that `events_since` has to page.
                ["events"] => {
                    let (kinds, before) = (every("types[]"), asked("starting_after"));
                    let since: i64 = asked("created[gte]").parse().expect("a moment");
                    let mut data: Vec<_> = books
                        .objects
                        .iter()
                        .rev()
                        .filter(|(id, _)| id.starts_with("evt") && (before.is_empty() || **id < before))
                        .map(|(_, event)| event.clone())
                        .filter(|event| kinds.contains(&event["type"].as_str().unwrap()))
                        .filter(|event| event["created"].as_i64() >= Some(since))
                        .collect();
                    let has_more = data.len() > 2;
                    data.truncate(2);
                    yes(json!({ "data": data, "has_more": has_more }))
                }
                [.., id] => match books.objects.get(id) {
                    Some(object) => yes(object.clone()),
                    None => no(404, "resource_missing"),
                },
                [] => no(404, "resource_missing"),
            };
        }

        let form = request.data();
        if let Some(answer) = key.as_ref().and_then(|key| books.answers.get(key)) {
            return yes(answer.clone());
        }
        let answer = match parts[..] {
            ["customers"] => json!({ "id": books.next("cus") }),
            ["billing_portal", "sessions"] => {
                json!({ "id": "bps_1", "url": format!("https://billing.stripe.com/{}", form["customer"].as_str().unwrap()) })
            }
            ["checkout", "sessions"] => {
                let id = books.next("cs");
                let page = json!({
                    "id": id, "object": "checkout.session", "url": format!("https://checkout.stripe.com/{id}"),
                    "amount_total": form["line_items[0][price_data][unit_amount]"].as_str().map_or(3000, |cents| cents.parse().unwrap()),
                    "status": "open", "payment_status": "unpaid", "mode": form["mode"], "customer": form["customer"],
                    "subscription": null, "payment_intent": null,
                    "metadata": { "facedive_sale": form["metadata[facedive_sale]"] },
                    "asked": form,
                });
                books.objects.insert(id, page.clone());
                page
            }
            ["checkout", "sessions", id, "expire"] => {
                let page = books.objects.get_mut(id).expect("a known page");
                if page["status"] != "open" {
                    return no(400, "resource_invalid");
                }
                page["status"] = json!("expired");
                page.clone()
            }
            ["refunds"] => {
                let payment = form["payment_intent"].as_str().unwrap().to_owned();
                if books.refunded.contains(&payment) {
                    return no(400, "charge_already_refunded");
                }
                books.refunded.push(payment);
                json!({ "id": "re_ours" })
            }
            ["subscriptions", id] if request.method() == Method::DELETE => {
                let subscription = books.objects.get_mut(id).expect("a known subscription");
                subscription["status"] = json!("canceled");
                subscription.clone()
            }
            _ => return no(404, "resource_missing"),
        };
        if let Some(key) = key {
            books.answers.insert(key, answer.clone());
        }

        yes(answer)
    }

    /// The person pays on the page, as Stripe then records it. Answers with the id of the subscription or the payment.
    pub fn pay(&self, page: &str) -> String {
        let session = self.get(page);
        assert_eq!(session["status"], "open", "{page} can no longer be paid");
        let payment = self.books().next("pi");
        self.set(page, json!({ "status": "complete", "payment_status": "paid" }));

        if session["mode"] == "payment" {
            self.set(page, json!({ "payment_intent": payment }));
            return payment;
        }

        let id = self.books().next("sub");
        self.add(
            &id,
            json!({
                "id": id, "customer": session["customer"], "status": "active", "created": seconds(JANUARY) + self.books().count as i64,
                "cancel_at_period_end": false, "cancel_at": null, "latest_invoice": null, "items": { "data": [] },
            }),
        );
        self.bill(&id, JANUARY, FEBRUARY, Some(&payment));
        self.set(page, json!({ "subscription": id }));
        id
    }

    /// The bill of a month, paid by `payment` or still open. Answers with its id.
    pub fn bill(&self, subscription: &str, start: &str, end: &str, payment: Option<&str>) -> String {
        let id = self.books().next("in");
        let customer = self.get(subscription)["customer"].clone();
        let (start, end) = (seconds(start), seconds(end));
        let paid_with = match payment {
            Some(payment) => {
                json!([{ "status": "paid", "payment": { "type": "payment_intent", "payment_intent": payment } }])
            }
            None => json!([]),
        };
        self.add(
            &id,
            json!({
                "id": id, "customer": customer, "status": if payment.is_some() { "paid" } else { "open" },
                "amount_paid": if payment.is_some() { 3000 } else { 0 },
                // The invoice's own period lies before the month, as on a Stripe renewal, so reading it instead of the
                // line's shows.
                "period_start": start - 1000, "period_end": start,
                "parent": { "type": "subscription_details", "subscription_details": { "subscription": subscription } },
                "lines": { "data": [{
                    "period": { "start": start, "end": end },
                    "parent": { "type": "subscription_item_details", "subscription_item_details": { "proration": false } },
                }] },
                "payments": { "data": paid_with },
            }),
        );
        self.set(
            subscription,
            json!({
                "latest_invoice": id,
                "items": { "data": [{ "current_period_start": start, "current_period_end": end, "price": { "id": "price_pro" } }] },
            }),
        );
        id
    }

    /// Something happened at Stripe, and the call about it never came.
    pub fn untold(&self, event: &str, kind: &str, object: &str) {
        let created = laravel::now().timestamp().as_second();
        self.add(
            event,
            json!({ "id": event, "type": kind, "created": created, "data": { "object": { "id": object } } }),
        );
    }

    pub fn give_back(&self, id: &str, payment: &str, dollars: i64, status: &str) {
        self.add(
            id,
            json!({ "id": id, "amount": dollars * 100, "currency": "usd", "status": status, "payment_intent": payment }),
        );
    }
}

pub fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a moment")
}

pub fn seconds(moment: &str) -> i64 {
    at(moment).as_second()
}

pub fn body_of(event: &str, kind: &str, object: &str) -> String {
    json!({ "id": event, "type": kind, "data": { "object": { "id": object } } }).to_string()
}

pub fn sign(secret: &str, sent_at: i64, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{sent_at}.{body}").as_bytes());

    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub async fn call(app: &Application, signature: &str, body: &str) -> TestResponse {
    app.post("/stripe/webhook")
        .header("content-type", "application/json")
        .header("stripe-signature", signature)
        .body(body.to_owned())
        .await
}

pub async fn tell_as(app: &Application, event: &str, kind: &str, object: &str) -> TestResponse {
    let body = body_of(event, kind, object);
    let now = laravel::now().timestamp().as_second();

    call(app, &format!("t={now},v1={}", sign(SECRET, now, &body)), &body).await
}

pub async fn tell(app: &Application, kind: &str, object: &str) {
    tell_as(app, &format!("evt_{}", uuid7()), kind, object)
        .await
        .assert_ok();
}

pub async fn upgrade(app: &Application, user: &User, key: Uuid) -> TestResponse {
    app.post("/billing/upgrade")
        .acting_as(user)
        .json(json!({ "key": key }))
        .await
}

pub async fn buy(app: &Application, user: &User, key: Uuid, dollars: u32) -> TestResponse {
    let user = again(user).await;
    app.post("/billing/credits")
        .acting_as(&user)
        .json(json!({ "key": key, "dollars": dollars }))
        .await
}

pub fn page_of(answer: TestResponse) -> String {
    let body: Value = answer.assert_ok().json();
    body["url"]
        .as_str()
        .expect("an address")
        .rsplit('/')
        .next()
        .unwrap()
        .to_owned()
}

pub async fn plan_after_refresh(app: &Application, user: &User) -> Value {
    let body: Value = app.post("/billing/refresh").acting_as(user).await.assert_ok().json();
    body["plan"].clone()
}

pub async fn again(user: &User) -> User {
    User::find(user.id).await.unwrap().expect("the person")
}

pub async fn is_pro(user: &User) -> bool {
    again(user).await.plan == Plan::Pro
}

pub async fn credits(user: &User) -> i64 {
    wallet::left(user.id).await.unwrap().credit_micros
}

pub async fn months(user: &User) -> usize {
    let months = Allowance::query().filter(Allowance::user_id.eq(user.id)).get().await;
    months.unwrap().len()
}

pub async fn spend(user: &User, micros: i64) -> laravel::Result<()> {
    let work = Work::Learning { request_id: uuid7() };
    wallet::charge(user.id, work, "claude-opus-5-6", Cost::Real(micros)).await?;

    Ok(())
}

pub async fn a_run(owner: &User) -> laravel::Result<Uuid> {
    let plan = create!(RunPlan {
        user: owner,
        idempotency_key: uuid7(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: PowerKind::Claude,
        model: "claude-opus-5-6",
        spend_limit_cents: 500,
        first_on: date(2027, 1, 4),
        start_minute: 540,
        repeats: Repeats::Daily,
    })
    .await?;
    let run = create!(Run {
        user_id: owner.id,
        plan_id: plan.id,
        idempotency_key: uuid7(),
        starts_at: laravel::now().timestamp(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: PowerKind::Claude,
        model: "claude-opus-5-6",
        spend_limit_cents: 500,
        state: RunState::Starting,
        check_at: laravel::now().timestamp(),
    })
    .await?;

    Ok(run.id)
}

pub async fn on_pro(app: &Application, shop: &Shop, email: &str) -> laravel::Result<(User, String)> {
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = person(email).await?;
    let page = page_of(upgrade(app, &user, uuid7()).await);
    let subscription = shop.pay(&page);
    tell(app, "checkout.session.completed", &page).await;
    assert!(is_pro(&user).await);

    Ok((user, subscription))
}

pub async fn wallet_customer(user: &User) -> Option<String> {
    let wallet = Wallet::query().filter(Wallet::user_id.eq(user.id)).first().await;
    wallet.unwrap().and_then(|wallet| wallet.stripe_customer_id)
}
