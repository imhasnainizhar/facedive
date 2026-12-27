mod common;
#[path = "common/stripe.rs"]
mod stripe;

use app::billing::ALLOWANCE_MICROS;
use app::billing::wallet;
use app::config::facedive::Facedive;
use app::models::{CreditEntry, StripeEvent};
use common::person;
use laravel::http::client;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use serde_json::Value;
use stripe::*;

fn unpaid_platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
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
async fn what_is_left_of_a_month_goes_on_for_a_day_while_the_renewal_is_being_paid(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, subscription) = on_pro(&app, &shop, "a@example.com").await?;
    spend(&user, 10 * DOLLAR).await?;

    app.travel_to(at("2027-02-01T00:00:01Z"));
    let bill = shop.bill(&subscription, FEBRUARY, MARCH, None);
    tell(&app, "customer.subscription.updated", &subscription).await;
    spend(&user, DOLLAR).await?;
    let plan = plan_after_refresh(&app, &user).await;
    assert_eq!(
        (&plan["allowance"], &plan["leftMicros"]),
        (
            &json!({ "usedMicros": 11 * DOLLAR, "grantedMicros": ALLOWANCE_MICROS }),
            &json!(4 * DOLLAR)
        ),
    );

    app.travel_to(at("2027-02-01T23:59:59Z"));
    assert_eq!(wallet::left(user.id).await?.micros, 4 * DOLLAR);
    app.travel_to(at("2027-02-02T00:00:00Z"));
    assert_eq!(wallet::left(user.id).await?.micros, 0);

    app.travel_to(at("2027-02-01T02:00:00Z"));
    shop.set(&subscription, json!({ "status": "past_due" }));
    tell(&app, "invoice.payment_failed", &bill).await;
    assert_eq!(wallet::left(user.id).await?.micros, 0);

    // The person cancelled in January, so no payment is coming.
    shop.set(
        &subscription,
        json!({
            "status": "active", "cancel_at_period_end": true,
            "items": { "data": [{
                "current_period_start": seconds(JANUARY), "current_period_end": seconds(FEBRUARY), "price": { "id": "price_pro" },
            }] },
        }),
    );
    tell(&app, "customer.subscription.updated", &subscription).await;
    assert_eq!(wallet::left(user.id).await?.micros, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_subscription_at_another_price_gives_no_pro(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, subscription) = on_pro(&app, &shop, "a@example.com").await?;

    let mut items = shop.get(&subscription)["items"].clone();
    items["data"][0]["price"]["id"] = json!("price_yearly");
    shop.set(&subscription, json!({ "items": items }));
    tell(&app, "customer.subscription.updated", &subscription).await;
    assert!(!is_pro(&user).await);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_second_subscription_whose_refund_is_refused_blocks_nothing_and_is_refunded_later(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = person("a@example.com").await?;
    let pages = [
        page_of(upgrade(&app, &user, uuid7()).await),
        page_of(upgrade(&app, &user, uuid7()).await),
    ];
    let kept = shop.pay(&pages[1]);
    shop.set(&pages[0], json!({ "status": "open" }));
    let extra = shop.pay(&pages[0]);

    shop.refuses(("POST refunds", "charge_disputed"));
    tell(&app, "customer.subscription.created", &extra).await;
    assert_eq!(wallet::left(user.id).await?.micros, ALLOWANCE_MICROS);
    assert_eq!(
        (&shop.get(&kept)["status"], &shop.get(&extra)["status"]),
        (&json!("active"), &json!("canceled")),
    );
    app.tick("billing-news").await?;
    assert!(shop.books().refunded.is_empty());

    shop.refuses(None);
    app.tick("billing-news").await?;
    app.tick("billing-news").await?;
    assert_eq!(shop.books().refunded.len(), 1);

    Ok(())
}

#[laravel::test(app = platform)]
async fn what_stripe_says_about_a_person_stays_out_of_the_log(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let user = person("a@example.com").await?;

    shop.refuses(("POST customers", "email_invalid"));
    upgrade(&app, &user, uuid7())
        .await
        .assert_status(502)
        .assert_not_reported::<client::Error>();
    assert!(!format!("{:?}", laravel::config().section::<Facedive>().payments()).contains(SECRET));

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
    assert_eq!(
        (&plan["plan"], &plan["endsAt"], &plan["hasCustomer"]),
        (&json!("basic"), &Value::Null, &json!(true)),
    );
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
async fn after_a_failed_try_the_missed_events_are_asked_for_again_within_the_hour(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    let page = page_of(buy(&app, &user, uuid7(), 10).await);
    let payment = shop.pay(&page);
    tell(&app, "checkout.session.completed", &page).await;
    shop.give_back("re_1", &payment, 10, "succeeded");
    shop.untold("evt_1", "refund.created", "re_1");

    shop.down("GET events");
    assert!(app.tick("billing-news").await.is_err());
    shop.down(None);
    app.travel(5.minutes());
    app.tick("billing").await?;
    assert_eq!(credits(&user).await, 0);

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
