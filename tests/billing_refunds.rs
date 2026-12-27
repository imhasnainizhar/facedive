mod common;
#[path = "common/stripe.rs"]
mod stripe;

use app::billing::{ALLOWANCE_MICROS, CreditPack, wallet};
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use stripe::*;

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
async fn a_run_that_costs_less_than_its_hold_frees_nothing_of_a_disputed_month(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    let bill = shop.ids("in").remove(0);
    let january = shop.get(&bill)["payments"]["data"][0]["payment"]["payment_intent"].clone();
    let (cheap, unsent, later) = (a_run(&user).await?, a_run(&user).await?, a_run(&user).await?);
    spend(&user, 4 * DOLLAR).await?;
    assert!(wallet::hold(user.id, cheap, 5 * DOLLAR).await?);
    assert!(wallet::hold(user.id, unsent, 3 * DOLLAR).await?);

    shop.give_back("du_1", january.as_str().unwrap(), 30, "needs_response");
    tell(&app, "charge.dispute.created", "du_1").await;
    assert_eq!(wallet::left(user.id).await?.micros, 0);

    // What is held for the first two runs is not for a chat or a run that came after.
    wallet::add_credits(user.id, CreditPack::Ten, "pi_1").await?;
    assert!(wallet::hold(user.id, later, 5 * DOLLAR).await?);
    spend(&user, DOLLAR).await?;
    let from_credits = wallet::settle(user.id, later, "claude-opus-5-6", Some(2 * DOLLAR)).await?;
    assert_eq!(from_credits.unwrap().from_credits, 2 * DOLLAR);
    assert_eq!(credits(&user).await, 7 * DOLLAR);

    let from_month = wallet::settle(user.id, cheap, "claude-opus-5-6", Some(DOLLAR)).await?;
    assert_eq!(from_month.unwrap().from_allowance, DOLLAR);
    wallet::release(user.id, unsent).await?;
    assert_eq!(wallet::left(user.id).await?.micros, 7 * DOLLAR);

    Ok(())
}

#[laravel::test(app = platform)]
async fn an_older_answer_about_a_payment_never_replaces_a_newer_one(app: Application) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    let page = page_of(buy(&app, &user, uuid7(), 20).await);
    let payment = shop.pay(&page);
    tell(&app, "checkout.session.completed", &page).await;

    app.travel(10.seconds());
    shop.give_back("re_1", &payment, 20, "succeeded");
    tell(&app, "refund.created", "re_1").await;
    assert_eq!(credits(&user).await, 0);

    // Asked five seconds earlier, when the refund had not gone through, and stored only now.
    app.travel_to(laravel::now().timestamp() - 5.seconds());
    shop.set("re_1", json!({ "status": "canceled" }));
    tell(&app, "refund.updated", "re_1").await;
    assert_eq!(credits(&user).await, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn the_part_of_the_price_that_went_back_with_its_tax_takes_the_same_part_of_the_credits(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    let page = page_of(buy(&app, &user, uuid7(), 20).await);
    shop.set(&page, json!({ "amount_total": 2_400 }));
    let payment = shop.pay(&page);
    tell(&app, "checkout.session.completed", &page).await;

    shop.give_back("re_1", &payment, 12, "succeeded");
    tell(&app, "refund.created", "re_1").await;
    assert_eq!(credits(&user).await, 10 * DOLLAR);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_dispute_in_another_currency_counts_in_dollars_or_as_the_whole_payment(
    app: Application,
) -> laravel::Result<()> {
    let (shop, _http) = Shop::open();
    let (user, _) = on_pro(&app, &shop, "a@example.com").await?;
    let page = page_of(buy(&app, &user, uuid7(), 20).await);
    let payment = shop.pay(&page);
    tell(&app, "checkout.session.completed", &page).await;

    shop.give_back("du_1", &payment, 9, "needs_response");
    shop.set("du_1", json!({ "currency": "eur", "balance_transactions": [] }));
    tell(&app, "charge.dispute.created", "du_1").await;
    assert_eq!(credits(&user).await, 0);

    let withdrawn = json!([{ "amount": -1_000, "currency": "usd" }]);
    shop.set("du_1", json!({ "balance_transactions": withdrawn }));
    tell(&app, "charge.dispute.funds_withdrawn", "du_1").await;
    assert_eq!(credits(&user).await, 10 * DOLLAR);

    Ok(())
}
