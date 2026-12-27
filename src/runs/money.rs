//! What a run costs the person (docs/architecture/billing.md, "A run holds its spending limit"). Only a run on
//! Facedive's keys costs anything: in self-host, and in the person's own Claude or ChatGPT app, nothing is held or
//! charged.

use crate::agent::{meter, providers};
use crate::billing::{MICROS_PER_DOLLAR, wallet};
use crate::models::{PowerKind, Run};
use crate::runs::reason::Reason;

const MICROS_PER_CENT: i64 = MICROS_PER_DOLLAR / 100;

fn is_charged(run: &Run) -> bool {
    meter::is_on() && run.power.uses_key()
}

/// Sets the spending limit of a new run aside, in the transaction that stored it. `false` when it does not fit in what
/// is left: then the run must not start.
pub async fn hold(run: &Run) -> laravel::Result<bool> {
    let Some(limit) = run.spend_limit_cents.filter(|_| is_charged(run)) else {
        return Ok(true);
    };

    wallet::hold(run.user_id, run.id, i64::from(limit) * MICROS_PER_CENT).await
}

/// Ends the hold of a run that has just ended, in the transaction that ends it. A run whose work was sent pays its cost,
/// or its whole limit when the provider never said; one whose work never arrived pays nothing.
pub async fn settle(run: &Run) -> laravel::Result<()> {
    if !is_charged(run) {
        return Ok(());
    }
    if run.sent_at.is_none() {
        return wallet::release(run.user_id, run.id).await;
    }

    let cost = run.cost_cents.map(|cents| i64::from(cents) * MICROS_PER_CENT);
    wallet::settle(run.user_id, run.id, run.model.as_deref().unwrap_or_default(), cost)
        .await
        .map(drop)
}

/// The reason a person reads. A problem with Facedive's own key is not theirs to mend: whoever runs the platform gets a
/// report instead.
pub fn reason_shown(power: PowerKind, reason: Reason) -> Reason {
    let about_the_key = matches!(reason, Reason::NoKey | Reason::KeyRefused | Reason::NoCredit);

    match power.provider().filter(|_| about_the_key && meter::is_on()) {
        Some(provider) => {
            providers::report_own_key(provider, "is missing, was refused or is out of credit");
            Reason::Unavailable
        }
        None => reason,
    }
}
