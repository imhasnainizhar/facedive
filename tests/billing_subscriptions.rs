mod common;
#[path = "common/stripe.rs"]
mod stripe;

use common::person;
use laravel::http::Method;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use serde_json::{Map, Value};
use stripe::*;

fn switch_price(shop: &Shop, subscription: &str, price: &str) {
    let mut items = shop.get(subscription)["items"].clone();
    items["data"][0]["price"]["id"] = json!(price);
    shop.set(subscription, json!({ "items": items }));
}

#[laravel::test(app = platform)]
async fn upgrading_is_refused_while_stripe_has_a_subscription_that_can_still_charge(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, subscription) = on_pro(&app, &shop, "a@example.com").await?;
    switch_price(&shop, &subscription, "price_yearly");
    tell(&app, "customer.subscription.updated", &subscription).await;
    assert!(!is_pro(&user).await);
    let pages = shop.ids("cs").len();

    for status in ["active", "trialing", "past_due", "unpaid", "incomplete", "paused"] {
        shop.set(&subscription, json!({ "status": status }));
        upgrade(&app, &again(&user).await, uuid7())
            .await
            .assert_status(409)
            .assert_json(json!({
                "code": "other_subscription",
                "message": "You already have a subscription. Open Manage payment to change or end it.",
            }));
    }
    assert_eq!(shop.ids("cs").len(), pages, "no page to pay on was made");

    Ok(())
}

#[laravel::test(app = platform)]
async fn an_older_answer_does_not_bring_back_pro_after_the_price_was_switched(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, subscription) = on_pro(&app, &shop, "a@example.com").await?;

    app.travel_to(at("2027-01-10T12:05:00Z"));
    switch_price(&shop, &subscription, "price_yearly");
    tell(&app, "customer.subscription.updated", &subscription).await;
    assert!(!is_pro(&user).await);

    // Asked before the switch, stored after it.
    app.travel_to(at("2027-01-10T12:03:00Z"));
    switch_price(&shop, &subscription, "price_pro");
    tell(&app, "customer.subscription.updated", &subscription).await;
    assert!(!is_pro(&user).await);

    Ok(())
}

#[laravel::test(app = platform)]
async fn news_that_stripe_could_not_be_asked_about_is_asked_for_again_within_the_hour(
    app: Application,
) -> laravel::Result<()> {
    let (shop, http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    let page = page_of(buy(&app, &user, uuid7(), 10).await);
    let payment = shop.pay(&page);
    tell(&app, "checkout.session.completed", &page).await;

    // One that can never be read is left for the next day.
    shop.add("re_odd", json!({ "id": "re_odd" }));
    shop.untold("evt_0", "refund.created", "re_odd");
    app.tick("billing-news").await?;
    app.travel(5.minutes());
    let calls = http.sent().len();
    app.tick("billing").await?;
    assert!(!http.sent()[calls..].iter().any(|call| call.url().contains("/events")));

    shop.give_back("re_1", &payment, 10, "succeeded");
    shop.untold("evt_1", "refund.created", "re_1");
    shop.down("GET refunds/");
    app.tick("billing-news").await?;
    shop.down(None);
    app.travel(5.minutes());
    app.tick("billing").await?;
    assert_eq!(credits(&user).await, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_failed_refund_of_a_second_subscription_is_owed_again_and_tried_once_a_day(
    app: Application,
) -> laravel::Result<()> {
    let (shop, http) = Shop::open();
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = person("a@example.com").await?;
    let pages = [
        page_of(upgrade(&app, &user, uuid7()).await),
        page_of(upgrade(&app, &user, uuid7()).await),
    ];
    let kept = shop.pay(&pages[1]);
    shop.set(&pages[0], json!({ "status": "open" }));
    let extra = shop.pay(&pages[0]);
    let paid_with = |subscription: &str| {
        let bill = shop.get(subscription)["latest_invoice"].as_str().unwrap().to_owned();
        let payment = &shop.get(&bill)["payments"]["data"][0]["payment"]["payment_intent"];
        payment.as_str().unwrap().to_owned()
    };
    let (ordinary, second) = (paid_with(&kept), paid_with(&extra));
    tell(&app, "customer.subscription.created", &extra).await;
    assert_eq!(shop.books().refunded, std::slice::from_ref(&second));

    // Stripe keeps on a refund what it was sent with it.
    let sent = http.sent();
    let ours = sent
        .iter()
        .find(|call| call.method() == Method::POST && call.url().ends_with("/v1/refunds"))
        .expect("the refund");
    let metadata: Map<String, Value> = ours
        .data()
        .as_object()
        .expect("a form")
        .iter()
        .filter_map(|(key, value)| {
            let name = key.strip_prefix("metadata[")?.strip_suffix(']')?;
            Some((name.to_owned(), value.clone()))
        })
        .collect();

    // The banks refuse both refunds: ours, and one of the kept month that was made by hand.
    shop.give_back("re_1", &second, 30, "failed");
    shop.set("re_1", json!({ "metadata": metadata }));
    shop.give_back("re_2", &ordinary, 30, "failed");
    shop.books().refunded.clear();
    tell(&app, "refund.failed", "re_1").await;
    tell(&app, "refund.failed", "re_2").await;

    shop.down("GET events");
    shop.refuses(("POST refunds", "charge_disputed"));
    assert!(app.tick("billing-news").await.is_err());
    shop.refuses(None);
    app.travel(5.minutes());
    app.tick("billing").await?;
    assert!(
        shop.books().refunded.is_empty(),
        "not with every try for the missed news"
    );

    assert!(app.tick("billing-news").await.is_err());
    assert_eq!(shop.books().refunded, [second]);

    Ok(())
}
