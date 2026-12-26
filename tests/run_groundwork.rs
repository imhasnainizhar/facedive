use app::models::{PowerKind, Repeats, Run, RunPlan, RunState, User};
use laravel::db;
use laravel::model::create;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::civil::{Date, date};

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

async fn a_plan(owner: &User) -> laravel::Result<RunPlan> {
    create!(RunPlan {
        user: owner,
        idempotency_key: uuid7(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: PowerKind::Claude,
        model: "claude-sonnet-5-5",
        spend_limit_cents: 200,
        first_on: date(2027, 1, 4),
        start_minute: 540,
        repeats: Repeats::Daily,
    })
    .await
}

/// A run of `plan` that has started: on a slot of the plan, or by hand when `slot` is `None`.
async fn run_of(plan: &RunPlan, slot: Option<Date>) -> laravel::Result<Run> {
    create!(Run {
        user_id: plan.user_id,
        plan_id: plan.id,
        slot_on: slot,
        idempotency_key: slot.is_none().then(uuid7),
        starts_at: laravel::now().timestamp(),
        title: plan.title.clone(),
        instructions: plan.instructions.clone(),
        power: plan.power,
        model: plan.model.clone(),
        spend_limit_cents: plan.spend_limit_cents,
        state: RunState::Starting,
        check_at: laravel::now().timestamp(),
    })
    .await
}

#[laravel::test]
async fn the_database_lets_one_slot_start_one_run(_app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let plan = a_plan(&owner).await?;
    let monday = date(2027, 1, 4);

    run_of(&plan, Some(monday)).await?;
    // Other days and runs started by hand are fine, so the refusal below is about the same slot twice.
    run_of(&plan, Some(date(2027, 1, 5))).await?;
    run_of(&plan, None).await?;
    run_of(&plan, None).await?;

    let second = run_of(&plan, Some(monday))
        .await
        .expect_err("a slot must not start a second run");

    assert!(db::is_unique_violation(&second), "{second}");

    Ok(())
}

#[laravel::test(app = platform)]
async fn runs_answer_404_on_the_platform_even_signed_in(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let id = "0198f5a0-0000-7000-8000-000000000000";

    for path in [
        "/runs?from=2027-01-04&to=2027-01-10".to_owned(),
        format!("/runs/{id}"),
        format!("/run-plans/{id}"),
        "/settings/runs".to_owned(),
    ] {
        app.get(&path).acting_as(&owner).await.assert_not_found();
    }
    for path in [
        "/run-plans".to_owned(),
        format!("/runs/{id}/stop"),
        format!("/run-plans/{id}/start"),
        "/settings/runs/routines".to_owned(),
    ] {
        app.post(&path)
            .acting_as(&owner)
            .json(json!({ "key": uuid7() }))
            .await
            .assert_not_found();
    }
    app.delete(format!("/run-plans/{id}/days/2027-01-04"))
        .acting_as(&owner)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
fn the_stand_in_address_is_refused_outside_local() {
    // The test harness cannot run as `local`, so this is the application as it starts, with the settings given here.
    let started = |env: &str| {
        app::configure()
            .with_envs([
                ("APP_ENV", env),
                ("APP_KEY", "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
                ("FACEDIVE_MODE", "self-host"),
                ("FACEDIVE_RUNS_STAND_IN_URL", "http://localhost:4010"),
            ])
            .try_create()
    };

    started("local").unwrap_or_else(|error| panic!("{error}"));
    for refused in ["production", "testing"] {
        let Err(error) = started(refused) else {
            panic!("the stand-in address must stop a `{refused}` server from starting");
        };
        assert!(error.to_string().contains("FACEDIVE_RUNS_STAND_IN_URL"), "{error}");
    }
}
