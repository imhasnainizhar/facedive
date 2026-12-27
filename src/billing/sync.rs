//! What Stripe's state means for a person: the plan, the month's allowance and credits. The only code that writes
//! `users.plan`.
//!
//! An event, a visit from Stripe's page and the tick all end in the same two steps: read what Stripe says now, then
//! store it in one transaction. So it does not matter which of them comes first, late, twice or never.

use laravel::db;
use laravel::errors::{Errors, Status};
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;
use serde_json::json;

use super::CreditPack;
use super::stripe::{self, Checkout, Event, Invoice, Sale};
use super::wallet::{self, TakenBack};
use crate::config::facedive::Facedive;
use crate::models::{Plan, StripeEvent, Subscription, SubscriptionStatus, User, Wallet};

/// The states in which a person has Pro. A failed payment keeps it while Stripe tries again (BR-PLN-08).
const LIVE: [SubscriptionStatus; 3] = [
    SubscriptionStatus::Active,
    SubscriptionStatus::PastDue,
    SubscriptionStatus::Trialing,
];

/// The events that [`receive`] carries out, by name because Stripe's list takes no pattern, and at most 20.
const NEWS: [&str; 18] = [
    "checkout.session.completed",
    "checkout.session.async_payment_succeeded",
    "invoice.paid",
    "invoice.payment_failed",
    "invoice.payment_action_required",
    "refund.created",
    "refund.updated",
    "refund.failed",
    "charge.dispute.created",
    "charge.dispute.updated",
    "charge.dispute.closed",
    "charge.dispute.funds_withdrawn",
    "charge.dispute.funds_reinstated",
    "customer.subscription.created",
    "customer.subscription.updated",
    "customer.subscription.deleted",
    "customer.subscription.paused",
    "customer.subscription.resumed",
];

/// How far back lost events are looked for: longer than a day, for a server that was down.
const NEWS_DAYS: i64 = 7;

/// How many people one tick asks Stripe about.
const PEOPLE_PER_TICK: i64 = 100;

/// Why a person cannot go on to pay. The body is `{ code, message }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Status)]
pub enum Refusal {
    #[error("You are on Pro already.")]
    #[status(409)]
    AlreadyPro,
    #[error("Credits need Pro. Upgrade first.")]
    #[status(403)]
    ProOnly,
    #[error("Payment is not open yet.")]
    #[status(503)]
    PaymentsClosed,
}

/// Registers the body of [`Refusal`] with the error handler (`with_errors` in `app.rs`).
pub fn render(errors: &mut Errors) {
    errors.render(|refusal: &Refusal, _request, status| {
        let code = match refusal {
            Refusal::AlreadyPro => "already_pro",
            Refusal::ProOnly => "pro_only",
            Refusal::PaymentsClosed => "payments_closed",
        };

        Some((status, Json(json!({ "code": code, "message": refusal.to_string() }))))
    });
}

#[derive(Debug, thiserror::Error)]
#[error("customer {customer_id} paid for two subscriptions; {ended} was refunded and ended")]
struct TwoSubscriptions {
    customer_id: String,
    ended: String,
}

/// What Stripe says about one person, read before the transaction so that a slow answer holds no lock.
struct Truth {
    owner: Uuid,
    plan: Option<PlanTruth>,
    /// Paid credits and their payment intent.
    bought: Option<(CreditPack, String)>,
    /// A refund or dispute, with the payment it is about.
    back: Option<Back>,
    /// A Checkout page that can no longer be paid.
    closed_page: Option<String>,
}

struct PlanTruth {
    asked_at: Timestamp,
    subscriptions: Vec<stripe::Subscription>,
    /// The paid bill of a month of the subscription that gives Pro.
    paid_month: Option<Invoice>,
}

struct Back {
    why: TakenBack,
    id: String,
    payment_intent: String,
    /// The bill of a month, unless the payment bought credits.
    bill: Option<Invoice>,
}

/// Carries an event out once, from what Stripe says now. The event's id and its effects are one transaction.
pub async fn receive(event: &Event) -> laravel::Result<()> {
    if StripeEvent::query()
        .filter(StripeEvent::id.eq(&event.id))
        .exists()
        .await?
    {
        return Ok(());
    }

    let id = &event.object_id;
    let truth = match event.kind.as_str() {
        "checkout.session.completed" | "checkout.session.async_payment_succeeded" => of_page(id).await?,
        "invoice.paid" | "invoice.payment_failed" | "invoice.payment_action_required" => of_invoice(id).await?,
        "refund.created" | "refund.updated" | "refund.failed" => of_back(TakenBack::Refund, id).await?,
        kind if kind.starts_with("charge.dispute.") => of_back(TakenBack::Dispute, id).await?,
        kind if kind.starts_with("customer.subscription.") => of_subscription(id).await?,
        _ => None,
    };

    // Without one it is about someone who is no customer of Facedive, or about nothing Facedive keeps.
    match truth {
        Some(truth) => store(truth, Some(event)).await,
        None => Ok(()),
    }
}

/// Asks Stripe itself, for a person who is back from paying before the webhook came.
pub async fn refresh(user: &User) -> laravel::Result<()> {
    let Some(wallet) = wallet_of(user.id).await? else {
        return Ok(());
    };
    let Some(customer_id) = wallet.stripe_customer_id else {
        return Ok(());
    };

    let mut truth = Truth::about(user.id);
    if let Some(page) = &wallet.open_checkout_id
        && let Some(of_page) = of_page(page).await?
    {
        if of_page.owner == user.id {
            truth = of_page;
        } else if of_page.closed_page.is_some() {
            settle_page(page).await?;
        }
    }
    if truth.plan.is_none() {
        truth.plan = Some(read_plan(&customer_id, None).await?);
    }

    store(truth, None).await
}

/// Asks Stripe about people for whom an event may have been lost: with a page that is still open here, without this
/// month's allowance, or not heard of for a day.
pub async fn tick() -> laravel::Result<()> {
    if laravel::config().section::<Facedive>().payments().is_none() {
        return Ok(());
    }

    let now = laravel::now().timestamp();
    let (minutes_ago, hour_ago, day_ago) = (now - 4.minutes(), now - 1.hour(), now - 24.hours());
    let due = db::query!(
        "SELECT user_id FROM wallets
         WHERE stripe_customer_id IS NOT NULL AND updated_at < {minutes_ago} AND (
             open_checkout_id IS NOT NULL OR EXISTS (
                 SELECT 1 FROM subscriptions
                 WHERE subscriptions.user_id = wallets.user_id AND status IN ('active', 'past_due', 'trialing') AND (
                     synced_at < {day_ago} OR (synced_at < {hour_ago} AND NOT EXISTS (
                         SELECT 1 FROM allowances
                         WHERE allowances.user_id = wallets.user_id AND period_start <= {now} AND period_end > {now}
                     ))
                 )
             )
         )
         ORDER BY updated_at
         LIMIT {PEOPLE_PER_TICK}"
    )
    .select_as::<Uuid>()
    .await?;

    for user_id in due {
        // To the end of the line first, so that one person whose questions keep failing does not hold up the rest.
        db::query!("UPDATE wallets SET updated_at = {now} WHERE user_id = {user_id}")
            .update()
            .await?;

        let asked = async { refresh(&User::find(user_id).await?.or_abort(404)?).await };
        if let Err(error) = asked.await {
            laravel::report(error);
        }
    }

    Ok(())
}

/// Asks Stripe for the events of the last days and carries out those that never came (BR-PLN-19).
pub async fn catch_up() -> laravel::Result<()> {
    if laravel::config().section::<Facedive>().payments().is_none() {
        return Ok(());
    }

    let since = laravel::now().minus(NEWS_DAYS.days()).timestamp();
    for event in stripe::events_since(since, &NEWS).await? {
        // One that cannot be carried out does not hold up the rest.
        if let Err(error) = receive(&event).await {
            laravel::report(error);
        }
    }

    Ok(())
}

/// The address of the page to pay for Pro, after closing the one opened earlier. 409 `already_pro`, 503
/// `payments_closed`.
pub async fn upgrade(user: &User, key: Uuid) -> laravel::Result<String> {
    must_be_open()?;

    let customer_id = customer_of(user).await?;
    let mut truth = Truth::about(user.id);
    truth.plan = Some(read_plan(&customer_id, None).await?);
    store(truth, None).await?;
    must_be_on_basic(user.id).await?;

    let page = hand_out(user.id, &customer_id, Sale::Pro, key).await?;
    // The page closed just now may have been paid a moment earlier.
    must_be_on_basic(user.id).await?;

    Ok(page.url)
}

/// The address of the page to buy credits. 403 `pro_only`, 503 `payments_closed`.
pub async fn buy_credits(user: &User, pack: CreditPack, key: Uuid) -> laravel::Result<String> {
    must_be_open()?;
    if user.limits_on() {
        return Err(Refusal::ProOnly.into());
    }

    let customer_id = customer_of(user).await?;

    Ok(hand_out(user.id, &customer_id, Sale::Credits(pack), key).await?.url)
}

/// The address of the page to manage the payment. 404 for a person who never paid.
pub async fn manage(user: &User) -> laravel::Result<String> {
    must_be_open()?;
    let customer_id = wallet_of(user.id)
        .await?
        .and_then(|wallet| wallet.stripe_customer_id)
        .or_abort(404)?;

    stripe::open_portal(&customer_id).await
}

/// The subscription that gives the person Pro.
pub async fn live_subscription(user_id: Uuid) -> laravel::Result<Option<Subscription>> {
    Subscription::query()
        .filter(Subscription::user_id.eq(user_id) & Subscription::status.is_in(LIVE))
        .first()
        .await
}

fn must_be_open() -> laravel::Result<()> {
    match laravel::config().section::<Facedive>().payments() {
        Some(_) => Ok(()),
        None => Err(Refusal::PaymentsClosed.into()),
    }
}

async fn must_be_on_basic(user_id: Uuid) -> laravel::Result<()> {
    match live_subscription(user_id).await? {
        Some(_) => Err(Refusal::AlreadyPro.into()),
        None => Ok(()),
    }
}

async fn wallet_of(user_id: Uuid) -> laravel::Result<Option<Wallet>> {
    Wallet::query().filter(Wallet::user_id.eq(user_id)).first().await
}

/// The person at Stripe, made on the first payment. Of two made at once, the first one stored stays.
async fn customer_of(user: &User) -> laravel::Result<String> {
    if let Some(known) = wallet_of(user.id).await?.and_then(|wallet| wallet.stripe_customer_id) {
        return Ok(known);
    }
    let made = stripe::create_customer(user).await?;

    db::transaction(async |_| {
        let mut wallet = wallet::lock(user.id).await?;
        if let Some(known) = wallet.stripe_customer_id {
            return Ok(known);
        }
        update!(wallet {
            stripe_customer_id: Some(made.clone())
        })
        .await?;

        Ok(made)
    })
    .await
}

/// Opens a page to pay on and closes the one before it, so that a person has one at a time (BR-PLN-09).
async fn hand_out(user_id: Uuid, customer_id: &str, sale: Sale, key: Uuid) -> laravel::Result<Checkout> {
    let mut page = stripe::open_checkout(customer_id, sale, key).await?;
    // The same key gives the same page again, even one that was paid or closed since.
    if !stripe::session(&page.id).await?.is_some_and(|page| page.open) {
        settle_page(&page.id).await?;
        page = stripe::open_checkout(customer_id, sale, uuid7()).await?;
    }

    // Another tab may store its page between the two steps; then that one is closed as well.
    loop {
        let earlier = wallet_of(user_id).await?.and_then(|wallet| wallet.open_checkout_id);
        match earlier {
            Some(earlier) if earlier == page.id => return Ok(page),
            Some(earlier) => {
                stripe::expire_checkout(&earlier).await?;
                settle_page(&earlier).await?;
            }
            None => {
                update!(Wallet::query().filter(Wallet::user_id.eq(user_id) & Wallet::open_checkout_id.is_null()) {
                    open_checkout_id: Some(page.id.clone()),
                })
                .await?;
            }
        }
    }
}

/// Stores what became of a closed page. It leaves the wallet that opened it, also when someone else's customer paid.
async fn settle_page(id: &str) -> laravel::Result<()> {
    if let Some(truth) = of_page(id).await? {
        store(truth, None).await?;
    }
    update!(Wallet::query().filter(Wallet::open_checkout_id.eq(id)) { open_checkout_id: None }).await?;

    Ok(())
}

impl Truth {
    fn about(owner: Uuid) -> Self {
        Self {
            owner,
            plan: None,
            bought: None,
            back: None,
            closed_page: None,
        }
    }

    /// Payments belong to the person whose customer paid, never to whoever is signed in or named in an event.
    async fn about_customer(customer_id: &str) -> laravel::Result<Option<Self>> {
        let wallet = Wallet::query()
            .filter(Wallet::stripe_customer_id.eq(customer_id))
            .first()
            .await?;

        Ok(wallet.map(|wallet| Self::about(wallet.user_id)))
    }
}

async fn of_page(id: &str) -> laravel::Result<Option<Truth>> {
    let Some(session) = stripe::session(id).await? else {
        return Ok(None);
    };
    let Some(mut truth) = Truth::about_customer(&session.customer_id).await? else {
        return Ok(None);
    };

    if !session.open {
        truth.closed_page = Some(id.to_owned());
    }
    if session.subscription_id.is_some() {
        truth.plan = Some(read_plan(&session.customer_id, None).await?);
    }
    truth.bought = credits_of(&session);

    Ok(Some(truth))
}

async fn of_subscription(id: &str) -> laravel::Result<Option<Truth>> {
    let customer_id = stripe::subscription(id).await?.customer_id;
    let Some(mut truth) = Truth::about_customer(&customer_id).await? else {
        return Ok(None);
    };
    truth.plan = Some(read_plan(&customer_id, None).await?);

    Ok(Some(truth))
}

async fn of_invoice(id: &str) -> laravel::Result<Option<Truth>> {
    let invoice = stripe::invoice(id).await?;
    let customer_id = invoice.customer_id.clone();
    let Some(mut truth) = Truth::about_customer(&customer_id).await? else {
        return Ok(None);
    };
    truth.plan = Some(read_plan(&customer_id, Some(invoice)).await?);

    Ok(Some(truth))
}

/// The refund can be heard of before the payment, so what is not known here is looked up. `None` for a payment that
/// bought neither credits nor a month.
async fn of_back(why: TakenBack, id: &str) -> laravel::Result<Option<Truth>> {
    let Some(payment_intent) = read_back(why, id).await?.payment_intent else {
        return Ok(None);
    };
    let page = stripe::session_of_payment(&payment_intent).await?;
    let bought = page.as_ref().and_then(credits_of);
    let bill = match bought {
        Some(_) => None,
        None => stripe::invoice_of_payment(&payment_intent).await?,
    };
    let customer_id = match (&bill, page) {
        (Some(bill), _) => bill.customer_id.clone(),
        (None, Some(page)) => page.customer_id,
        (None, None) => return Ok(None),
    };
    let Some(mut truth) = Truth::about_customer(&customer_id).await? else {
        return Ok(None);
    };
    if let Some(bill) = &bill {
        truth.plan = Some(read_plan(&customer_id, Some(bill.clone())).await?);
    }
    truth.bought = bought;
    truth.back = Some(Back {
        why,
        id: id.to_owned(),
        payment_intent,
        bill,
    });

    Ok(Some(truth))
}

async fn read_back(why: TakenBack, id: &str) -> laravel::Result<stripe::Returned> {
    match why {
        TakenBack::Refund => stripe::refund(id).await,
        TakenBack::Dispute => stripe::dispute(id).await,
    }
}

fn credits_of(session: &stripe::Session) -> Option<(CreditPack, String)> {
    match (session.sale, &session.payment_intent) {
        (Sale::Credits(pack), Some(payment)) if session.paid => Some((pack, payment.clone())),
        _ => None,
    }
}

/// `invoice` is the one to look at for a paid month; without it, the latest one of the subscription.
async fn read_plan(customer_id: &str, invoice: Option<Invoice>) -> laravel::Result<PlanTruth> {
    let asked_at = laravel::now().timestamp();
    let mut subscriptions = stripe::subscriptions_of(customer_id).await?;
    end_second_ones(customer_id, &mut subscriptions).await?;

    let live = subscriptions.iter().find(|one| LIVE.contains(&one.status));
    let invoice = match (invoice, live.and_then(|live| live.latest_invoice.as_deref())) {
        (Some(invoice), _) => Some(invoice),
        (None, Some(id)) => Some(stripe::invoice(id).await?),
        (None, None) => None,
    };
    let paid_month = invoice
        .filter(|invoice| invoice.paid && live.is_some_and(|live| invoice.subscription_id.as_ref() == Some(&live.id)));

    Ok(PlanTruth {
        asked_at,
        subscriptions,
        paid_month,
    })
}

/// Of several subscriptions that give Pro the oldest stays; the others are refunded and ended (BR-PLN-09). The refund
/// goes first: if it fails, the subscription is still there to be found again.
async fn end_second_ones(customer_id: &str, subscriptions: &mut [stripe::Subscription]) -> laravel::Result<()> {
    let mut live: Vec<_> = subscriptions
        .iter_mut()
        .filter(|one| LIVE.contains(&one.status))
        .collect();
    live.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));

    for second in live.into_iter().skip(1) {
        if let Some(id) = &second.latest_invoice
            && let Some(payment_intent) = stripe::invoice(id).await?.payment_intent
        {
            stripe::refund_payment(&payment_intent).await?;
        }
        stripe::cancel_subscription(&second.id).await?;
        second.status = SubscriptionStatus::Canceled;

        laravel::report(laravel::Error::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            TwoSubscriptions {
                customer_id: customer_id.to_owned(),
                ended: second.id.clone(),
            },
        ));
    }

    Ok(())
}

/// Stores the truth in one transaction, with the event that led to it. An event that was stored meanwhile changes
/// nothing.
async fn store(truth: Truth, event: Option<&Event>) -> laravel::Result<()> {
    let owner = truth.owner;

    db::transaction(async |_| {
        let mut wallet = wallet::lock(owner).await?;

        if let Some(Event { id, kind, .. }) = event {
            let new = db::query!("INSERT INTO stripe_events (id, type) VALUES ({id}, {kind}) ON CONFLICT DO NOTHING")
                .insert()
                .await?
                .rows_affected();
            if new == 0 {
                return Ok(());
            }
        }

        if truth.closed_page.is_some() && wallet.open_checkout_id == truth.closed_page {
            update!(wallet { open_checkout_id: None }).await?;
        }
        if let Some(plan) = &truth.plan {
            store_plan(owner, plan).await?;
        }
        if let Some((pack, payment_intent)) = &truth.bought {
            wallet::add_credits(owner, *pack, payment_intent).await?;
        }
        if let Some(back) = &truth.back {
            store_back(owner, back).await?;
        }

        Ok(())
    })
    .await
}

async fn store_plan(owner: Uuid, truth: &PlanTruth) -> laravel::Result<()> {
    let asked_at = truth.asked_at;
    let newer_known = Subscription::query()
        .filter(Subscription::user_id.eq(owner) & Subscription::synced_at.gt(asked_at))
        .exists()
        .await?;

    if !newer_known {
        // First, because only one may be live at a time, also while the rows are being written.
        update!(Subscription::query().filter(Subscription::user_id.eq(owner) & Subscription::status.is_in(LIVE)) {
            status: SubscriptionStatus::Canceled,
        })
        .await?;
        for one in &truth.subscriptions {
            let id = uuid7();
            db::query!(
                "INSERT INTO subscriptions
                     (id, user_id, stripe_id, status, period_start, period_end, cancel_at_period_end, synced_at)
                 VALUES ({id}, {owner}, {one.id}, {one.status}, {one.period_start}, {one.period_end},
                     {one.cancel_at_period_end}, {asked_at})
                 ON CONFLICT (stripe_id) DO UPDATE SET
                     status = excluded.status, period_start = excluded.period_start, period_end = excluded.period_end,
                     cancel_at_period_end = excluded.cancel_at_period_end, synced_at = excluded.synced_at"
            )
            .insert()
            .await?;
        }
    }

    let live = live_subscription(owner).await?;
    let plan = if live.is_some() { Plan::Pro } else { Plan::Basic };
    update!(User::query().filter(User::id.eq(owner) & User::plan.ne(plan)) { plan: plan }).await?;

    if let Some(month) = &truth.paid_month
        && live.is_some_and(|live| month.subscription_id.as_ref() == Some(&live.stripe_id))
    {
        wallet::grant_month(owner, &month.id, month.period_start, month.period_end).await?;
    }

    Ok(())
}

/// Reads what became of the payment now that the wallet is locked: of two events handled at the same moment, the one
/// that is stored last must not bring an older answer.
async fn store_back(owner: Uuid, back: &Back) -> laravel::Result<()> {
    let refunded = away(&stripe::refunds_of(&back.payment_intent).await?);

    if let Some(bill) = &back.bill {
        return wallet::refund_month(owner, &bill.id, refunded >= bill.paid_micros).await;
    }

    let disputed = away(&stripe::disputes_of(&back.payment_intent).await?);
    wallet::match_money_back(owner, &back.payment_intent, back.why, &back.id, refunded + disputed).await?;

    Ok(())
}

fn away(returned: &[stripe::Returned]) -> i64 {
    returned.iter().filter(|one| one.away).map(|one| one.micros).sum()
}
