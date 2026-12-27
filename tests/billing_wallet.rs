mod common;

use app::billing::prices;
use app::billing::wallet::{self, Cost, Left, TakenBack, Work};
use app::billing::{ALLOWANCE_MICROS, CreditPack, MICROS_PER_DOLLAR};
use app::models::{CreditEntry, Plan, PowerKind, Provider, Repeats, Run, RunPlan, RunState, UsageEntry, User};
use common::person;
use laravel::ai::Usage;
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, DatabaseManager};
use laravel::model::{create, update};
use laravel::str::{Uuid, uuid7};
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;

const DOLLAR: i64 = MICROS_PER_DOLLAR;
const MODEL: &str = "claude-opus-5-6";
const JANUARY: &str = "2027-01-01T00:00:00Z";
const FEBRUARY: &str = "2027-02-01T00:00:00Z";
const MARCH: &str = "2027-03-01T00:00:00Z";

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a moment")
}

async fn on_pro(email: &str) -> laravel::Result<User> {
    let mut user = person(email).await?;
    update!(user { plan: Plan::Pro }).await?;

    Ok(user)
}

/// A person on Pro whose January is paid.
async fn in_january(app: &Application, email: &str) -> laravel::Result<User> {
    app.travel_to(at("2027-01-10T12:00:00Z"));
    let user = on_pro(email).await?;
    wallet::grant_month(user.id, &format!("in_jan_{email}"), at(JANUARY), at(FEBRUARY)).await?;

    Ok(user)
}

fn a_step() -> Work {
    Work::Turn {
        turn_id: uuid7(),
        step: 1,
    }
}

async fn spend(user: &User, micros: i64) -> laravel::Result<UsageEntry> {
    wallet::charge(user.id, a_step(), MODEL, Cost::Real(micros)).await
}

async fn a_run(owner: &User) -> laravel::Result<Uuid> {
    let plan = create!(RunPlan {
        user: owner,
        idempotency_key: uuid7(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: PowerKind::Claude,
        model: MODEL,
        spend_limit_cents: 500,
        first_on: date(2027, 1, 4),
        start_minute: 540,
        repeats: Repeats::Daily,
    })
    .await?;
    let run = create!(Run {
        user_id: owner.id,
        plan_id: plan.id,
        idempotency_key: uuid7(),
        starts_at: laravel::now().timestamp(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: PowerKind::Claude,
        model: MODEL,
        spend_limit_cents: 500,
        state: RunState::Starting,
        check_at: laravel::now().timestamp(),
    })
    .await?;

    Ok(run.id)
}

fn used(left: &Left) -> i64 {
    left.allowance.expect("a paid month is under way").used_micros
}

#[laravel::test(app = platform)]
async fn a_step_told_twice_is_charged_once(app: Application) -> laravel::Result<()> {
    let user = in_january(&app, "a@example.com").await?;
    let turn_id = uuid7();
    let step = |step| Work::Turn { turn_id, step };

    wallet::charge(user.id, step(1), MODEL, Cost::Real(2 * DOLLAR)).await?;
    let repeat = wallet::charge(user.id, step(1), MODEL, Cost::Real(3 * DOLLAR)).await?;
    wallet::charge(user.id, step(2), MODEL, Cost::Real(DOLLAR)).await?;

    assert_eq!(repeat.micros, 2 * DOLLAR);
    assert_eq!(used(&wallet::left(user.id).await?), 3 * DOLLAR);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_cost_is_split_at_the_edge_and_never_goes_below_zero(app: Application) -> laravel::Result<()> {
    let user = in_january(&app, "a@example.com").await?;
    wallet::add_credits(user.id, CreditPack::Ten, "pi_1").await?;
    spend(&user, 13 * DOLLAR).await?;

    let across = spend(&user, 5 * DOLLAR).await?;
    assert_eq!((across.from_allowance, across.from_credits), (2 * DOLLAR, 3 * DOLLAR));

    let above = spend(&user, 9 * DOLLAR).await?;
    assert_eq!(
        (above.micros, above.from_allowance, above.from_credits),
        (9 * DOLLAR, 0, 7 * DOLLAR)
    );

    let left = wallet::left(user.id).await?;
    assert_eq!((left.micros, left.credit_micros), (0, 0));

    Ok(())
}

#[laravel::test(app = platform)]
async fn money_set_aside_for_a_run_is_not_spent_by_a_chat_or_another_run(app: Application) -> laravel::Result<()> {
    let user = in_january(&app, "a@example.com").await?;
    let (first, second) = (a_run(&user).await?, a_run(&user).await?);

    assert!(wallet::hold(user.id, first, 10 * DOLLAR).await?);
    assert!(
        wallet::hold(user.id, first, 10 * DOLLAR).await?,
        "a retry keeps its place"
    );
    assert!(!wallet::hold(user.id, second, 6 * DOLLAR).await?);

    let chat = spend(&user, 7 * DOLLAR).await?;
    assert_eq!(chat.from_allowance, 5 * DOLLAR);

    let run = wallet::settle(user.id, first, MODEL, Some(9 * DOLLAR))
        .await?
        .expect("a charge");
    assert_eq!(run.from_allowance, 9 * DOLLAR);
    assert_eq!(wallet::left(user.id).await?.micros, DOLLAR);

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_hold_ends_once_however_the_run_ends(app: Application) -> laravel::Result<()> {
    let user = in_january(&app, "a@example.com").await?;
    let (paid, unknown, unsent) = (a_run(&user).await?, a_run(&user).await?, a_run(&user).await?);
    for run in [paid, unknown, unsent] {
        assert!(wallet::hold(user.id, run, 4 * DOLLAR).await?);
    }

    wallet::settle(user.id, paid, MODEL, Some(DOLLAR)).await?;
    wallet::settle(user.id, paid, MODEL, None).await?;
    let whole = wallet::settle(user.id, unknown, MODEL, None).await?.expect("a charge");
    wallet::release(user.id, unsent).await?;
    wallet::release(user.id, unsent).await?;
    let after_the_end = wallet::hold(user.id, paid, 4 * DOLLAR).await?;

    assert_eq!((whole.from_allowance, whole.estimated), (4 * DOLLAR, true));
    assert!(!after_the_end, "nothing would ever end this hold");
    let left = wallet::left(user.id).await?;
    assert_eq!((left.held_micros, left.micros), (0, ALLOWANCE_MICROS - 5 * DOLLAR));

    Ok(())
}

#[laravel::test(app = platform)]
async fn a_run_that_works_across_a_renewal_is_paid_from_the_new_month(app: Application) -> laravel::Result<()> {
    let user = in_january(&app, "a@example.com").await?;
    let run = a_run(&user).await?;
    spend(&user, 11 * DOLLAR).await?;
    assert!(wallet::hold(user.id, run, 4 * DOLLAR).await?);

    app.travel_to(at("2027-02-01T00:00:00Z"));
    assert!(wallet::grant_month(user.id, "in_feb", at(FEBRUARY), at(MARCH)).await?);
    assert!(!wallet::grant_month(user.id, "in_feb", at(FEBRUARY), at(MARCH)).await?);
    // Nothing of January carries over, and the run still has its money.
    assert_eq!(wallet::left(user.id).await?.micros, 11 * DOLLAR);

    wallet::settle(user.id, run, MODEL, Some(3 * DOLLAR)).await?;
    let left = wallet::left(user.id).await?;
    assert_eq!((used(&left), left.micros), (3 * DOLLAR, 12 * DOLLAR));

    app.travel_to(at("2027-01-31T23:59:59Z"));
    assert_eq!(used(&wallet::left(user.id).await?), 11 * DOLLAR);

    Ok(())
}

#[laravel::test(app = platform)]
async fn credits_that_were_used_and_refunded_pause_the_ai_until_they_are_made_up(
    app: Application,
) -> laravel::Result<()> {
    let user = in_january(&app, "a@example.com").await?;
    assert!(wallet::add_credits(user.id, CreditPack::Ten, "pi_1").await?);
    assert!(!wallet::add_credits(user.id, CreditPack::Ten, "pi_1").await?);
    spend(&user, 23 * DOLLAR).await?;

    assert!(wallet::take_back(user.id, TakenBack::Refund, "re_1", 10 * DOLLAR).await?);
    assert!(!wallet::take_back(user.id, TakenBack::Refund, "re_1", 10 * DOLLAR).await?);
    let paused = wallet::left(user.id).await?;
    assert_eq!((paused.micros, paused.credit_micros), (0, -8 * DOLLAR));
    let not_charged = spend(&user, DOLLAR).await?;
    assert_eq!((not_charged.from_allowance, not_charged.from_credits), (0, 0));

    wallet::add_credits(user.id, CreditPack::Twenty, "pi_2").await?;
    let left = wallet::left(user.id).await?;
    assert_eq!((left.micros, left.credit_micros), (12 * DOLLAR, 12 * DOLLAR));

    let entries: Option<i64> = CreditEntry::query()
        .filter(CreditEntry::user_id.eq(user.id))
        .sum(CreditEntry::micros)
        .await?;
    assert_eq!(entries, Some(12 * DOLLAR), "the entries explain the balance");

    Ok(())
}

#[laravel::test(app = platform)]
async fn credits_wait_while_a_person_is_on_basic(app: Application) -> laravel::Result<()> {
    let mut user = in_january(&app, "a@example.com").await?;
    let run = a_run(&user).await?;
    wallet::add_credits(user.id, CreditPack::Ten, "pi_1").await?;

    // February was not paid: credits go on by themselves while Pro does.
    app.travel_to(at("2027-02-03T12:00:00Z"));
    assert_eq!(wallet::left(user.id).await?.micros, 10 * DOLLAR);

    update!(user { plan: Plan::Basic }).await?;
    let left = wallet::left(user.id).await?;
    assert_eq!((left.micros, left.credit_micros), (0, 10 * DOLLAR));
    assert!(!wallet::hold(user.id, run, DOLLAR).await?);

    Ok(())
}

#[test]
fn a_step_is_priced_by_its_own_prompt_and_rounded_once() {
    let step = |input: u64, read: u64, write: u64, output: u64| Usage {
        input_tokens: input,
        output_tokens: output,
        cache_read_input_tokens: Some(read),
        cache_write_input_tokens: Some(write),
        reasoning_tokens: Some(output),
    };
    let haiku = |usage| prices::cost(Provider::Anthropic, "claude-haiku-5-5", &usage);

    // Cached tokens are part of the prompt and are not paid twice: 10,000 x $4 + 60,000 x $0.20 + 30,000 x $5
    // + 1,000 x $20, each for a million.
    let opus = prices::cost(
        Provider::Anthropic,
        "claude-opus-5-6",
        &step(100_000, 60_000, 30_000, 1_000),
    );
    assert_eq!(opus, Some(40_000 + 12_000 + 150_000 + 20_000));

    // The longer prompt costs more for all of the step, and only above the limit.
    assert_eq!(haiku(step(100_000, 90_000, 0, 1_000)), Some(1_000 + 900 + 500));
    assert_eq!(haiku(step(100_001, 90_001, 0, 1_000)), Some(5_000 + 4_500 + 2_500));

    // 0.5 + 0.5 is one micro-dollar; 0.9 is none, because nothing is added to the list price.
    assert_eq!(haiku(step(5, 0, 0, 1)), Some(1));
    assert_eq!(haiku(step(9, 0, 0, 0)), Some(0));

    assert_eq!(
        prices::cost(Provider::Anthropic, "claude-opus-5-7", &step(1, 0, 0, 1)),
        None
    );
    assert!(!prices::has_price(Provider::Google, "gemini-4-hydrogen"));
}

/// The shared test database runs a whole test on one connection, where nothing overlaps. This test gets its own.
fn own_database() -> String {
    format!("facedive_wallet_{}", std::process::id())
}

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!("{}/{database}", base.rsplit_once('/').expect("a database URL").0)
}

fn overlapping() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("INERTIA_SSR", "false"),
            ("FACEDIVE_MODE", "platform"),
        ])
        .with_env("DATABASE_URL", database_url(&own_database()))
        .create()
}

#[laravel::test(app = overlapping)]
async fn changes_of_one_wallet_at_the_same_moment_do_not_overspend(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        let spender = in_january(&app, "a@example.com").await?;
        wallet::add_credits(spender.id, CreditPack::Ten, "pi_1").await?;
        let costs = task::join!(
            spend(&spender, 10 * DOLLAR),
            spend(&spender, 10 * DOLLAR),
            spend(&spender, 10 * DOLLAR),
            spend(&spender, 10 * DOLLAR),
        );
        let costs = [costs.0?, costs.1?, costs.2?, costs.3?];

        let repeater = in_january(&app, "b@example.com").await?;
        let step = a_step();
        let tell = || wallet::charge(repeater.id, step, MODEL, Cost::Real(DOLLAR));
        let told = task::join!(tell(), tell(), tell(), tell());
        let told = [told.0?.id, told.1?.id, told.2?.id, told.3?.id];

        let runner = in_january(&app, "c@example.com").await?;
        let (first, second) = (a_run(&runner).await?, a_run(&runner).await?);
        let held = task::join!(
            wallet::hold(runner.id, first, 10 * DOLLAR),
            wallet::hold(runner.id, second, 10 * DOLLAR),
        );

        // Nobody has a wallet row before the first payment.
        let buyer = on_pro("d@example.com").await?;
        let buy = || wallet::add_credits(buyer.id, CreditPack::Ten, "pi_2");
        let bought = task::join!(buy(), buy());

        Ok::<_, laravel::Error>((
            costs.iter().map(|cost| cost.from_allowance).sum::<i64>(),
            costs.iter().map(|cost| cost.from_credits).sum::<i64>(),
            wallet::left(spender.id).await?.micros,
            (told, used(&wallet::left(repeater.id).await?)),
            [held.0?, held.1?],
            [bought.0?, bought.1?],
            wallet::left(buyer.id).await?.credit_micros,
        ))
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    let (from_allowance, from_credits, left, repeated, held, bought, credits) = outcome?;
    assert_eq!((from_allowance, from_credits, left), (15 * DOLLAR, 10 * DOLLAR, 0));
    assert_eq!(repeated, ([repeated.0[0]; 4], DOLLAR));
    assert_ne!(held[0], held[1], "the money covers one of the two runs");
    assert_ne!(bought[0], bought[1], "one payment gives its credits once");
    assert_eq!(credits, 10 * DOLLAR);

    Ok(())
}
