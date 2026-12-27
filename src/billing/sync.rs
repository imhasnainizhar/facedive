//! What Stripe's state means for a person: the plan, the month's allowance and credits. The only code that writes
//! `users.plan`.
//!
//! An event, a visit from Stripe's page and the tick all end in the same two steps: read what Stripe says now, then
//! store it in one transaction, so order and repeats do not matter. A refund or dispute whose event is lost is found
//! only by [`catch_up`].

use laravel::cache;
use laravel::db;
use laravel::model::update;
use laravel::prelude::*;
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use super::CreditPack;
/// `app.rs` registers it from here.
pub use super::refusal::render;
use super::stripe::{self, Event, Invoice, MICROS_PER_CENT, Reversal, Sale};
use super::wallet::{self, TakenBack};
use crate::config::facedive::Facedive;
use crate::models::{Plan, StripeEvent, Subscription, SubscriptionStatus, User, Wallet};

/// The states in which a person has Pro. A failed payment keeps it while Stripe tries again (BR-PLN-08).
const LIVE: [SubscriptionStatus; 3] = [
    SubscriptionStatus::Active,
    SubscriptionStatus::PastDue,
    SubscriptionStatus::Trialing,
];

/// What an event is about, and so what is read again.
#[derive(Clone, Copy)]
enum Subject {
    Page,
    Invoice,
    Refund,
    Dispute,
    Subscription,
}

/// The events that are carried out. [`catch_up`] asks for them by name, because Stripe's list takes no pattern, and at
/// most 20.
const NEWS: [(&str, Subject); 18] = [
    ("checkout.session.completed", Subject::Page),
    ("checkout.session.async_payment_succeeded", Subject::Page),
    ("invoice.paid", Subject::Invoice),
    ("invoice.payment_failed", Subject::Invoice),
    ("invoice.payment_action_required", Subject::Invoice),
    ("refund.created", Subject::Refund),
    ("refund.updated", Subject::Refund),
    ("refund.failed", Subject::Refund),
    ("charge.dispute.created", Subject::Dispute),
    ("charge.dispute.updated", Subject::Dispute),
    ("charge.dispute.closed", Subject::Dispute),
    ("charge.dispute.funds_withdrawn", Subject::Dispute),
    ("charge.dispute.funds_reinstated", Subject::Dispute),
    ("customer.subscription.created", Subject::Subscription),
    ("customer.subscription.updated", Subject::Subscription),
    ("customer.subscription.deleted", Subject::Subscription),
    ("customer.subscription.paused", Subject::Subscription),
    ("customer.subscription.resumed", Subject::Subscription),
];

/// How far back lost events are looked for: longer than a day, for a server that was down.
const NEWS_DAYS: i64 = 7;

/// Set when the news could not be had from Stripe, so that the next [`tick`] asks for it again.
const NEWS_MISSED: &str = "billing-news-missed";

const PEOPLE_PER_TICK: i64 = 100;

#[derive(Debug, thiserror::Error)]
#[error("customer {customer_id} had a second subscription {id}: ended {ended}, {payment}")]
struct SecondSubscription {
    customer_id: String,
    id: String,
    ended: bool,
    payment: &'static str,
}

#[derive(Debug, thiserror::Error)]
#[error("subscription {id} of customer {customer_id} is not at STRIPE_PRO_PRICE, so it gives no Pro")]
struct OtherPrice {
    customer_id: String,
    id: String,
}

/// What Stripe says about one person, read before the transaction so that a slow answer holds no lock.
struct Truth {
    owner: Uuid,
    plan: Option<PlanTruth>,
    bought: Option<Bought>,
    reversed: Option<Reversed>,
    closed_page: Option<String>,
}

struct PlanTruth {
    asked_at: Timestamp,
    /// Stripe has a subscription of theirs that is not over, at whatever price.
    can_still_charge: bool,
    subscriptions: Vec<stripe::Subscription>,
    paid_month: Option<Invoice>,
}

struct Bought {
    pack: CreditPack,
    payment_intent: String,
    /// The price with its tax.
    paid_cents: i64,
}

/// How much of a payment is not with us now.
struct Reversed {
    why: TakenBack,
    id: String,
    payment_intent: String,
    asked_at: Timestamp,
    away_cents: i64,
    paid_cents: i64,
    paid_for: PaidFor,
}

enum PaidFor {
    Month { invoice_id: String },
    Credits(CreditPack),
}

/// Carries an event out once, from what Stripe says now. The event's id and its effects are one transaction.
pub async fn receive(event: &Event) -> laravel::Result<()> {
    let Some((_, subject)) = NEWS.iter().find(|(kind, _)| *kind == event.kind) else {
        return Ok(());
    };
    if StripeEvent::query()
        .filter(StripeEvent::id.eq(&event.id))
        .exists()
        .await?
    {
        return Ok(());
    }

    let id = &event.object_id;
    let truth = match subject {
        Subject::Page => of_page(id).await?,
        Subject::Invoice => of_invoice(id).await?,
        Subject::Refund => of_reversal(TakenBack::Refund, id).await?,
        Subject::Dispute => of_reversal(TakenBack::Dispute, id).await?,
        Subject::Subscription => of_subscription(id).await?,
    };

    // Without one it is about someone who is no customer of Facedive.
    match truth {
        Some(truth) => store(truth, Some(event)).await,
        None => Ok(()),
    }
}

/// Reads a person's state from Stripe without waiting for an event.
pub async fn refresh(user_id: Uuid) -> laravel::Result<()> {
    let Some(wallet) = wallet_of(user_id).await? else {
        return Ok(());
    };
    let Some(customer_id) = wallet.stripe_customer_id else {
        return Ok(());
    };

    let mut truth = Truth::about(user_id);
    if let Some(page) = &wallet.open_checkout_id
        && let Some(of_page) = of_page(page).await?
    {
        if of_page.owner == user_id {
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

/// Asks Stripe about people for whom an event may have been lost: a page still open here, or a live subscription that has
/// no current allowance after an hour or was not read for a day.
pub async fn tick() -> laravel::Result<()> {
    if laravel::config().section::<Facedive>().payments().is_none() {
        return Ok(());
    }
    if cache::has(NEWS_MISSED).await?
        && let Err(error) = ask_for_news().await
    {
        laravel::report(error);
    }

    let now = laravel::now().timestamp();
    let (minutes_ago, hour_ago, day_ago) = (now - 4.minutes(), now - 1.hour(), now - 24.hours());
    let due = db::query!(
        "SELECT user_id FROM wallets
         WHERE stripe_customer_id IS NOT NULL AND updated_at < {minutes_ago} AND (
             open_checkout_id IS NOT NULL OR EXISTS (
                 SELECT 1 FROM subscriptions
                 WHERE subscriptions.user_id = wallets.user_id AND status IN ({...LIVE}) AND (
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

        if let Err(error) = refresh(user_id).await {
            laravel::report(error);
        }
    }

    Ok(())
}

pub async fn catch_up() -> laravel::Result<()> {
    if laravel::config().section::<Facedive>().payments().is_none() {
        return Ok(());
    }

    refund_what_is_owed().await?;

    ask_for_news().await
}

async fn ask_for_news() -> laravel::Result<()> {
    let since = laravel::now().minus(NEWS_DAYS.days()).timestamp();
    let events = match stripe::events_since(since, &NEWS.map(|(kind, _)| kind)).await {
        Ok(events) => events,
        Err(error) => {
            cache::put(NEWS_MISSED, true, 1.day()).await?;
            return Err(error);
        }
    };
    cache::forget(NEWS_MISSED).await?;

    for event in events {
        // One that cannot be carried out does not hold up the rest.
        if let Err(error) = receive(&event).await {
            if stripe::unreachable(&error) {
                cache::put(NEWS_MISSED, true, 1.day()).await?;
            }
            laravel::report(error);
        }
    }

    Ok(())
}

/// Tries again to give back what second subscriptions cost (BR-PLN-09).
async fn refund_what_is_owed() -> laravel::Result<()> {
    let owed = db::query!("SELECT payment_intent FROM owed_refunds")
        .select_as::<String>()
        .await?;

    for payment_intent in owed {
        match stripe::refund_payment(&payment_intent).await {
            Ok(true) => {
                db::query!("DELETE FROM owed_refunds WHERE payment_intent = {payment_intent}")
                    .delete()
                    .await?;
            }
            Ok(false) => {}
            Err(error) => laravel::report(error),
        }
    }

    Ok(())
}

pub async fn live_subscription(user_id: Uuid) -> laravel::Result<Option<Subscription>> {
    Subscription::query()
        .filter(Subscription::user_id.eq(user_id) & Subscription::status.is_in(LIVE))
        .first()
        .await
}

pub(super) async fn wallet_of(user_id: Uuid) -> laravel::Result<Option<Wallet>> {
    Wallet::query().filter(Wallet::user_id.eq(user_id)).first().await
}

/// Reads the person's plan from Stripe and stores it. `true` while Stripe has a subscription of theirs that can still
/// charge, also one that gives no Pro.
pub(super) async fn sync_plan(user_id: Uuid, customer_id: &str) -> laravel::Result<bool> {
    let plan = read_plan(customer_id, None).await?;
    let can_still_charge = plan.can_still_charge;
    let mut truth = Truth::about(user_id);
    truth.plan = Some(plan);
    store(truth, None).await?;

    Ok(can_still_charge)
}

/// Stores what became of a closed page. It leaves the wallet that opened it, also when someone else's customer paid.
pub(super) async fn settle_page(id: &str) -> laravel::Result<()> {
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
            reversed: None,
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

/// The refund can be heard of before the payment, so what is not known here is looked up. `None` when no payment of a
/// Facedive customer is found.
async fn of_reversal(why: TakenBack, id: &str) -> laravel::Result<Option<Truth>> {
    let reversal = match why {
        TakenBack::Refund => stripe::refund(id).await?,
        TakenBack::Dispute => stripe::dispute(id).await?,
    };
    let Some(payment_intent) = reversal.payment_intent else {
        return Ok(None);
    };

    let asked_at = laravel::now().timestamp();
    let mut reversals = stripe::refunds_of(&payment_intent).await?;
    reversals.extend(stripe::disputes_of(&payment_intent).await?);

    let page = stripe::session_of_payment(&payment_intent).await?;
    let bought = page.as_ref().and_then(credits_of);
    let bill = match bought {
        Some(_) => None,
        None => stripe::invoice_of_payment(&payment_intent).await?,
    };
    let (customer_id, paid_for, paid_cents) = match (page, &bought, &bill) {
        (Some(page), Some(bought), _) => (page.customer_id, PaidFor::Credits(bought.pack), bought.paid_cents),
        (_, _, Some(bill)) => {
            let invoice_id = bill.id.clone();
            (bill.customer_id.clone(), PaidFor::Month { invoice_id }, bill.paid_cents)
        }
        _ => return Ok(None),
    };
    // Owed all the same when the person is gone.
    if reversal.our_refund_failed {
        owe_refund(&payment_intent, &customer_id).await?;
    }
    let Some(mut truth) = Truth::about_customer(&customer_id).await? else {
        return Ok(None);
    };

    if bill.is_some() {
        truth.plan = Some(read_plan(&customer_id, bill).await?);
    }
    truth.bought = bought;
    truth.reversed = Some(Reversed {
        why,
        id: id.to_owned(),
        payment_intent,
        asked_at,
        away_cents: away_cents(&reversals, paid_cents),
        paid_cents,
        paid_for,
    });

    Ok(Some(truth))
}

fn away_cents(reversals: &[Reversal], paid_cents: i64) -> i64 {
    let away = reversals.iter().filter(|one| one.away);

    away.map(|one| one.cents.unwrap_or(paid_cents))
        .sum::<i64>()
        .min(paid_cents)
}

fn credits_of(session: &stripe::Session) -> Option<Bought> {
    match (session.sale, &session.payment_intent) {
        (Sale::Credits(pack), Some(payment)) if session.paid => Some(Bought {
            pack,
            payment_intent: payment.clone(),
            paid_cents: session.total_cents.unwrap_or(pack.micros() / MICROS_PER_CENT),
        }),
        _ => None,
    }
}

/// `invoice` is the one to look at for a paid month; without it, the latest one of the subscription.
async fn read_plan(customer_id: &str, invoice: Option<Invoice>) -> laravel::Result<PlanTruth> {
    let asked_at = laravel::now().timestamp();
    let listed = stripe::subscriptions_of(customer_id).await?;
    let can_still_charge = listed.iter().any(|one| {
        !matches!(
            one.status,
            SubscriptionStatus::Canceled | SubscriptionStatus::IncompleteExpired
        )
    });
    let (mut subscriptions, others): (Vec<_>, Vec<_>) = listed.into_iter().partition(|one| one.is_pro);
    for other in others.into_iter().filter(|one| LIVE.contains(&one.status)) {
        laravel::report(OtherPrice {
            customer_id: customer_id.to_owned(),
            id: other.id,
        });
    }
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
        can_still_charge,
        subscriptions,
        paid_month,
    })
}

/// Of several subscriptions that give Pro the oldest stays; the others are refunded and ended (BR-PLN-09). The refund,
/// or the record that it is owed, goes first: if ending fails, the subscription is still there to be found again. What
/// Stripe refuses does not hold up the person's plan.
async fn end_second_ones(customer_id: &str, subscriptions: &mut [stripe::Subscription]) -> laravel::Result<()> {
    let mut live: Vec<_> = subscriptions
        .iter_mut()
        .filter(|one| LIVE.contains(&one.status))
        .collect();
    live.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));

    for second in live.into_iter().skip(1) {
        let paid_with = match &second.latest_invoice {
            Some(id) => stripe::invoice(id).await?.payment_intent,
            None => None,
        };
        let payment = match paid_with {
            None => "nothing was paid for it",
            Some(payment_intent) if stripe::refund_payment(&payment_intent).await? => "its payment was refunded",
            Some(payment_intent) => {
                owe_refund(&payment_intent, customer_id).await?;
                "its refund was refused and is tried again once a day"
            }
        };
        let ended = stripe::cancel_subscription(&second.id).await?;
        second.status = SubscriptionStatus::Canceled;

        laravel::report(SecondSubscription {
            customer_id: customer_id.to_owned(),
            id: second.id.clone(),
            ended,
            payment,
        });
    }

    Ok(())
}

/// [`refund_what_is_owed`] tries it once a day until Stripe takes it.
async fn owe_refund(payment_intent: &str, customer_id: &str) -> laravel::Result<()> {
    db::query!(
        "INSERT INTO owed_refunds (payment_intent, customer_id) VALUES ({payment_intent}, {customer_id})
         ON CONFLICT DO NOTHING"
    )
    .insert()
    .await?;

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
        if let Some(bought) = &truth.bought {
            wallet::add_credits(owner, bought.pack, &bought.payment_intent).await?;
        }
        if let Some(reversed) = &truth.reversed {
            store_reversed(owner, reversed).await?;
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
            // Also of a row that is not written below, one at another price now: an older answer must not revive it.
            synced_at: asked_at,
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

/// Of two answers about one payment the one that was asked for later stays, in whatever order they are stored.
async fn store_reversed(owner: Uuid, reversed: &Reversed) -> laravel::Result<()> {
    let newest = db::query!(
        "INSERT INTO payment_checks (payment_intent, user_id, asked_at)
         VALUES ({reversed.payment_intent}, {owner}, {reversed.asked_at})
         ON CONFLICT (payment_intent) DO UPDATE SET asked_at = excluded.asked_at
         WHERE payment_checks.asked_at <= excluded.asked_at"
    )
    .insert()
    .await?
    .rows_affected();
    if newest == 0 {
        return Ok(());
    }

    match &reversed.paid_for {
        PaidFor::Month { invoice_id } if reversed.away_cents > 0 && reversed.away_cents >= reversed.paid_cents => {
            wallet::end_month(owner, invoice_id).await
        }
        PaidFor::Month { invoice_id } => wallet::restore_month(owner, invoice_id).await,
        PaidFor::Credits(pack) => {
            // The same part of the credits as of the price: tax may be on top of it.
            let away_micros = pack.micros() * reversed.away_cents / reversed.paid_cents.max(1);
            wallet::match_money_back(owner, &reversed.payment_intent, reversed.why, &reversed.id, away_micros).await?;

            Ok(())
        }
    }
}
