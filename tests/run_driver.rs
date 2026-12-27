//! The driver against a provider in memory: what a person sees of a run when servers crash, answers are lost and two
//! drivers work at once.

#[path = "common/fake_power.rs"]
mod fake_power;

use app::models::{AiKey, PowerKind, Provider, Repeats, Run, RunPlan, RunState, User};
use app::runs::driver::{claim_due, follow, hand_over, lease_next};
use app::runs::power::{Seen, Trouble};
use app::runs::powers::claude::Claude;
use app::runs::powers::routine::Routine;
use app::runs::reason::Reason;
use fake_power::{FakePower, Fate};
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, DatabaseManager};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};

const MONDAY: Date = date(2027, 1, 4);

fn nine_on_monday() -> Timestamp {
    "2027-01-04T09:00:00Z".parse().expect("a timestamp")
}

/// A daily plan at 9:00 UTC whose next slot is Monday's.
async fn daily_at_nine(owner: &User, power: PowerKind) -> laravel::Result<RunPlan> {
    create!(RunPlan {
        user: owner,
        idempotency_key: uuid7(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: power,
        model: power.uses_key().then(|| "claude-sonnet-5-5".to_owned()),
        spend_limit_cents: power.uses_key().then_some(200),
        first_on: MONDAY,
        start_minute: 540,
        repeats: Repeats::Daily,
        next_on: Some(MONDAY),
        next_at: Some(nine_on_monday()),
    })
    .await
}

/// Monday 9:00, and the run of a plan that was due then.
async fn due_run(app: &Application, power: PowerKind) -> laravel::Result<(User, Run)> {
    app.travel_to(nine_on_monday());
    let owner = User::factory().create().await?;
    daily_at_nine(&owner, power).await?;
    claim_due().await?;
    let run = runs().await?.remove(0);

    Ok((owner, run))
}

async fn runs() -> laravel::Result<Vec<Run>> {
    Run::query().order_by(Run::starts_at).get().await
}

async fn step(run: Run, provider: &FakePower) -> laravel::Result<()> {
    if run.power == PowerKind::ClaudeApp {
        hand_over(run, async |run| provider.fire(run).await).await
    } else {
        follow(run, provider).await
    }
}

async fn drive(provider: &FakePower) -> laravel::Result<()> {
    while let Some(run) = lease_next().await? {
        step(run, provider).await?;
    }

    Ok(())
}

/// Like `drive`, until the provider's `Fate` kills the server in the middle of a step.
async fn drive_until_the_crash(provider: &FakePower) {
    let outcome = task::timeout(500.milliseconds(), drive(provider)).await;

    assert!(outcome.is_err(), "the server was meant to die in a step");
}

/// Lets `minutes` pass with the server working all the time.
async fn work_for(minutes: i64, app: &Application, provider: &FakePower) -> laravel::Result<()> {
    for _ in 0..minutes * 12 {
        app.travel(5.seconds());
        claim_due().await?;
        drive(provider).await?;
    }

    Ok(())
}

async fn now_of(run: &Run) -> laravel::Result<Run> {
    Run::find(run.id).await?.or_abort(404)
}

fn done() -> Seen {
    Seen::Done {
        result: "Three notes, one summary.".to_owned(),
        cost_cents: Some(12),
    }
}

#[laravel::test]
async fn a_crash_after_the_session_was_made_goes_on_with_that_session(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, run) = due_run(&app, PowerKind::Claude).await?;

    provider.next(Fate::CrashAfter);
    drive_until_the_crash(&provider).await;
    work_for(2, &app, &provider).await?;

    assert_eq!(provider.now().sessions.len(), 1, "a second session was made");
    assert_eq!(provider.now().work, ["session_0"]);
    assert_eq!(now_of(&run).await?.state, RunState::Running);

    Ok(())
}

#[laravel::test]
async fn work_whose_answer_was_lost_reaches_the_provider_once(app: Application) -> laravel::Result<()> {
    for (case, fate) in [
        ("lost on the way", Fate::LostOnTheWay),
        ("answer lost", Fate::AnswerLost),
        ("put off", Fate::Trouble(Trouble::Later)),
        ("crash before", Fate::CrashBefore),
        ("crash after", Fate::CrashAfter),
    ] {
        let provider = FakePower::default();
        let (owner, run) = due_run(&app, PowerKind::Claude).await?;

        // The session is made first; the fate is that of the work.
        step(lease_next().await?.or_abort(404)?, &provider).await?;
        provider.next(fate);
        if matches!(fate, Fate::CrashBefore | Fate::CrashAfter) {
            drive_until_the_crash(&provider).await;
        } else {
            drive(&provider).await?;
        }
        work_for(3, &app, &provider).await?;

        assert_eq!(provider.now().work, ["session_0"], "{case}");
        assert_eq!(now_of(&run).await?.state, RunState::Running, "{case}");

        owner.delete().await?;
    }

    Ok(())
}

#[laravel::test]
async fn work_that_nobody_can_tell_about_is_not_sent_again(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, run) = due_run(&app, PowerKind::Claude).await?;

    step(lease_next().await?.or_abort(404)?, &provider).await?;
    provider.next(Fate::LostOnTheWay);
    provider.now().silent = true;
    work_for(9, &app, &provider).await?;
    assert_eq!(now_of(&run).await?.state, RunState::Starting);
    work_for(2, &app, &provider).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Failed, Some(Reason::UnknownStart)));
    assert_eq!(provider.now().work.len(), 0);

    Ok(())
}

#[laravel::test]
async fn a_routine_is_fired_once_whatever_became_of_the_answer(app: Application) -> laravel::Result<()> {
    for (case, fate, state, fired) in [
        ("answered", None, RunState::HandedOver, 1),
        ("lost on the way", Some(Fate::LostOnTheWay), RunState::Failed, 0),
        ("answer lost", Some(Fate::AnswerLost), RunState::Failed, 1),
        ("crash before", Some(Fate::CrashBefore), RunState::Failed, 0),
        ("crash after", Some(Fate::CrashAfter), RunState::Failed, 1),
    ] {
        let provider = FakePower::default();
        let (owner, run) = due_run(&app, PowerKind::ClaudeApp).await?;

        provider.now().fates.extend(fate);
        if matches!(fate, Some(Fate::CrashBefore | Fate::CrashAfter)) {
            drive_until_the_crash(&provider).await;
        }
        work_for(3, &app, &provider).await?;

        let run = now_of(&run).await?;
        assert_eq!(provider.now().fired, fired, "{case}");
        assert_eq!(run.state, state, "{case}");
        assert_eq!(
            run.reason,
            (state == RunState::Failed).then_some(Reason::UnknownStart),
            "{case}"
        );
        assert_eq!(run.url.is_some(), state == RunState::HandedOver, "{case}");

        owner.delete().await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_provider_that_is_away_is_asked_for_ten_minutes(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, run) = due_run(&app, PowerKind::Claude).await?;

    provider.now().silent = true;
    work_for(9, &app, &provider).await?;
    assert_eq!(now_of(&run).await?.state, RunState::Starting);
    work_for(2, &app, &provider).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Failed, Some(Reason::Unavailable)));

    Ok(())
}

#[laravel::test]
async fn after_days_off_each_missed_slot_says_so_and_the_last_one_still_starts(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let plan = daily_at_nine(&owner, PowerKind::Claude).await?;
    // Tuesday was cancelled by the person: its place is taken.
    create!(Run {
        user_id: owner.id,
        plan_id: plan.id,
        slot_on: Some(date(2027, 1, 5)),
        starts_at: "2027-01-05T09:00:00Z".parse::<Timestamp>()?,
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: PowerKind::Claude,
        model: "claude-sonnet-5-5",
        spend_limit_cents: 200,
        state: RunState::Cancelled,
        finished_at: nine_on_monday(),
    })
    .await?;

    app.travel_to("2027-01-07T09:59:00Z".parse::<Timestamp>()?);
    claim_due().await?;

    let days: Vec<_> = runs()
        .await?
        .iter()
        .map(|run| (run.slot_on.map(|day| day.day()), run.state, run.reason))
        .collect();
    assert_eq!(
        days,
        [
            (Some(4), RunState::Failed, Some(Reason::Missed)),
            (Some(5), RunState::Cancelled, None),
            (Some(6), RunState::Failed, Some(Reason::Missed)),
            (Some(7), RunState::Starting, None),
        ]
    );
    let plan = RunPlan::find(plan.id).await?.or_abort(404)?;
    assert_eq!(plan.next_at, Some("2027-01-08T09:00:00Z".parse()?));

    Ok(())
}

#[laravel::test]
async fn a_run_claimed_just_before_the_server_died_does_not_start_hours_later(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, run) = due_run(&app, PowerKind::Claude).await?;

    app.travel(5.hours());
    drive(&provider).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Failed, Some(Reason::Missed)));
    assert_eq!(provider.now().sessions.len(), 0);

    Ok(())
}

#[laravel::test]
async fn a_slot_does_not_start_while_an_earlier_run_is_going(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, first) = due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;

    // The person moved the plan to a time while the first run is going.
    let mut plan = RunPlan::find(first.plan_id).await?.or_abort(404)?;
    update!(plan {
        next_at: Some(nine_on_monday() + 10.minutes()),
    })
    .await?;
    work_for(11, &app, &provider).await?;

    let second = runs().await?.remove(1);
    assert_eq!((second.state, second.reason), (RunState::Failed, Some(Reason::Overlap)));
    assert_eq!(provider.now().work.len(), 1);

    Ok(())
}

/// A laptop closed on Monday at 9:01 and opened on Tuesday at 9:10.
#[laravel::test]
async fn a_run_left_over_from_before_an_outage_does_not_cost_the_next_one(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, monday) = due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;

    provider.sees(done());
    app.travel_to("2027-01-05T09:10:00Z".parse::<Timestamp>()?);
    work_for(1, &app, &provider).await?;

    let monday = now_of(&monday).await?;
    assert_eq!(
        (monday.state, monday.reason),
        (RunState::Done, None),
        "it was done long ago"
    );
    assert_eq!(monday.result.as_deref(), Some("Three notes, one summary."));
    let tuesday = runs().await?.remove(1);
    assert_eq!((tuesday.state, tuesday.reason), (RunState::Done, None));
    assert_eq!(provider.now().work.len(), 2);

    Ok(())
}

#[laravel::test]
async fn a_step_that_was_away_too_long_cannot_overwrite_the_next_one(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, run) = due_run(&app, PowerKind::Claude).await?;

    let slow = lease_next().await?.or_abort(404)?;
    app.travel(61.seconds());
    drive(&provider).await?;
    provider.sees(done());
    work_for(1, &app, &provider).await?;
    let finished = now_of(&run).await?;

    // The slow step wakes up believing the run still has no session.
    let refusing = FakePower::default();
    refusing.next(Fate::Trouble(Trouble::No(Reason::KeyRefused)));
    step(slow, &refusing).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Done, None));
    assert_eq!(run.session_id, finished.session_id);

    Ok(())
}

#[laravel::test]
async fn a_run_stopped_while_starting_never_gets_its_work(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (owner, run) = due_run(&app, PowerKind::Claude).await?;

    // The person presses Stop while a step is making the session: that step must not forget it.
    let held = lease_next().await?.or_abort(404)?;
    app.post(format!("/runs/{}/stop", run.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json_path("run.stopping", true);
    step(held, &provider).await?;
    drive(&provider).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Stopped, None));
    assert_eq!(provider.now().work.len(), 0);

    let stranger = User::factory().create().await?;
    app.post(format!("/runs/{}/stop", run.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.post(format!("/runs/{}/stop", run.id))
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_json_path("run.state", "stopped");

    Ok(())
}

#[laravel::test]
async fn a_stop_pressed_during_a_step_keeps_its_own_moment(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (owner, run) = due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;
    app.travel(10.seconds());

    // The step that was under way when Stop was pressed still sees a run that is not stopping.
    let held = lease_next().await?.or_abort(404)?;
    app.travel(20.seconds());
    app.post(format!("/runs/{}/stop", run.id))
        .acting_as(&owner)
        .await
        .assert_ok();
    let asked_at = now_of(&run).await?.stop_requested_at;
    app.travel(10.seconds());
    step(held, &provider).await?;

    let run = now_of(&run).await?;
    assert!(run.stop_requested_at.is_some());
    assert_eq!(
        run.stop_requested_at, asked_at,
        "the two minutes of a stop count from the press"
    );

    Ok(())
}

#[laravel::test]
async fn work_that_is_rate_limited_and_never_gets_through_ends_as_unavailable_not_as_unknown(
    app: Application,
) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, run) = due_run(&app, PowerKind::Claude).await?;

    step(lease_next().await?.or_abort(404)?, &provider).await?;
    // Every send is put off, and the provider that refuses the work cannot say what it has either.
    for _ in 0..300 {
        provider.next(Fate::Trouble(Trouble::Later));
    }
    provider.now().silent = true;
    work_for(11, &app, &provider).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Failed, Some(Reason::Unavailable)));
    assert_eq!(provider.now().work.len(), 0);

    Ok(())
}

#[laravel::test]
async fn a_stopped_run_keeps_what_the_agent_wrote(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (owner, run) = due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;

    // Claude answers an interrupt with the same end as finished work.
    provider.now().after_interrupt = Some(done());
    app.post(format!("/runs/{}/stop", run.id))
        .acting_as(&owner)
        .await
        .assert_ok();
    work_for(1, &app, &provider).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Stopped, None));
    assert_eq!(run.result.as_deref(), Some("Three notes, one summary."));
    assert_eq!(run.cost_cents, Some(12));
    assert_eq!(provider.now().interrupts, 1);

    Ok(())
}

#[laravel::test]
async fn a_stop_the_provider_never_confirms_says_so_after_an_hour(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (owner, run) = due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;

    app.post(format!("/runs/{}/stop", run.id))
        .acting_as(&owner)
        .await
        .assert_ok();
    work_for(1, &app, &provider).await?;
    assert!(
        now_of(&run).await?.state.is_live(),
        "one minute is too early to give up"
    );
    work_for(60, &app, &provider).await?;

    let run = now_of(&run).await?;
    assert_eq!(
        (run.state, run.reason),
        (RunState::Failed, Some(Reason::StopUnconfirmed))
    );

    Ok(())
}

#[laravel::test]
async fn a_run_is_stopped_after_an_hour_and_says_so(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (_, run) = due_run(&app, PowerKind::Claude).await?;

    provider.now().after_interrupt = Some(Seen::Stopped {
        result: Some("Half a summary.".to_owned()),
        cost_cents: None,
    });
    work_for(59, &app, &provider).await?;
    assert_eq!(now_of(&run).await?.state, RunState::Running);
    assert_eq!(provider.now().interrupts, 0);
    work_for(2, &app, &provider).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Stopped, Some(Reason::TimeLimit)));
    assert_eq!(run.result.as_deref(), Some("Half a summary."));

    Ok(())
}

#[laravel::test]
async fn a_key_the_provider_refuses_does_not_end_a_run_whose_work_was_sent(app: Application) -> laravel::Result<()> {
    for (case, fate) in [("working", None), ("answer lost", Some(Fate::AnswerLost))] {
        let provider = FakePower::default();
        let (owner, run) = due_run(&app, PowerKind::Claude).await?;
        step(lease_next().await?.or_abort(404)?, &provider).await?;
        provider.now().fates.extend(fate);
        drive(&provider).await?;

        let http = client::fake().with("api.anthropic.com/*", 401);
        let refused = Claude {
            base_url: "https://api.anthropic.com".to_owned(),
            key: "sk-ant-replaced".to_owned(),
        };
        for _ in 0..5 * 12 {
            app.travel(5.seconds());
            while let Some(run) = lease_next().await? {
                follow(run, &refused).await?;
            }
        }
        drop(http);
        assert!(now_of(&run).await?.state.is_live(), "{case}: nobody watches the run");

        // The person saves a key that works.
        provider.sees(done());
        work_for(1, &app, &provider).await?;
        assert_eq!(now_of(&run).await?.state, RunState::Done, "{case}");
        assert_eq!(provider.now().work, ["session_0"], "{case}");

        owner.delete().await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_stop_pressed_just_before_the_work_leaves_keeps_it_from_leaving(app: Application) -> laravel::Result<()> {
    for power in [PowerKind::Claude, PowerKind::ClaudeApp] {
        let provider = FakePower::default();
        let (owner, run) = due_run(&app, power).await?;
        if power.uses_key() {
            step(lease_next().await?.or_abort(404)?, &provider).await?;
        }

        let held = lease_next().await?.or_abort(404)?;
        app.post(format!("/runs/{}/stop", run.id))
            .acting_as(&owner)
            .await
            .assert_ok();
        step(held, &provider).await?;
        drive(&provider).await?;

        assert_eq!(provider.now().work.len(), 0, "{power:?}");
        assert_eq!(provider.now().fired, 0, "{power:?}");
        assert_eq!(now_of(&run).await?.state, RunState::Stopped, "{power:?}");

        owner.delete().await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_routine_told_to_slow_down_is_fired_again_and_one_in_doubt_is_not(app: Application) -> laravel::Result<()> {
    let routine = Routine {
        base_url: "https://api.anthropic.com".to_owned(),
        routine_id: "trig_01AbC".to_owned(),
        token: "token".to_owned(),
    };

    for (first, state, fired) in [(429, RunState::HandedOver, 2), (500, RunState::Failed, 1)] {
        let (owner, run) = due_run(&app, PowerKind::ClaudeApp).await?;
        let answers = client::sequence().push(first).when_empty(json!({}));
        let http = client::fake().with("api.anthropic.com/*", answers);

        for _ in 0..12 {
            while let Some(run) = lease_next().await? {
                hand_over(run, async |run| routine.fire(run).await).await?;
            }
            app.travel(5.seconds());
        }

        http.assert_sent_count(fired);
        assert_eq!(now_of(&run).await?.state, state, "{first}");

        owner.delete().await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_key_stays_until_the_run_that_uses_it_has_ended(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (owner, _) = due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;
    for of in [Provider::Anthropic, Provider::Openai] {
        create!(AiKey {
            user: &owner,
            provider: of,
            secret: "sk-1234",
            last_four: "1234"
        })
        .await?;
    }
    let remove = async |name: &str| app.delete(format!("/settings/ai/keys/{name}")).acting_as(&owner).await;

    let refused = remove("anthropic").await;
    refused.assert_status(409);
    assert!(refused.text().contains("Summarise my week"), "{}", refused.text());
    assert!(AiKey::of(owner.id, Provider::Anthropic).await?.is_some());
    remove("openai").await.assert_ok();

    provider.sees(done());
    work_for(1, &app, &provider).await?;
    remove("anthropic").await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_stop_is_asked_for_until_the_provider_confirms_it_or_an_hour_has_passed(
    app: Application,
) -> laravel::Result<()> {
    for confirmed in [true, false] {
        let provider = FakePower::default();
        let (owner, run) = due_run(&app, PowerKind::Claude).await?;
        drive(&provider).await?;
        app.post(format!("/runs/{}/stop", run.id))
            .acting_as(&owner)
            .await
            .assert_ok();

        // An outage: nothing is answered for five minutes.
        provider.now().silent = true;
        work_for(5, &app, &provider).await?;
        assert!(now_of(&run).await?.state.is_live(), "nobody stops the run any more");
        provider.now().silent = false;

        if confirmed {
            provider.now().after_interrupt = Some(done());
            work_for(1, &app, &provider).await?;
            let run = now_of(&run).await?;
            assert_eq!((run.state, run.reason), (RunState::Stopped, None));
        } else {
            let before = provider.now().interrupts;
            work_for(10, &app, &provider).await?;
            assert_eq!(provider.now().interrupts - before, 20, "once every 30 seconds");
            work_for(44, &app, &provider).await?;
            assert!(now_of(&run).await?.state.is_live());
            work_for(2, &app, &provider).await?;
            let run = now_of(&run).await?;
            assert_eq!(
                (run.state, run.reason),
                (RunState::Failed, Some(Reason::StopUnconfirmed))
            );
        }

        owner.delete().await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_stop_the_person_pressed_after_the_hour_is_theirs_and_not_the_time_limit(
    app: Application,
) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (owner, run) = due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;

    app.travel(61.minutes());
    app.post(format!("/runs/{}/stop", run.id))
        .acting_as(&owner)
        .await
        .assert_ok();
    provider.now().after_interrupt = Some(done());
    work_for(1, &app, &provider).await?;

    let run = now_of(&run).await?;
    assert_eq!((run.state, run.reason), (RunState::Stopped, None));

    Ok(())
}

/// The provider never confirms that Monday's run stopped, so on Tuesday it may still be going.
#[laravel::test]
async fn a_slot_behind_a_stop_that_drags_on_says_so_and_not_that_facedive_was_off(
    app: Application,
) -> laravel::Result<()> {
    let provider = FakePower::default();
    due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;

    app.travel_to("2027-01-05T09:10:00Z".parse::<Timestamp>()?);
    work_for(55, &app, &provider).await?;

    let tuesday = runs().await?.remove(1);
    assert_eq!(
        (tuesday.state, tuesday.reason),
        (RunState::Failed, Some(Reason::Overlap))
    );

    Ok(())
}

#[laravel::test]
async fn a_key_is_replaced_under_a_working_run_only_by_one_that_sees_its_session(
    app: Application,
) -> laravel::Result<()> {
    let provider = FakePower::default();
    let (owner, _) = due_run(&app, PowerKind::Claude).await?;
    drive(&provider).await?;
    create!(AiKey {
        user: &owner,
        provider: Provider::Anthropic,
        secret: "sk-ant-old-1111",
        last_four: "1111"
    })
    .await?;
    let replace = async |session: client::FakeResponse| {
        let models = json!({ "data": [{ "id": "claude-sonnet-5-5", "display_name": "Sonnet" }], "has_more": false });
        let _http = client::fake()
            .with("api.anthropic.com/v1/models*", models)
            .with("api.anthropic.com/v1/sessions/session_0*", session);
        app.put("/settings/ai/keys/anthropic")
            .acting_as(&owner)
            .json(json!({ "key": "sk-ant-new-2222" }))
            .await
    };
    let last_four = async || {
        let key = AiKey::of(owner.id, Provider::Anthropic).await?.or_abort(404)?;

        Ok::<_, laravel::Error>(key.last_four)
    };

    let refused = replace(client::response().status(404)).await;
    refused.assert_status(409).assert_json_path("code", "key_in_use");
    assert!(refused.text().contains("Summarise my week"), "{}", refused.text());
    replace(client::response().status(500)).await.assert_status(502);
    assert_eq!(last_four().await?, "1111");

    replace(client::response().json(json!({ "data": [] })))
        .await
        .assert_ok();
    assert_eq!(last_four().await?, "2222");

    Ok(())
}

/// The tests above run on one connection, where nothing overlaps. This one gets a database of its own.
fn own_database() -> String {
    format!("facedive_runs_{}", std::process::id())
}

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!("{}/{database}", base.rsplit_once('/').expect("a database URL").0)
}

fn several_connections() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("INERTIA_SSR", "false"),
            ("FACEDIVE_MODE", "self-host"),
        ])
        .with_env("DATABASE_URL", database_url(&own_database()))
        .create()
}

#[laravel::test(app = several_connections)]
async fn drivers_that_work_at_once_start_a_slot_once(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        app.travel_to(nine_on_monday());
        let owner = User::factory().create().await?;
        for _ in 0..5 {
            daily_at_nine(&owner, PowerKind::Claude).await?;
        }

        let provider = FakePower::default();
        let driver = async || {
            claim_due().await?;
            drive(&provider).await
        };
        task::try_join!(driver(), driver(), driver(), driver())?;
        let raced = runs().await?;

        // The real tick, for a person who has no key: the run fails with the reason, by itself.
        app.travel_to(nine_on_monday() + 24.hours());
        Run::query().delete().await?;
        app.tick("runs").await?;
        for _ in 0..500 {
            if runs().await?.iter().all(|run| !run.state.is_live()) {
                break;
            }
            task::sleep(10.milliseconds()).await;
        }

        Ok::<_, laravel::Error>((provider, raced, runs().await?))
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    let (provider, raced, ticked) = outcome?;
    assert_eq!(raced.len(), 5);
    assert_eq!(provider.now().sessions.len(), 5, "a run got a second session");
    assert_eq!(provider.now().work.len(), 5, "a run got its work twice");
    assert!(raced.iter().all(|run| run.state == RunState::Running));
    assert_eq!(ticked.len(), 5);
    for run in ticked {
        assert_eq!((run.state, run.reason), (RunState::Failed, Some(Reason::NoKey)));
    }

    Ok(())
}
