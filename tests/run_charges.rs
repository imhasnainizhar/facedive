//! What a run on Facedive's keys holds and costs, however it ends (docs/architecture/billing.md, "A run holds its
//! spending limit"), against a provider in memory.

mod common;
#[path = "common/fake_power.rs"]
mod fake_power;

use app::billing::{ALLOWANCE_MICROS, wallet};
use app::models::{Plan, PowerKind, Repeats, Run, RunHold, RunPlan, RunState, UsageEntry, User};
use app::runs::driver::{claim_due, follow, hand_over, lease_next, request_stop};
use app::runs::power::{Seen, Trouble};
use app::runs::reason::Reason;
use common::person;
use fake_power::{FakePower, Fate};
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use serde_json::Value;

const CENT: i64 = 10_000;
const LIMIT_CENTS: i32 = 200;
const LIMIT: i64 = LIMIT_CENTS as i64 * CENT;

fn platform() -> Application {
    app::testing::configure()
        .with_env("FACEDIVE_MODE", "platform")
        .with_env("FACEDIVE_ANTHROPIC_KEY", "sk-ant-of-facedive")
        .create()
}

fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a moment")
}

/// Monday 9:00, a person on Pro whose January is paid, and a daily plan whose next slot is now.
async fn planned(app: &Application, power: PowerKind) -> laravel::Result<(User, RunPlan)> {
    let nine_on_monday = at("2027-01-04T09:00:00Z");
    app.travel_to(nine_on_monday);
    let mut owner = person(&format!("{}@example.com", uuid7())).await?;
    update!(owner { plan: Plan::Pro }).await?;
    let (from, until) = (at("2027-01-01T00:00:00Z"), at("2027-02-01T00:00:00Z"));
    wallet::grant_month(owner.id, &format!("in_{}", owner.id), from, until).await?;
    let monday = date(2027, 1, 4);
    let plan = create!(RunPlan {
        user: &owner,
        idempotency_key: uuid7(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: power,
        model: power.uses_key().then(|| "claude-sonnet-5-5".to_owned()),
        spend_limit_cents: power.uses_key().then_some(LIMIT_CENTS),
        first_on: monday,
        start_minute: 540,
        repeats: Repeats::Daily,
        next_on: Some(monday),
        next_at: Some(nine_on_monday),
    })
    .await?;

    Ok((owner, plan))
}

async fn run_of(plan: &RunPlan) -> laravel::Result<Run> {
    Run::query()
        .filter(Run::plan_id.eq(plan.id))
        .first()
        .await?
        .or_abort(404)
}

async fn drive(provider: &FakePower) -> laravel::Result<()> {
    while let Some(run) = lease_next().await? {
        if run.power == PowerKind::ClaudeApp {
            hand_over(run, async |run| provider.fire(run).await).await?;
        } else {
            follow(run, provider).await?;
        }
    }

    Ok(())
}

/// Lets time pass with the server working, until the run has ended.
async fn until_it_ends(app: &Application, provider: &FakePower, plan: &RunPlan) -> laravel::Result<Run> {
    for _ in 0..12 * 90 {
        drive(provider).await?;
        let run = run_of(plan).await?;
        if !run.state.is_live() {
            return Ok(run);
        }
        app.travel(5.seconds());
    }
    panic!("the run never ended");
}

/// Uses the allowance up, all but `micros`.
async fn leave(user: &User, micros: i64) -> laravel::Result<()> {
    let work = wallet::Work::Learning { request_id: uuid7() };
    wallet::charge(
        user.id,
        work,
        "claude-sonnet-5-5",
        wallet::Cost::Real(ALLOWANCE_MICROS - micros),
    )
    .await?;

    Ok(())
}

#[derive(Clone, Copy, Debug)]
enum Course {
    Done(Option<i32>),
    Failed(Option<i32>),
    StoppedAtWork(Option<i32>),
    StoppedBeforeItStarted,
    Refused,
    PutOff,
    StartUnknown,
    StopUnconfirmed,
    NeverArrived,
    LostAtARestart,
}

fn done(cost_cents: Option<i32>) -> Seen {
    Seen::Done {
        result: "Three notes, one summary.".to_owned(),
        cost_cents,
    }
}

async fn one_step(provider: &FakePower) -> laravel::Result<()> {
    follow(lease_next().await?.or_abort(404)?, provider).await
}

/// Brings a claimed run to where the rest of its course follows by itself.
async fn take(course: Course, app: &Application, provider: &FakePower, owner: &User, run: &Run) -> laravel::Result<()> {
    let id = run.id.to_string();
    match course {
        Course::Done(cost) => provider.sees(done(cost)),
        Course::Failed(cost_cents) => provider.sees(Seen::Failed {
            reason: Reason::Budget,
            result: None,
            cost_cents,
        }),
        Course::StoppedAtWork(cost_cents) => {
            provider.now().after_interrupt = Some(Seen::Stopped {
                result: None,
                cost_cents,
            });
            drive(provider).await?;
            request_stop(owner, &id).await?;
        }
        Course::StoppedBeforeItStarted => {
            request_stop(owner, &id).await?;
        }
        Course::Refused => {
            one_step(provider).await?;
            provider.next(Fate::Trouble(Trouble::No(Reason::KeyRefused)));
        }
        Course::PutOff => {
            one_step(provider).await?;
            (0..200).for_each(|_| provider.next(Fate::Trouble(Trouble::Later)));
        }
        Course::StartUnknown => {
            one_step(provider).await?;
            provider.next(Fate::AnswerLost);
            one_step(provider).await?;
            provider.now().silent = true;
        }
        Course::StopUnconfirmed => {
            drive(provider).await?;
            request_stop(owner, &id).await?;
            provider.now().silent = true;
        }
        Course::NeverArrived => {
            one_step(provider).await?;
            provider.next(Fate::LostOnTheWay);
            one_step(provider).await?;
            request_stop(owner, &id).await?;
        }
        Course::LostAtARestart => {
            app.travel(3.hours());
        }
    }

    Ok(())
}

#[laravel::test(app = platform)]
async fn every_end_of_a_run_frees_its_limit_and_charges_what_it_cost(app: Application) -> laravel::Result<()> {
    for (course, charged, reason) in [
        (Course::Done(Some(12)), Some((12 * CENT, false)), None),
        (Course::Done(None), Some((LIMIT, true)), None),
        (Course::Failed(Some(30)), Some((30 * CENT, false)), Some(Reason::Budget)),
        (Course::StoppedAtWork(Some(5)), Some((5 * CENT, false)), None),
        (Course::StoppedAtWork(None), Some((LIMIT, true)), None),
        (Course::StoppedBeforeItStarted, None, None),
        // The key is Facedive's, so the person does not hear about it.
        (Course::Refused, None, Some(Reason::Unavailable)),
        (Course::PutOff, None, Some(Reason::Unavailable)),
        (Course::StartUnknown, Some((LIMIT, true)), Some(Reason::UnknownStart)),
        (
            Course::StopUnconfirmed,
            Some((LIMIT, true)),
            Some(Reason::StopUnconfirmed),
        ),
        (Course::NeverArrived, None, None),
        (Course::LostAtARestart, None, Some(Reason::Missed)),
    ] {
        let (owner, plan) = planned(&app, PowerKind::Claude).await?;
        let provider = FakePower::default();
        claim_due().await?;
        let run = run_of(&plan).await?;
        let left = wallet::left(owner.id).await?;
        assert_eq!(left.held_micros, LIMIT, "{course:?}");
        assert_eq!(left.micros, ALLOWANCE_MICROS - LIMIT, "{course:?}");

        take(course, &app, &provider, &owner, &run).await?;
        let ended = until_it_ends(&app, &provider, &plan).await?;

        assert_eq!(ended.reason, reason, "{course:?}");
        let entry = UsageEntry::query()
            .filter(UsageEntry::source.eq(run.id.to_string()))
            .first()
            .await?;
        assert_eq!(
            entry.map(|entry| (entry.micros, entry.estimated)),
            charged,
            "{course:?}"
        );
        let left = wallet::left(owner.id).await?;
        assert_eq!(left.held_micros, 0, "{course:?}");
        let cost = charged.map_or(0, |(micros, _)| micros);
        assert_eq!(left.micros, ALLOWANCE_MICROS - cost, "{course:?}");
    }

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_run_on_facedives_key_sends_nobody_to_the_providers_pages(app: Application) -> laravel::Result<()> {
    for course in [Course::StartUnknown, Course::StopUnconfirmed] {
        let (owner, plan) = planned(&app, PowerKind::Claude).await?;
        let provider = FakePower::default();
        claim_due().await?;
        take(course, &app, &provider, &owner, &run_of(&plan).await?).await?;
        let run = until_it_ends(&app, &provider, &plan).await?;

        let detail = app.get(format!("/runs/{}", run.id)).acting_as(&owner).await.json();
        let shown = &detail["run"];

        assert!(run.session_id.is_some(), "{course:?}");
        assert_eq!(shown["url"], Value::Null, "{course:?}");
        let message = shown["reason"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("AI usage"), "{course:?}: {message}");
        assert!(!message.contains("provider's page"), "{course:?}: {message}");
    }

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_planned_run_without_the_money_or_without_pro_does_not_start(app: Application) -> laravel::Result<()> {
    let (poor, unpaid) = planned(&app, PowerKind::Claude).await?;
    leave(&poor, LIMIT - 1).await?;
    let (mut left_pro, unplanned) = planned(&app, PowerKind::Claude).await?;
    update!(left_pro { plan: Plan::Basic }).await?;
    let (mut left_pro_too, in_own_app) = planned(&app, PowerKind::ClaudeApp).await?;
    update!(left_pro_too { plan: Plan::Basic }).await?;

    claim_due().await?;

    for (plan, reason) in [
        (unpaid, Reason::NoMoney),
        (unplanned, Reason::NeedsPro),
        (in_own_app, Reason::NeedsPro),
    ] {
        let run = run_of(&plan).await?;
        assert_eq!((run.state, run.reason), (RunState::Failed, Some(reason)));
    }
    assert_eq!(RunHold::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_run_started_by_hand_needs_its_limit(app: Application) -> laravel::Result<()> {
    let (owner, plan) = planned(&app, PowerKind::Claude).await?;
    leave(&owner, LIMIT - 1).await?;
    let start = async || {
        app.post(format!("/run-plans/{}/start", plan.id))
            .acting_as(&owner)
            .json(json!({ "key": uuid7() }))
            .await
    };

    let refused = start().await;
    assert_eq!(refused.status().as_u16(), 402);
    assert_eq!(refused.json()["code"], "no_money");
    assert_eq!(Run::query().count().await?, 0);

    wallet::add_credits(owner.id, app::billing::CreditPack::Ten, "pi_1").await?;
    start().await.assert_created();
    assert_eq!(wallet::left(owner.id).await?.held_micros, LIMIT);

    Ok(())
}

#[laravel::test(app = platform)]
async fn work_in_the_persons_own_app_is_never_held_or_charged(app: Application) -> laravel::Result<()> {
    let (owner, plan) = planned(&app, PowerKind::ClaudeApp).await?;
    leave(&owner, 0).await?;

    claim_due().await?;
    let run = until_it_ends(&app, &FakePower::default(), &plan).await?;

    assert_eq!(run.state, RunState::HandedOver);
    assert_eq!(RunHold::query().count().await?, 0);
    assert_eq!(
        UsageEntry::query()
            .filter(UsageEntry::source.eq(run.id.to_string()))
            .count()
            .await?,
        0
    );

    Ok(())
}
