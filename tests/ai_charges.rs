//! What the agent and learning cost a person on the platform (docs/architecture/billing.md, "Decisions").

mod common;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use app::agent::run;
use app::billing::{ALLOWANCE_MICROS, prices, wallet};
use app::memory::learn::{self, Learned, Learner};
use app::models::{AiChat, AiTurn, Plan, Provider, Task, TurnStatus, UnpaidRequest, UsageEntry, UsageKind, User};
use common::{chat_of, in_own_database, person};
use laravel::ai::{
    Agent, FinishReason, ProviderTarget, RateLimited, Reply, StepEvent, StepRequest, StepResponse, StepStream,
    TextProvider, ToolCall, Usage,
};
use laravel::db::{self, Connection};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::str::{Uuid, uuid7};
use laravel::stream::{self, StreamExt};
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::Value;

const MODEL: &str = "claude-sonnet-5-5";

fn platform() -> Application {
    app::testing::configure()
        .with_env("FACEDIVE_MODE", "platform")
        .with_env("FACEDIVE_ANTHROPIC_KEY", "sk-ant-of-facedive")
        .create()
}

fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a moment")
}

/// A person on Pro whose January is paid.
async fn on_pro(app: &Application) -> laravel::Result<User> {
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let mut user = person("ada@example.com").await?;
    update!(user { plan: Plan::Pro }).await?;
    wallet::grant_month(
        user.id,
        "in_january",
        at("2027-01-01T00:00:00Z"),
        at("2027-02-01T00:00:00Z"),
    )
    .await?;

    Ok(user)
}

async fn left(user: &User) -> laravel::Result<i64> {
    Ok(wallet::left(user.id).await?.micros)
}

/// Uses the allowance up, all but `micros`.
async fn leave(user: &User, micros: i64) -> laravel::Result<()> {
    let work = wallet::Work::Learning { request_id: uuid7() };
    wallet::charge(user.id, work, MODEL, wallet::Cost::Real(ALLOWANCE_MICROS - micros)).await?;

    Ok(())
}

async fn charges(user: &User, kind: UsageKind) -> laravel::Result<Vec<UsageEntry>> {
    UsageEntry::query()
        .filter(UsageEntry::user_id.eq(user.id) & UsageEntry::kind.eq(kind))
        .order_by(UsageEntry::created_at.asc())
        .order_by(UsageEntry::source.asc())
        .get()
        .await
}

fn used(input_tokens: u64, output_tokens: u64) -> Usage {
    Usage {
        input_tokens,
        output_tokens,
        ..Usage::default()
    }
}

fn cost(usage: &Usage) -> i64 {
    prices::cost(Provider::Anthropic, MODEL, usage).expect("a price")
}

#[derive(Clone)]
enum Say {
    Words(&'static str),
    AddTask(&'static str),
    Uses(Usage),
    Hang,
    Limit,
    /// A real request to a port nobody listens on.
    Unreachable,
    /// Pro ends while the step is being answered.
    ProEnds(Uuid),
}

/// A provider that streams a script, one entry a step, and counts the requests by the entries that are left.
#[derive(Clone)]
struct Script(Arc<Mutex<VecDeque<Vec<Say>>>>);

impl TextProvider for Script {
    async fn stream_step(&self, request: &StepRequest) -> laravel::Result<StepStream> {
        let step = self.0.lock().unwrap().pop_front().expect("a step the script has");
        let mut answer = StepResponse::text("", "anthropic", request.model.clone());
        let mut events = Vec::new();

        for say in step {
            match say {
                Say::Words(words) => {
                    answer.text.push_str(words);
                    events.push(Ok(StepEvent::TextDelta {
                        id: "text".into(),
                        delta: words.into(),
                    }));
                }
                Say::AddTask(title) => {
                    let call = ToolCall {
                        id: uuid7().to_string(),
                        name: "add_task".into(),
                        arguments: json!({ "title": title }),
                        result_id: None,
                    };
                    answer.finish_reason = FinishReason::ToolCalls;
                    answer.tool_calls.push(call.clone());
                    events.push(Ok(StepEvent::ToolCall(call)));
                }
                Say::Uses(usage) => answer.usage = usage,
                Say::Hang => return Ok(stream::iter(events).chain(stream::once(std::future::pending())).boxed()),
                Say::Limit => return Err(RateLimited::new("anthropic", "Too many requests", None).into()),
                Say::Unreachable => {
                    client::get("http://127.0.0.1:1/").await?;
                }
                Say::ProEnds(id) => {
                    update!(User::query().filter(User::id.eq(id)) { plan: Plan::Basic }).await?;
                }
            }
        }
        events.push(Ok(StepEvent::Finish(answer)));

        Ok(stream::iter(events).boxed())
    }
}

/// Starts a turn on a scripted provider, as `POST /agent/turns` does with a real one.
async fn started(chat: &AiChat, steps: Vec<Vec<Say>>) -> laravel::Result<(AiTurn, Script)> {
    let turn = create!(AiTurn {
        chat_id: chat.id,
        user_id: chat.user_id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: MODEL,
        beat_at: laravel::now().timestamp(),
    })
    .await?;
    let script = Script(Arc::new(Mutex::new(steps.into())));
    run::start(turn.clone(), ProviderTarget::custom_named("anthropic", script.clone())).await?;

    Ok((turn, script))
}

/// Follows the turn until `seen` holds for the turn as the browser reads it.
async fn until(turn: &AiTurn, seen: impl Fn(&Value) -> bool) -> laravel::Result<Value> {
    let mut watched = run::watch(turn);

    task::timeout(5.seconds(), async {
        while let Some(turn) = watched.next().await? {
            let turn = serde_json::to_value(turn)?;
            if seen(&turn) {
                return Ok(turn);
            }
        }
        panic!("the turn ended without it");
    })
    .await?
}

async fn ended(turn: &AiTurn) -> laravel::Result<Value> {
    until(turn, |turn| turn["status"] != "running").await
}

#[laravel::test(app = platform)]
async fn each_step_of_a_turn_is_charged_once_at_what_it_really_used(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;
    let before = left(&user).await?;
    let (first, second) = (used(9_000, 700), used(9_900, 120));

    let (turn, _) = started(
        &chat_of(&user).await?,
        vec![
            vec![Say::AddTask("Report"), Say::Uses(first.clone())],
            vec![Say::Words("Done."), Say::Uses(second.clone())],
        ],
    )
    .await?;
    assert_eq!(ended(&turn).await?["status"], "done");

    let charged = charges(&user, UsageKind::Turn).await?;
    let costs: Vec<_> = charged.iter().map(|entry| (entry.micros, entry.estimated)).collect();
    assert_eq!(costs, [(cost(&first), false), (cost(&second), false)]);
    assert_eq!(left(&user).await?, before - cost(&first) - cost(&second));
    assert_eq!(UnpaidRequest::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn stopping_a_turn_does_not_make_its_last_step_free(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;
    let first = used(9_000, 700);
    let (turn, _) = started(
        &chat_of(&user).await?,
        vec![
            vec![Say::AddTask("Report"), Say::Uses(first.clone())],
            vec![Say::Words("Now the rest of the week"), Say::Hang],
        ],
    )
    .await?;
    until(&turn, |turn| {
        turn["parts"].as_array().is_some_and(|parts| parts.len() == 2)
    })
    .await?;

    app.post(format!("/agent/turns/{}/stop", turn.id))
        .acting_as(&user)
        .await
        .assert_ok();

    let charged = charges(&user, UsageKind::Turn).await?;
    assert_eq!(charged.len(), 2);
    assert_eq!((charged[0].micros, charged[0].estimated), (cost(&first), false));
    // At least the prompt and the answer of the step before, sent again, and never many times that.
    assert!(charged[1].estimated);
    let least = cost(&used(first.input_tokens + first.output_tokens, 1));
    assert!((least..least * 2).contains(&charged[1].micros), "{}", charged[1].micros);
    assert_eq!(UnpaidRequest::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_turn_ends_when_the_money_does_and_keeps_what_it_did(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;
    leave(&user, 10).await?;

    let (turn, script) = started(
        &chat_of(&user).await?,
        vec![
            vec![
                Say::Words("I add it."),
                Say::AddTask("Report"),
                Say::Uses(used(9_000, 700)),
            ],
            vec![Say::Words("Never sent")],
        ],
    )
    .await?;
    let ended = ended(&turn).await?;

    assert_eq!(ended["status"], "stopped");
    assert_eq!(ended["notice"]["code"], "no_money");
    assert_eq!(ended["parts"][0]["text"], "I add it.");
    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 1);
    assert_eq!(
        script.0.lock().unwrap().len(),
        1,
        "a step was sent that nothing could pay for"
    );
    assert_eq!(UnpaidRequest::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_request_the_provider_refused_costs_nothing(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;

    let (turn, _) = started(&chat_of(&user).await?, vec![vec![Say::Limit]]).await?;
    assert_eq!(ended(&turn).await?["notice"]["code"], "rate_limited");

    assert!(charges(&user, UsageKind::Turn).await?.is_empty());
    assert_eq!(UnpaidRequest::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_request_that_never_left_costs_nothing(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;

    let (turn, _) = started(&chat_of(&user).await?, vec![vec![Say::Unreachable]]).await?;
    assert_eq!(ended(&turn).await?["notice"]["code"], "unavailable");

    assert!(charges(&user, UsageKind::Turn).await?.is_empty());
    assert_eq!(UnpaidRequest::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_turn_cut_because_pro_ended_says_so(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;

    let (turn, script) = started(
        &chat_of(&user).await?,
        vec![
            vec![
                Say::ProEnds(user.id),
                Say::AddTask("Report"),
                Say::Uses(used(9_000, 700)),
            ],
            vec![Say::Words("Never sent")],
        ],
    )
    .await?;
    let ended = ended(&turn).await?;

    assert_eq!(ended["status"], "stopped");
    assert_eq!(ended["notice"]["code"], "needs_pro");
    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 1);
    assert_eq!(script.0.lock().unwrap().len(), 1);

    Ok(())
}

const APART: &str = "ai_charges_stop";

/// The platform with a database of its own, named as `in_own_database` names it: there a row can be held against a turn.
fn platform_apart() -> Application {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());
    let server = base.rsplit_once('/').expect("a database URL").0;

    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("INERTIA_SSR", "false"),
            ("FACEDIVE_MODE", "platform"),
            ("FACEDIVE_ANTHROPIC_KEY", "sk-ant-of-facedive"),
        ])
        .with_env(
            "DATABASE_URL",
            format!("{server}/facedive_{APART}_{}", std::process::id()),
        )
        .create()
}

/// Stops the turn while its runner waits for a row of `table`, then lets the row go and answers what was charged.
async fn stopped_while_held(
    other: &Connection,
    table: &str,
    user: &User,
    steps: Vec<Vec<Say>>,
) -> laravel::Result<(Vec<(i64, bool)>, u64)> {
    let turn = create!(AiTurn {
        chat_id: chat_of(user).await?.id,
        user_id: user.id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: MODEL,
        beat_at: laravel::now().timestamp(),
    })
    .await?;
    let mut held = other.begin().await?;
    held.query(db::AssertSqlSafe(format!("SELECT 1 FROM {table} FOR UPDATE")))
        .select()
        .await?;
    let script = Script(Arc::new(Mutex::new(steps.into())));
    run::start(turn.clone(), ProviderTarget::custom_named("anthropic", script)).await?;
    for _ in 0..500 {
        let waiting: Option<i64> = other
            .query(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .scalar()
            .await?;
        if waiting >= Some(1) {
            break;
        }
        task::sleep(10.milliseconds()).await;
    }

    run::stop(&turn).await?;
    held.commit().await?;
    ended(&turn).await?;
    // A write the stop left behind lands now.
    task::sleep(200.milliseconds()).await;

    let charged = charges(user, UsageKind::Turn)
        .await?
        .iter()
        .filter(|entry| entry.source.starts_with(&turn.id.to_string()))
        .map(|entry| (entry.micros, entry.estimated))
        .collect();

    Ok((charged, UnpaidRequest::query().count().await?))
}

#[laravel::test(app = platform_apart)]
async fn a_stop_between_two_steps_keeps_the_real_cost_and_charges_nothing_unsent(
    app: Application,
) -> laravel::Result<()> {
    let first = used(9_000, 700);
    let (closing, opening) = in_own_database(&app, APART, async || {
        let user = on_pro(&app).await?;
        let other = db::default_connection()?;
        let steps = vec![
            vec![Say::AddTask("Report"), Say::Uses(first.clone())],
            vec![Say::Words("Never sent")],
        ];
        // The charge of the first step waits for the wallet.
        let closing = stopped_while_held(&other, "wallets", &user, steps).await?;
        // The row of the first request waits for the person it names.
        let opening = stopped_while_held(&other, "users", &user, vec![vec![Say::Words("Never sent")]]).await?;

        Ok((closing, opening))
    })
    .await?;

    assert_eq!(closing, (vec![(cost(&first), false)], 0));
    assert_eq!(opening, (vec![], 0));

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_message_nothing_can_pay_for_is_refused(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;
    leave(&user, 0).await?;

    for (path, body) in [
        ("/agent/turns", json!({ "key": uuid7(), "message": "Plan my week" })),
        ("/week-draft", json!({ "key": uuid7(), "weekStart": "2027-01-11" })),
    ] {
        let refused = app.post(path).acting_as(&user).json(body).await;
        assert_eq!(refused.status().as_u16(), 402, "{path}: {}", refused.text());
        assert_eq!(refused.json()["code"], "no_money", "{path}");
    }
    assert_eq!(AiTurn::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_request_a_crash_left_behind_is_charged_once_and_a_running_one_is_left_alone(
    app: Application,
) -> laravel::Result<()> {
    let user = on_pro(&app).await?;
    let left_behind = |step| {
        create!(UnpaidRequest {
            id: uuid7(),
            user_id: user.id,
            turn_id: Some(uuid7()),
            step: Some(step),
            model: MODEL,
            micros: 5_000,
            created_at: laravel::now().timestamp(),
        })
    };
    left_behind(0).await?;
    app.travel(14.minutes());
    left_behind(1).await?;
    learn::tick().await?;
    assert!(charges(&user, UsageKind::Turn).await?.is_empty());

    app.travel(2.minutes());
    learn::tick().await?;
    learn::tick().await?;

    let charged = charges(&user, UsageKind::Turn).await?;
    assert_eq!(charged.len(), 1);
    assert_eq!((charged[0].micros, charged[0].estimated), (5_000, true));
    assert_eq!(UnpaidRequest::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_row_that_cannot_be_charged_does_not_hold_up_the_others(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;
    let other = person("bob@example.com").await?;
    let turn_id = uuid7();
    // Another person's charge already has this name, so charging the first row fails every time.
    let taken = wallet::Work::Turn { turn_id, step: 0 };
    wallet::charge(other.id, taken, MODEL, wallet::Cost::Real(1)).await?;
    for step in [0, 1] {
        create!(UnpaidRequest {
            id: uuid7(),
            user_id: user.id,
            turn_id: Some(turn_id),
            step: Some(step),
            model: MODEL,
            micros: 5_000,
            created_at: laravel::now().timestamp(),
        })
        .await?;
    }

    app.travel(16.minutes());
    learn::tick().await?;

    assert_eq!(charges(&user, UsageKind::Turn).await?.len(), 1);
    assert_eq!(UnpaidRequest::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_learning_answer_that_does_not_fit_is_charged_for_its_output(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;
    says(&chat_of(&user).await?, "I like deep work before noon").await?;
    // Cut at its longest length, so it is no JSON.
    let usage = used(1_200, 4_000);
    let fake = Learner::fake().script([Reply::text(r#"{"lessons":["#).with_usage(usage.clone())]);

    app.travel(6.minutes());
    learn::tick().await?;

    fake.assert_prompted_times(1);
    let charged = charges(&user, UsageKind::Learning).await?;
    let costs: Vec<_> = charged.iter().map(|entry| (entry.micros, entry.estimated)).collect();
    assert_eq!(costs, [(cost(&usage), false)]);

    Ok(())
}

async fn says(chat: &AiChat, message: &str) -> laravel::Result<AiTurn> {
    create!(AiTurn {
        chat_id: chat.id,
        user_id: chat.user_id,
        idempotency_key: uuid7(),
        message,
        status: TurnStatus::Done,
        messages: json!([]),
        provider: Provider::Anthropic,
        model: MODEL,
        finished_at: Some(laravel::now().timestamp()),
    })
    .await
}

#[laravel::test(app = platform)]
async fn every_learning_request_is_charged_also_one_that_is_sent_again(app: Application) -> laravel::Result<()> {
    let user = on_pro(&app).await?;
    says(&chat_of(&user).await?, "I like deep work before noon").await?;
    let usage = used(1_200, 90);

    // A connection that is cut may have done its work.
    let cut = client::fake().with("*", client::failed_connection());
    app.travel(6.minutes());
    learn::tick().await?;
    cut.assert_sent_count(1);
    drop(cut);

    let answer = Reply::text(r#"{"lessons":[]}"#).with_usage(usage.clone());
    let fake = Learner::fake().script([answer]);
    app.travel(11.minutes());
    learn::tick().await?;
    fake.assert_prompted_times(1);

    let charged = charges(&user, UsageKind::Learning).await?;
    assert_eq!(charged.len(), 2);
    assert!(charged[0].estimated && charged[0].micros > 0);
    assert_eq!((charged[1].micros, charged[1].estimated), (cost(&usage), false));

    Ok(())
}

#[laravel::test(app = platform)]
async fn nothing_is_learned_without_pro_or_money_until_both_are_back(app: Application) -> laravel::Result<()> {
    let mut user = on_pro(&app).await?;
    says(&chat_of(&user).await?, "I like deep work before noon").await?;
    let fake = Learner::fake().reply(Learned::default());

    update!(user { plan: Plan::Basic }).await?;
    app.travel(6.minutes());
    learn::tick().await?;

    update!(user { plan: Plan::Pro }).await?;
    leave(&user, 0).await?;
    app.travel(2.hours());
    learn::tick().await?;
    assert!(fake.recorded().is_empty());

    wallet::add_credits(user.id, app::billing::CreditPack::Ten, "pi_1").await?;
    app.travel(2.hours());
    learn::tick().await?;
    assert_eq!(fake.recorded().len(), 1);

    Ok(())
}
