//! What a person has left to spend on AI, and the only code that changes it.
//!
//! Every change locks the person's wallet row first, so changes of one person's money happen one after another, and
//! writes an entry with a unique source, so repeating a change does nothing. Each function joins the caller's
//! transaction (`db::transaction` is ambient).

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::{ALLOWANCE_MICROS, CreditPack};
use crate::models::{Allowance, CreditEntry, CreditKind, RunHold, UsageEntry, UsageKind, User, Wallet};

/// A person's money at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    /// What new AI work may spend: allowance and credits without what is set aside for runs. Never below zero, and
    /// zero on Basic, where credits wait (BR-PLN-17).
    pub micros: i64,
    /// `None` when no paid month is under way.
    pub allowance: Option<MonthlyUse>,
    /// Below zero after credits that were used already were taken back.
    pub credit_micros: i64,
    pub held_micros: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonthlyUse {
    pub granted_micros: i64,
    pub used_micros: i64,
}

/// AI work other than a run, named so that each piece is charged once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Turn { turn_id: Uuid, step: u32 },
    Learning { request_id: Uuid },
}

impl Work {
    fn kind_and_source(self) -> (UsageKind, String) {
        match self {
            Self::Turn { turn_id, step } => (UsageKind::Turn, format!("{turn_id}:{step}")),
            Self::Learning { request_id } => (UsageKind::Learning, request_id.to_string()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cost {
    Real(i64),
    /// The provider did not report what the step used.
    Estimated(i64),
}

/// Credits that go back with the money that paid for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakenBack {
    Refund,
    Dispute,
}

impl TakenBack {
    fn kind(self) -> CreditKind {
        match self {
            Self::Refund => CreditKind::Refund,
            Self::Dispute => CreditKind::Dispute,
        }
    }
}

/// What the person can still spend. Ask before each step and before a run is offered.
pub async fn left(user_id: Uuid) -> laravel::Result<Left> {
    let user = User::find(user_id).await?.or_abort(404)?;
    let money = Money::of(user_id).await?;

    Ok(Left {
        micros: if user.limits_on() { 0 } else { money.free().max(0) },
        allowance: money.allowance_id.is_some().then_some(MonthlyUse {
            granted_micros: money.granted_micros,
            used_micros: money.used_micros,
        }),
        credit_micros: money.credit_micros,
        held_micros: money.held_micros,
    })
}

/// Records what a piece of work cost and takes it from the allowance, then from credits. What is above both is recorded
/// and not charged (BR-PLN-13), and money set aside for runs is left alone. A repeat returns the first entry.
///
/// Work that began on Pro is charged even if Pro ended meanwhile.
pub async fn charge(user_id: Uuid, work: Work, model: &str, cost: Cost) -> laravel::Result<UsageEntry> {
    let (kind, source) = work.kind_and_source();

    db::transaction(async |_| {
        lock(user_id).await?;

        match entry_of(user_id, kind, &source).await? {
            Some(first) => Ok(first),
            None => take(user_id, kind, &source, model, cost).await,
        }
    })
    .await
}

/// Sets `micros` aside for a run (BR-PLN-14). `false` means that the run must not start: the money does not cover it, or
/// it was settled already. Asking again for a run that has its money is `true` and sets nothing more aside.
///
/// The run's row must exist, if only in the caller's transaction.
pub async fn hold(user_id: Uuid, run_id: Uuid, micros: i64) -> laravel::Result<bool> {
    db::transaction(async |_| {
        lock(user_id).await?;

        if hold_of(user_id, run_id).await?.is_some() {
            return Ok(true);
        }
        let settled = entry_of(user_id, UsageKind::Run, &run_id.to_string()).await?.is_some();
        if settled || left(user_id).await?.micros < micros {
            return Ok(false);
        }

        create!(RunHold {
            run_id: run_id,
            user_id: user_id,
            micros: micros,
        })
        .await?;

        Ok(true)
    })
    .await
}

/// Gives back what was set aside for a run that spent nothing, because it never reached the provider.
pub async fn release(user_id: Uuid, run_id: Uuid) -> laravel::Result<()> {
    db::transaction(async |_| {
        lock(user_id).await?;

        if let Some(hold) = hold_of(user_id, run_id).await? {
            hold.delete().await?;
        }

        Ok(())
    })
    .await
}

/// Ends the hold of a run and takes its cost instead, from the month under way now. Without a known cost it takes all
/// that was set aside, because it may have been spent. A repeat returns the first entry; `None` means that neither a
/// cost nor a hold is known, so nothing was charged.
pub async fn settle(
    user_id: Uuid,
    run_id: Uuid,
    model: &str,
    cost_micros: Option<i64>,
) -> laravel::Result<Option<UsageEntry>> {
    let source = run_id.to_string();

    db::transaction(async |_| {
        lock(user_id).await?;

        if let Some(first) = entry_of(user_id, UsageKind::Run, &source).await? {
            return Ok(Some(first));
        }

        let hold = hold_of(user_id, run_id).await?;
        let cost = match (cost_micros, &hold) {
            (Some(micros), _) => Cost::Real(micros),
            (None, Some(hold)) => Cost::Estimated(hold.micros),
            (None, None) => return Ok(None),
        };
        if let Some(hold) = hold {
            hold.delete().await?;
        }

        take(user_id, UsageKind::Run, &source, model, cost).await.map(Some)
    })
    .await
}

/// Starts the allowance of a month that was paid. `false` when that invoice or that month gave its allowance before.
pub async fn grant_month(
    user_id: Uuid,
    invoice_id: &str,
    period_start: Timestamp,
    period_end: Timestamp,
) -> laravel::Result<bool> {
    db::transaction(async |_| {
        lock(user_id).await?;

        let given = Allowance::query()
            .filter(
                Allowance::invoice_id.eq(invoice_id)
                    | (Allowance::user_id.eq(user_id) & Allowance::period_start.eq(period_start)),
            )
            .exists()
            .await?;
        if given {
            return Ok(false);
        }

        create!(Allowance {
            user_id: user_id,
            period_start: period_start,
            period_end: period_end,
            granted_micros: ALLOWANCE_MICROS,
            invoice_id: invoice_id,
        })
        .await?;

        Ok(true)
    })
    .await
}

/// Adds bought credits. `false` when that payment gave its credits before (BR-PLN-19).
pub async fn add_credits(user_id: Uuid, pack: CreditPack, payment_intent: &str) -> laravel::Result<bool> {
    change_credits(user_id, CreditKind::Purchase, payment_intent, pack.micros()).await
}

/// Takes `micros` of credits back after a refund or a dispute, below zero when they were used (BR-PLN-18). `source` is
/// unique to this change. `false` when it was made before.
pub async fn take_back(user_id: Uuid, why: TakenBack, source: &str, micros: i64) -> laravel::Result<bool> {
    change_credits(user_id, why.kind(), source, -micros).await
}

/// Takes back or gives back until as many credits of a purchase are gone as `away_micros`, the part of its money that
/// is not with us now, and never more than were bought (BR-PLN-18). So refunds and disputes of one purchase add up to
/// the same in any order. `why` and `id` are the refund or dispute that brought the news. `false` when nothing changed.
pub async fn match_money_back(
    user_id: Uuid,
    payment_intent: &str,
    why: TakenBack,
    id: &str,
    away_micros: i64,
) -> laravel::Result<bool> {
    db::transaction(async |_| {
        lock(user_id).await?;

        let entries = CreditEntry::query()
            .filter(CreditEntry::user_id.eq(user_id) & CreditEntry::kind.ne(CreditKind::Use))
            .get()
            .await?;
        let Some(purchase) = entries
            .iter()
            .find(|entry| entry.kind == CreditKind::Purchase && entry.source == payment_intent)
        else {
            return Ok(false);
        };
        let of_purchase = format!("{payment_intent}:");
        let earlier: Vec<_> = entries
            .iter()
            .filter(|entry| entry.source.starts_with(&of_purchase))
            .collect();
        let taken = -earlier.iter().map(|entry| entry.micros).sum::<i64>();
        let more = away_micros.min(purchase.micros) - taken;
        // One refund can lead to several changes, for example when it frees what a dispute could not take.
        let source = format!("{of_purchase}{id}:{}", earlier.len() + 1);

        match more {
            0 => Ok(false),
            1.. => take_back(user_id, why, &source, more).await,
            _ => change_credits(user_id, CreditKind::Returned, &source, -more).await,
        }
    })
    .await
}

/// Ends what is left of the allowance that a bill paid for once that bill is refunded in full, and starts it again if
/// the refund failed (BR-PLN-18). What is used or set aside for runs stays.
pub async fn refund_month(user_id: Uuid, invoice_id: &str, in_full: bool) -> laravel::Result<()> {
    db::transaction(async |_| {
        lock(user_id).await?;

        let held = Money::of(user_id).await?.held_micros;
        let month = Allowance::query()
            .filter(Allowance::user_id.eq(user_id) & Allowance::invoice_id.eq(invoice_id))
            .first()
            .await?;
        if let Some(mut month) = month {
            let granted = if in_full {
                month.granted_micros.min(month.used_micros + held)
            } else {
                ALLOWANCE_MICROS
            };
            update!(month {
                granted_micros: granted
            })
            .await?;
        }

        Ok(())
    })
    .await
}

/// Locks the person's wallet row until the transaction ends, making the row first if there is none.
pub(super) async fn lock(user_id: Uuid) -> laravel::Result<Wallet> {
    db::query!("INSERT INTO wallets (user_id) VALUES ({user_id}) ON CONFLICT (user_id) DO NOTHING")
        .insert()
        .await?;

    Wallet::query()
        .filter(Wallet::user_id.eq(user_id))
        .lock_for_update()
        .first()
        .await?
        .or_abort(404)
}

async fn change_credits(user_id: Uuid, kind: CreditKind, source: &str, micros: i64) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let mut wallet = lock(user_id).await?;

        let repeated = CreditEntry::query()
            .filter(CreditEntry::kind.eq(kind) & CreditEntry::source.eq(source))
            .exists()
            .await?;
        if repeated {
            return Ok(false);
        }

        create!(CreditEntry {
            user_id: user_id,
            kind: kind,
            micros: micros,
            source: source,
        })
        .await?;
        update!(wallet { credit_micros += micros }).await?;

        Ok(true)
    })
    .await
}

/// Takes a cost that was not taken before. The wallet is locked by the caller.
async fn take(user_id: Uuid, kind: UsageKind, source: &str, model: &str, cost: Cost) -> laravel::Result<UsageEntry> {
    let (micros, estimated) = match cost {
        Cost::Real(micros) => (micros, false),
        Cost::Estimated(micros) => (micros, true),
    };
    let money = Money::of(user_id).await?;
    let charged = micros.min(money.free().max(0));
    let from_allowance = charged.min(money.granted_micros - money.used_micros);
    let from_credits = charged - from_allowance;

    if let Some(allowance_id) = money.allowance_id {
        update!(Allowance::query().filter(Allowance::id.eq(allowance_id)) { used_micros += from_allowance }).await?;
    }
    if from_credits > 0 {
        let source = format!("{}:{source}", kind_name(kind));
        change_credits(user_id, CreditKind::Use, &source, -from_credits).await?;
    }

    create!(UsageEntry {
        user_id: user_id,
        kind: kind,
        source: source,
        model: model,
        micros: micros,
        from_allowance: from_allowance,
        from_credits: from_credits,
        estimated: estimated,
    })
    .await
}

fn kind_name(kind: UsageKind) -> &'static str {
    match kind {
        UsageKind::Turn => "turn",
        UsageKind::Learning => "learning",
        UsageKind::Run => "run",
    }
}

async fn entry_of(user_id: Uuid, kind: UsageKind, source: &str) -> laravel::Result<Option<UsageEntry>> {
    UsageEntry::query()
        .filter(UsageEntry::user_id.eq(user_id) & UsageEntry::kind.eq(kind) & UsageEntry::source.eq(source))
        .first()
        .await
}

async fn hold_of(user_id: Uuid, run_id: Uuid) -> laravel::Result<Option<RunHold>> {
    RunHold::query()
        .filter(RunHold::user_id.eq(user_id) & RunHold::run_id.eq(run_id))
        .first()
        .await
}

/// The three parts of `left`, read in one statement so that they belong to the same moment.
#[derive(db::FromRow)]
struct Money {
    /// The month under way; without one, granted and used are zero.
    allowance_id: Option<Uuid>,
    granted_micros: i64,
    used_micros: i64,
    credit_micros: i64,
    held_micros: i64,
}

impl Money {
    async fn of(user_id: Uuid) -> laravel::Result<Money> {
        let now = laravel::now().timestamp();

        db::query!(
            "SELECT month.id AS allowance_id,
                    coalesce(month.granted_micros, 0) AS granted_micros,
                    coalesce(month.used_micros, 0) AS used_micros,
                    coalesce((SELECT credit_micros FROM wallets WHERE user_id = {user_id}), 0) AS credit_micros,
                    (SELECT coalesce(sum(micros), 0)::bigint FROM run_holds WHERE user_id = {user_id}) AS held_micros
             FROM (SELECT 1) AS always
             LEFT JOIN (
                 SELECT id, granted_micros, used_micros FROM allowances
                 WHERE user_id = {user_id} AND period_start <= {now} AND period_end > {now}
                 ORDER BY period_start DESC
                 LIMIT 1
             ) AS month ON true"
        )
        .select_one_as::<Money>()
        .await?
        .or_abort(500)
    }

    /// Below zero after credits were taken back.
    fn free(&self) -> i64 {
        self.granted_micros - self.used_micros + self.credit_micros - self.held_micros
    }
}
