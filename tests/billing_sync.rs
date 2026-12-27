mod common;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use app::billing::wallet::{self, Cost, Work};
use app::billing::{ALLOWANCE_MICROS, MICROS_PER_DOLLAR};
use app::models::{
    Allowance, CreditEntry, Plan, PowerKind, Repeats, Run, RunPlan, RunState, StripeEvent, User, Wallet,
};
use common::person;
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

const DOLLAR: i64 = MICROS_PER_DOLLAR;
const SECRET: &str = "whsec_test";
const JANUARY: &str = "2027-01-01T00:00:00Z";
const FEBRUARY: &str = "2027-02-01T00:00:00Z";
const MARCH: &str = "2027-03-01T00:00:00Z";

fn unpaid_platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

fn platform() -> Application {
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
struct Shop(Arc<Mutex<Books>>);

#[derive(Default)]
struct Books {
    objects: BTreeMap<String, Value>,
    answers: BTreeMap<String, Value>,
    refunded: Vec<String>,
    count: usize,
    /// Calls whose method and path contain this get a 503.
    down: Option<&'static str>,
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
    fn open() -> (Self, client::HttpFake) {
        let shop = Self::default();
        let stripe = shop.clone();
        let http = client::fake()
            .with("https://api.stripe.com/*", move |request: &Request| {
                stripe.answer(request)
            })
            .prevent_stray_requests();

        (shop, http)
    }

    fn books(&self) -> MutexGuard<'_, Books> {
        self.0.lock().expect("no test panics while holding the books")
    }

    fn down(&self, part: impl Into<Option<&'static str>>) {
        self.books().down = part.into();
    }

    fn set(&self, id: &str, changes: Value) {
        let mut books = self.books();
        let object = books.objects.get_mut(id).expect("a known object");
        for (field, value) in changes.as_object().expect("fields") {
            object[field] = value.clone();
        }
    }

    fn add(&self, id: &str, object: Value) {
        self.books().objects.insert(id.to_owned(), object);
    }

    fn get(&self, id: &str) -> Value {
        self.books().objects[id].clone()
    }

    fn ids(&self, prefix: &str) -> Vec<String> {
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
        if books
            .down
            .is_some_and(|down| format!("{} {path}", request.method()).contains(down))
        {
            return client::response().status(503);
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
                // The newest first, in pages of two.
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
        let key = request.header("idempotency-key").map(str::to_owned);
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
    fn pay(&self, page: &str) -> String {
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
    fn bill(&self, subscription: &str, start: &str, end: &str, payment: Option<&str>) -> String {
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
                // The invoice's own period is the month before, as Stripe has it on a renewal.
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
                "items": { "data": [{ "current_period_start": start, "current_period_end": end }] },
            }),
        );
        id
    }

    /// Something happened at Stripe, and the call about it never came.
    fn untold(&self, event: &str, kind: &str, object: &str) {
        let created = laravel::now().timestamp().as_second();
        self.add(
            event,
            json!({ "id": event, "type": kind, "created": created, "data": { "object": { "id": object } } }),
        );
    }

    fn give_back(&self, id: &str, payment: &str, dollars: i64, status: &str) {
        self.add(
            id,
            json!({ "id": id, "amount": dollars * 100, "currency": "usd", "status": status, "payment_intent": payment }),
        );
    }
}

fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a moment")
}

fn seconds(moment: &str) -> i64 {
    at(moment).as_second()
}

fn body_of(event: &str, kind: &str, object: &str) -> String {
    json!({ "id": event, "type": kind, "data": { "object": { "id": object } } }).to_string()
}

fn sign(secret: &str, sent_at: i64, body: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("{sent_at}.{body}").as_bytes());

    mac.finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

async fn call(app: &Application, signature: &str, body: &str) -> TestResponse {
    app.post("/stripe/webhook")
        .header("content-type", "application/json")
        .header("stripe-signature", signature)
        .body(body.to_owned())
        .await
}

/// Stripe sends an event of its own id, signed now.
async fn tell_as(app: &Application, event: &str, kind: &str, object: &str) -> TestResponse {
    let body = body_of(event, kind, object);
    let now = laravel::now().timestamp().as_second();

    call(app, &format!("t={now},v1={}", sign(SECRET, now, &body)), &body).await
}

async fn tell(app: &Application, kind: &str, object: &str) {
    tell_as(app, &format!("evt_{}", uuid7()), kind, object)
        .await
        .assert_ok();
}

async fn upgrade(app: &Application, user: &User, key: Uuid) -> TestResponse {
    app.post("/billing/upgrade")
        .acting_as(user)
        .json(json!({ "key": key }))
        .await
}

async fn buy(app: &Application, user: &User, key: Uuid, dollars: u32) -> TestResponse {
    let user = again(user).await;
    app.post("/billing/credits")
        .acting_as(&user)
        .json(json!({ "key": key, "dollars": dollars }))
        .await
}

/// The id of the page that the answer sends the person to.
fn page_of(answer: TestResponse) -> String {
    let body: Value = answer.assert_ok().json();
    body["url"]
        .as_str()
        .expect("an address")
        .rsplit('/')
        .next()
        .unwrap()
        .to_owned()
}

async fn plan_after_refresh(app: &Application, user: &User) -> Value {
    let body: Value = app.post("/billing/refresh").acting_as(user).await.assert_ok().json();
    body["plan"].clone()
}

async fn again(user: &User) -> User {
    User::find(user.id).await.unwrap().expect("the person")
}

async fn is_pro(user: &User) -> bool {
    again(user).await.plan == Plan::Pro
}

async fn credits(user: &User) -> i64 {
    wallet::left(user.id).await.unwrap().credit_micros
}

async fn months(user: &User) -> usize {
    let months = Allowance::query().filter(Allowance::user_id.eq(user.id)).get().await;
    months.unwrap().len()
}

async fn spend(user: &User, micros: i64) -> laravel::Result<()> {
    let work = Work::Learning { request_id: uuid7() };
    wallet::charge(user.id, work, "claude-opus-5-6", Cost::Real(micros)).await?;

    Ok(())
}

async fn a_run(owner: &User) -> laravel::Result<Uuid> {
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

/// A person who paid for January on the 10th, with the id of the subscription.
async fn on_pro(app: &Application, shop: &Shop, email: &str) -> laravel::Result<(User, String)> {
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = person(email).await?;
    let page = page_of(upgrade(app, &user, uuid7()).await);
    let subscription = shop.pay(&page);
    tell(app, "checkout.session.completed", &page).await;
    assert!(is_pro(&user).await);

    Ok((user, subscription))
}

#[laravel::test(app = platform)]
async fn a_forged_old_or_changed_call_changes_nothing(app: Application) -> laravel::Result<()> {
    let (shop, http) = Shop::open();
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = person("a@example.com").await?;
    let page = page_of(upgrade(&app, &user, uuid7()).await);
    shop.pay(&page);
    let calls = http.sent().len();

    let body = body_of("evt_1", "checkout.session.completed", &page);
    let now = laravel::now().timestamp().as_second();
    let good = sign(SECRET, now, &body);
    let old = now - 301;
    for signature in [
        String::new(),
        format!("v1={good}"),
        format!("t={now}"),
        format!("t={now},v1={}", sign("whsec_other", now, &body)),
        format!("t={now},v0={good}"),
        format!("t={old},v1={}", sign(SECRET, old, &body)),
        format!("t={now},v1={}", sign(SECRET, old, &body)),
    ] {
        call(&app, &signature, &body).await.assert_status(400);
    }
    let other = body_of("evt_1", "invoice.paid", &page);
    call(&app, &format!("t={now},v1={good}"), &other)
        .await
        .assert_status(400);
    assert_eq!(
        http.sent().len(),
        calls,
        "nothing is asked for a call that is not Stripe's"
    );
    assert!(!is_pro(&user).await);

    // While the secret is being changed Stripe signs with both.
    let both = format!("t={now},v1={},v1={good}", sign("whsec_other", now, &body));
    call(&app, &both, &body).await.assert_ok();
    assert!(is_pro(&user).await);

    Ok(())
}

#[laravel::test(app = platform)]
async fn events_that_come_twice_or_in_the_wrong_order_give_one_month_and_end_on_what_is_true(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = person("a@example.com").await?;
    let page = page_of(upgrade(&app, &user, uuid7()).await);
    let subscription = shop.pay(&page);
    let bill = shop.ids("in").remove(0);

    for _ in 0..2 {
        tell_as(&app, "evt_1", "invoice.paid", &bill).await.assert_ok();
        tell_as(&app, "evt_2", "customer.subscription.updated", &subscription)
            .await
            .assert_ok();
        tell_as(&app, "evt_3", "customer.subscription.created", &subscription)
            .await
            .assert_ok();
        tell_as(&app, "evt_4", "checkout.session.completed", &page)
            .await
            .assert_ok();
    }
    tell(&app, "invoice.paid", &bill).await;
    assert!(is_pro(&user).await);
    assert_eq!(months(&user).await, 1);
    let left = wallet::left(user.id).await?;
    assert_eq!(left.micros, ALLOWANCE_MICROS);
    assert_eq!(StripeEvent::query().get().await?.len(), 5);

    // The end is heard of first, the start of it all last.
    shop.set(&subscription, json!({ "status": "canceled" }));
    tell(&app, "customer.subscription.deleted", &subscription).await;
    assert!(!is_pro(&user).await);
    tell(&app, "customer.subscription.created", &subscription).await;
    tell(&app, "invoice.paid", &bill).await;
    assert!(!is_pro(&user).await);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_payment_whose_event_never_comes_is_found_by_the_page_and_by_the_tick(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    app.travel_to(at("2027-01-10T12:00:00Z"));

    let back = person("back@example.com").await?;
    shop.pay(&page_of(upgrade(&app, &back, uuid7()).await));
    let plan = plan_after_refresh(&app, &back).await;
    assert_eq!((&plan["plan"], &plan["renewsAt"]), (&json!("pro"), &json!(FEBRUARY)));
    assert_eq!(
        plan["allowance"],
        json!({ "usedMicros": 0, "grantedMicros": ALLOWANCE_MICROS })
    );

    // This one closed the browser after paying, for Pro and later for credits.
    let gone = person("gone@example.com").await?;
    let subscription = shop.pay(&page_of(upgrade(&app, &gone, uuid7()).await));
    app.travel(5.minutes());
    app.tick("billing").await?;
    assert!(is_pro(&gone).await);
    shop.pay(&page_of(buy(&app, &gone, uuid7(), 20).await));
    app.travel(5.minutes());
    app.tick("billing").await?;
    assert_eq!(credits(&gone).await, 20 * DOLLAR);

    // Nothing is heard of the renewal, and then nothing of the end.
    shop.bill(&subscription, FEBRUARY, MARCH, Some("pi_feb"));
    app.travel_to(at("2027-02-01T02:00:00Z"));
    app.tick("billing").await?;
    assert_eq!(months(&gone).await, 2);
    shop.set(&subscription, json!({ "status": "canceled" }));
    app.travel(25.hours());
    app.tick("billing").await?;
    assert!(!is_pro(&gone).await);

    Ok(())
}

#[laravel::test(app = platform)]
async fn two_tabs_that_upgrade_leave_one_page_and_one_subscription(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = person("a@example.com").await?;

    let key = uuid7();
    let first = page_of(upgrade(&app, &user, key).await);
    assert_eq!(page_of(upgrade(&app, &user, key).await), first, "a double click");
    let asked = shop.get(&first)["asked"].clone();
    assert_eq!(asked["line_items[0][price]"], "price_pro");
    assert!(
        asked["success_url"]
            .as_str()
            .unwrap()
            .ends_with("/settings/plan?payment=done")
    );
    assert!(
        asked["cancel_url"]
            .as_str()
            .unwrap()
            .ends_with("/settings/plan?payment=cancelled")
    );

    let second = page_of(upgrade(&app, &user, uuid7()).await);
    assert_eq!(shop.get(&first)["status"], "expired");
    // The closed page is not handed out again.
    let third = page_of(upgrade(&app, &user, key).await);
    assert!(third != first && shop.get(&third)["status"] == "open");
    assert_eq!(shop.get(&second)["status"], "expired");

    // Paid, and the event is still on its way.
    let kept = shop.pay(&third);
    upgrade(&app, &user, uuid7())
        .await
        .assert_status(409)
        .assert_json(json!({ "code": "already_pro", "message": "You are on Pro already." }));

    // Both pages were paid after all.
    shop.set(&second, json!({ "status": "open" }));
    let extra = shop.pay(&second);
    let extra_bill = shop.get(&extra)["latest_invoice"].as_str().unwrap().to_owned();
    let extra_payment = shop.get(&extra_bill)["payments"]["data"][0]["payment"]["payment_intent"].clone();
    shop.down("DELETE");
    tell_as(&app, "evt_1", "invoice.paid", &extra_bill)
        .await
        .assert_server_error();
    shop.down(None);
    tell_as(&app, "evt_1", "invoice.paid", &extra_bill).await.assert_ok();

    assert_eq!(shop.get(&kept)["status"], "active");
    assert_eq!(shop.get(&extra)["status"], "canceled");
    assert_eq!(json!(shop.books().refunded), json!([extra_payment]));
    assert!(is_pro(&user).await);
    assert_eq!(months(&user).await, 1);

    Ok(())
}

async fn wallet_customer(user: &User) -> Option<String> {
    let wallet = Wallet::query().filter(Wallet::user_id.eq(user.id)).first().await;
    wallet.unwrap().and_then(|wallet| wallet.stripe_customer_id)
}

#[laravel::test(app = platform)]
async fn pressing_buy_twice_sells_once_and_a_second_purchase_is_its_own(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    buy(&app, &user, uuid7(), 15).await.assert_unprocessable();

    let key = uuid7();
    let first = page_of(buy(&app, &user, key, 10).await);
    assert_eq!(page_of(buy(&app, &user, key, 10).await), first);
    assert_eq!(
        shop.get(&first)["asked"]["line_items[0][price_data][unit_amount]"],
        "1000"
    );

    // Paid, not heard of yet, and pressed again: the credits arrive and the new page can be paid.
    shop.pay(&first);
    let second = page_of(buy(&app, &user, key, 10).await);
    assert_ne!(second, first);
    assert_eq!(credits(&user).await, 10 * DOLLAR);
    tell(&app, "checkout.session.completed", &first).await;
    assert_eq!(credits(&user).await, 10 * DOLLAR);

    // Another amount in another tab closes the page before it.
    let third = page_of(buy(&app, &user, uuid7(), 50).await);
    assert_eq!(shop.get(&second)["status"], "expired");
    shop.pay(&third);
    tell(&app, "checkout.session.completed", &third).await;
    assert_eq!(credits(&user).await, 60 * DOLLAR);

    // A page that was finished without the money having arrived gives nothing.
    let fourth = page_of(buy(&app, &user, uuid7(), 20).await);
    shop.pay(&fourth);
    shop.set(&fourth, json!({ "payment_status": "unpaid" }));
    tell(&app, "checkout.session.completed", &fourth).await;
    assert_eq!(credits(&user).await, 60 * DOLLAR);
    shop.set(&fourth, json!({ "payment_status": "paid" }));
    tell(&app, "checkout.session.async_payment_succeeded", &fourth).await;
    assert_eq!(credits(&user).await, 80 * DOLLAR);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_failed_renewal_keeps_pro_and_starts_the_new_allowance_once_it_is_paid(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, subscription) = on_pro(&app, &shop, "a@example.com").await?;
    spend(&user, 12 * DOLLAR).await?;
    let page = app.get("/settings/plan").acting_as(&again(&user).await).await;
    page.assert_ok()
        .assert_inertia()
        .equals("money", json!({ "state": "low", "leftMicros": 3 * DOLLAR }));

    app.travel_to(at("2027-02-01T01:00:00Z"));
    let bill = shop.bill(&subscription, FEBRUARY, MARCH, None);
    shop.set(&subscription, json!({ "status": "past_due" }));
    tell(&app, "invoice.payment_failed", &bill).await;

    let plan = plan_after_refresh(&app, &user).await;
    assert_eq!(
        (&plan["plan"], &plan["paymentFailed"], &plan["allowance"]),
        (&json!("pro"), &json!(true), &Value::Null)
    );
    let page = app.get("/settings/plan").acting_as(&again(&user).await).await;
    page.assert_ok()
        .assert_inertia()
        .equals("money", json!({ "state": "paused", "leftMicros": 0 }));

    shop.set(&bill, json!({ "status": "paid" }));
    shop.set(&subscription, json!({ "status": "active" }));
    tell(&app, "invoice.paid", &bill).await;
    let plan = plan_after_refresh(&app, &user).await;
    assert_eq!(
        (&plan["paymentFailed"], &plan["renewsAt"]),
        (&json!(false), &json!(MARCH))
    );
    assert_eq!(wallet::left(user.id).await?.micros, ALLOWANCE_MICROS);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_person_who_cancels_keeps_the_month_and_can_come_back(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, subscription) = on_pro(&app, &shop, "a@example.com").await?;
    let customer = wallet_customer(&user).await.expect("a customer");
    let portal: Value = app.post("/billing/portal").acting_as(&user).await.assert_ok().json();
    assert_eq!(portal["url"], format!("https://billing.stripe.com/{customer}"));

    // Stripe's portal says it in one of two ways.
    for cancelled in [
        json!({ "cancel_at_period_end": true }),
        json!({ "cancel_at_period_end": false, "cancel_at": seconds(FEBRUARY) }),
    ] {
        shop.set(&subscription, cancelled);
        tell(&app, "customer.subscription.updated", &subscription).await;
        let plan = plan_after_refresh(&app, &user).await;
        assert_eq!(
            (&plan["plan"], &plan["endsAt"], &plan["renewsAt"]),
            (&json!("pro"), &json!(FEBRUARY), &Value::Null)
        );
    }

    app.travel_to(at("2027-02-01T00:00:10Z"));
    shop.set(&subscription, json!({ "status": "canceled" }));
    tell(&app, "customer.subscription.deleted", &subscription).await;
    let plan = plan_after_refresh(&app, &user).await;
    assert_eq!((&plan["plan"], &plan["endsAt"]), (&json!("basic"), &Value::Null));
    buy(&app, &user, uuid7(), 10)
        .await
        .assert_status(403)
        .assert_json(json!({ "code": "pro_only", "message": "Credits need Pro. Upgrade first." }));

    let page = page_of(upgrade(&app, &again(&user).await, uuid7()).await);
    assert_eq!(shop.get(&page)["customer"], customer);
    let next = shop.pay(&page);
    shop.bill(&next, FEBRUARY, MARCH, Some("pi_feb"));
    tell(&app, "checkout.session.completed", &page).await;
    let plan = plan_after_refresh(&app, &user).await;
    assert_eq!((&plan["plan"], &plan["renewsAt"]), (&json!("pro"), &json!(MARCH)));
    assert_eq!(months(&user).await, 2);

    Ok(())
}

#[laravel::test(app = platform)]
async fn refunded_or_disputed_credits_go_and_come_back_with_the_money(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    let bill = shop.ids("in").remove(0);
    let month = shop.get(&bill)["payments"]["data"][0]["payment"]["payment_intent"].clone();
    let page = page_of(buy(&app, &user, uuid7(), 20).await);
    let payment = shop.pay(&page);

    // The refund of a part is heard of before the purchase itself.
    shop.give_back("re_1", &payment, 5, "succeeded");
    tell(&app, "refund.created", "re_1").await;
    tell(&app, "refund.updated", "re_1").await;
    tell(&app, "checkout.session.completed", &page).await;
    assert_eq!(credits(&user).await, 15 * DOLLAR);

    // Credits that were used already: the AI pauses until more than the debt is there.
    spend(&user, 25 * DOLLAR).await?;
    shop.give_back("re_2", &payment, 15, "pending");
    tell(&app, "refund.created", "re_2").await;
    let left = wallet::left(user.id).await?;
    assert_eq!((left.credit_micros, left.micros), (-10 * DOLLAR, 0));

    shop.set("re_2", json!({ "status": "failed" }));
    tell(&app, "refund.failed", "re_2").await;
    tell(&app, "refund.updated", "re_2").await;
    assert_eq!(credits(&user).await, 5 * DOLLAR);

    // A question of the bank takes nothing; a dispute takes no more than was bought; a won one gives it back.
    shop.give_back("du_1", &payment, 21, "warning_needs_response");
    tell(&app, "charge.dispute.created", "du_1").await;
    assert_eq!(credits(&user).await, 5 * DOLLAR);
    shop.set("du_1", json!({ "status": "needs_response" }));
    tell(&app, "charge.dispute.updated", "du_1").await;
    assert_eq!(credits(&user).await, -10 * DOLLAR, "5 of the 20 were taken back before");
    shop.set("du_1", json!({ "status": "won" }));
    tell(&app, "charge.dispute.closed", "du_1").await;
    tell(&app, "charge.dispute.funds_reinstated", "du_1").await;
    assert_eq!(credits(&user).await, 5 * DOLLAR);

    // The month's own payment is no credit.
    shop.give_back("re_3", month.as_str().unwrap(), 30, "succeeded");
    tell(&app, "refund.created", "re_3").await;
    assert_eq!(credits(&user).await, 5 * DOLLAR);

    Ok(())
}

#[laravel::test(app = platform)]
async fn refunds_and_disputes_of_one_purchase_never_take_more_than_was_bought(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;

    for (refund, dispute, refund_first) in [("re_1", "du_1", true), ("re_2", "du_2", false)] {
        let page = page_of(buy(&app, &user, uuid7(), 20).await);
        let payment = shop.pay(&page);
        tell(&app, "checkout.session.completed", &page).await;

        let refunded = async || {
            shop.give_back(refund, &payment, 5, "succeeded");
            tell(&app, "refund.created", refund).await;
        };
        if refund_first {
            refunded().await;
        }
        shop.give_back(dispute, &payment, 20, "needs_response");
        tell(&app, "charge.dispute.created", dispute).await;
        if !refund_first {
            refunded().await;
        }
        assert_eq!(credits(&user).await, 0, "{refund} and {dispute}");

        // The dispute alone still holds all of the money.
        shop.set(refund, json!({ "status": "failed" }));
        tell(&app, "refund.failed", refund).await;
        assert_eq!(credits(&user).await, 0, "{refund} failed");
        shop.set(dispute, json!({ "status": "won" }));
        tell(&app, "charge.dispute.closed", dispute).await;
        tell(&app, "refund.updated", refund).await;
        assert_eq!(credits(&user).await, 20 * DOLLAR, "{dispute} was won");

        spend(&user, ALLOWANCE_MICROS + 20 * DOLLAR).await?;
        app.travel_to(at("2027-02-10T12:00:00Z"));
    }

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_month_refunded_in_full_ends_what_is_left_of_its_allowance(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, subscription) = on_pro(&app, &shop, "a@example.com").await?;
    let bill = shop.ids("in").remove(0);
    let january = shop.get(&bill)["payments"]["data"][0]["payment"]["payment_intent"].clone();
    let january = january.as_str().unwrap();
    let run = a_run(&user).await?;
    spend(&user, 4 * DOLLAR).await?;
    assert!(wallet::hold(user.id, run, 5 * DOLLAR).await?);

    shop.give_back("re_1", january, 10, "succeeded");
    tell(&app, "refund.created", "re_1").await;
    assert_eq!(
        wallet::left(user.id).await?.micros,
        6 * DOLLAR,
        "a part of it changes nothing"
    );

    shop.give_back("re_2", january, 20, "pending");
    tell(&app, "refund.created", "re_2").await;
    assert_eq!(wallet::left(user.id).await?.micros, 0);
    assert!(is_pro(&user).await, "until the subscription ends");
    let cost = wallet::settle(user.id, run, "claude-opus-5-6", Some(5 * DOLLAR)).await?;
    assert_eq!(
        cost.unwrap().from_allowance,
        5 * DOLLAR,
        "what the run had set aside is still its own"
    );
    assert_eq!(wallet::left(user.id).await?.micros, 0);

    shop.set("re_2", json!({ "status": "failed" }));
    tell(&app, "refund.failed", "re_2").await;
    assert_eq!(wallet::left(user.id).await?.micros, 6 * DOLLAR);

    // The refund of February is heard of before its payment.
    app.travel_to(at("2027-02-10T12:00:00Z"));
    let bill = shop.bill(&subscription, FEBRUARY, MARCH, Some("pi_feb"));
    shop.give_back("re_3", "pi_feb", 30, "succeeded");
    tell(&app, "refund.created", "re_3").await;
    tell(&app, "invoice.paid", &bill).await;
    assert!(is_pro(&user).await);
    assert_eq!(wallet::left(user.id).await?.micros, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn events_that_never_came_are_asked_for_once_a_day(app: Application) -> laravel::Result<()> {
    let (shop, http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    for (number, dollars) in [(1, 10), (2, 20)] {
        let page = page_of(buy(&app, &user, uuid7(), dollars).await);
        let payment = shop.pay(&page);
        tell(&app, "checkout.session.completed", &page).await;
        let refund = format!("re_{number}");
        shop.give_back(&refund, &payment, dollars.into(), "succeeded");
        shop.untold(&format!("evt_{number}"), "refund.created", &refund);
    }
    // One that cannot be read and one that Facedive does not carry out stand before them.
    shop.untold("evt_3", "refund.created", "re_gone");
    shop.untold("evt_4", "payout.paid", "po_1");
    shop.untold("evt_5", "refund.updated", "re_2");
    assert_eq!(credits(&user).await, 30 * DOLLAR);

    app.travel(23.hours());
    app.tick("billing-news").await?;
    assert_eq!(credits(&user).await, 0);

    let calls = http.sent().len();
    app.tick("billing-news").await?;
    assert_eq!(credits(&user).await, 0);
    let again: Vec<_> = http.sent().split_off(calls);
    assert!(
        again
            .iter()
            .all(|call| call.url().contains("/events") || call.url().contains("re_gone")),
        "what was carried out is not asked about again"
    );

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_payment_belongs_to_the_person_whose_customer_paid(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (a, _) = on_pro(&app, &shop, "a@example.com").await?;
    let (b, _) = on_pro(&app, &shop, "b@example.com").await?;
    let of_b = wallet_customer(&b).await.expect("a customer");

    // The page that A opened ends up paid by B's customer.
    let page = page_of(buy(&app, &a, uuid7(), 10).await);
    shop.pay(&page);
    shop.set(&page, json!({ "customer": of_b }));
    plan_after_refresh(&app, &a).await;
    assert!(is_pro(&a).await && is_pro(&b).await, "neither gets the other's plan");
    tell(&app, "checkout.session.completed", &page).await;
    assert_eq!((credits(&a).await, credits(&b).await), (0, 10 * DOLLAR));

    // The same key of another person is another page.
    let key = uuid7();
    let pages = [
        page_of(buy(&app, &a, key, 10).await),
        page_of(buy(&app, &b, key, 10).await),
    ];
    assert_ne!(pages[0], pages[1]);

    // Payments of the same Stripe account that have nothing to do with Facedive.
    shop.pay(&pages[1]);
    shop.set(&pages[1], json!({ "metadata": {} }));
    tell(&app, "checkout.session.completed", &pages[1]).await;
    shop.pay(&pages[0]);
    shop.set(&pages[0], json!({ "customer": "cus_unknown" }));
    tell(&app, "checkout.session.completed", &pages[0]).await;
    tell(&app, "payout.paid", "po_1").await;
    assert_eq!(CreditEntry::query().get().await?.len(), 1);

    Ok(())
}

#[laravel::test(app = platform)]
async fn when_stripe_is_down_nothing_changes_and_trying_again_works(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = person("a@example.com").await?;
    let key = uuid7();

    for step in [
        "POST customers",
        "GET subscriptions",
        "POST checkout/sessions",
        "GET checkout/sessions",
    ] {
        shop.down(step);
        upgrade(&app, &user, key).await.assert_status(502);
    }
    shop.down(None);
    let first = page_of(upgrade(&app, &user, key).await);
    assert_eq!(shop.ids("cs").len(), 1, "one page for one press");

    // Without closing the first page no second one is handed out.
    shop.down("/expire");
    upgrade(&app, &user, uuid7()).await.assert_status(502);
    assert_eq!(shop.get(&first)["status"], "open");

    let subscription = shop.pay(&first);
    let bill = shop.ids("in").remove(0);
    for (step, kind, object) in [
        ("GET checkout", "checkout.session.completed", &first),
        ("GET subscriptions", "checkout.session.completed", &first),
        ("GET invoices", "checkout.session.completed", &first),
        ("GET invoices", "invoice.paid", &bill),
        ("GET subscriptions", "customer.subscription.created", &subscription),
    ] {
        shop.down(step);
        tell_as(&app, "evt_1", kind, object).await.assert_server_error();
        app.post("/billing/refresh").acting_as(&user).await.assert_status(502);
        assert!(!is_pro(&user).await);
    }
    shop.down("");
    app.post("/billing/portal").acting_as(&user).await.assert_status(502);
    app.travel(5.minutes());
    app.tick("billing").await?;
    assert!(!is_pro(&user).await);

    shop.down(None);
    tell_as(&app, "evt_1", "checkout.session.completed", &first)
        .await
        .assert_ok();
    assert!(is_pro(&user).await);
    assert_eq!(months(&user).await, 1);

    Ok(())
}

#[laravel::test(app = unpaid_platform)]
async fn without_keys_nobody_can_pay_and_no_event_is_believed(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let user = person("a@example.com").await?;

    upgrade(&app, &user, uuid7())
        .await
        .assert_status(503)
        .assert_json(json!({ "code": "payments_closed", "message": "Payment is not open yet." }));
    assert_eq!(plan_after_refresh(&app, &user).await["paymentsOpen"], false);
    app.get("/settings/plan")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("money", Value::Null);

    let body = body_of("evt_1", "invoice.paid", "in_1");
    let now = laravel::now().timestamp().as_second();
    call(&app, &format!("t={now},v1={}", sign("", now, &body)), &body)
        .await
        .assert_status(400);
    app.tick("billing").await?;
    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn self_host_has_no_billing_at_all(app: Application) -> laravel::Result<()> {
    let user = person("a@example.com").await?;

    app.get("/settings/plan").acting_as(&user).await.assert_not_found();
    app.get("/settings/plan").await.assert_not_found();
    for path in [
        "/billing/upgrade",
        "/billing/credits",
        "/billing/portal",
        "/billing/refresh",
        "/stripe/webhook",
    ] {
        app.post(path).acting_as(&user).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
fn half_a_set_of_stripe_settings_or_a_stand_in_outside_local_stops_the_server() {
    let refusal = |mode: &str, settings: &[(&str, &str)]| {
        app::testing::configure()
            .with_env("FACEDIVE_MODE", mode)
            .with_envs(settings.iter().copied())
            .try_create()
            .err()
            .map(|refused| refused.to_string())
            .unwrap_or_default()
    };

    let half = [("STRIPE_SECRET_KEY", "sk_1"), ("STRIPE_PRO_PRICE", "price_1")];
    let refused = refusal("platform", &half);
    assert!(
        refused.contains("STRIPE_WEBHOOK_SECRET") && !refused.contains("sk_1"),
        "{refused}"
    );
    assert_eq!(refusal("self-host", &half), "", "self-host does not read them");

    let stand_in = [("FACEDIVE_STRIPE_STAND_IN_URL", "http://localhost:4011")];
    assert!(refusal("platform", &stand_in).contains("FACEDIVE_STRIPE_STAND_IN_URL"));
}
