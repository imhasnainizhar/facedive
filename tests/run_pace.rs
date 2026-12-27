//! How often the driver looks at a run that is going (docs/architecture/runs.md, "Following is polling").

#[path = "common/fake_power.rs"]
mod fake_power;

use app::models::{PowerKind, Repeats, RunPlan, User};
use app::runs::driver::{claim_due, follow, lease_next};
use fake_power::FakePower;
use laravel::model::create;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;

/// A run whose work was sent at Monday 9:00, five seconds ago.
async fn going_run(app: &Application, provider: &FakePower) -> laravel::Result<()> {
    let nine: Timestamp = "2027-01-04T09:00:00Z".parse()?;
    app.travel_to(nine);
    create!(RunPlan {
        user: &User::factory().create().await?,
        idempotency_key: uuid7(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: PowerKind::Claude,
        model: Some("claude-sonnet-5-5".to_owned()),
        spend_limit_cents: Some(200),
        first_on: date(2027, 1, 4),
        start_minute: 540,
        repeats: Repeats::Never,
        next_on: Some(date(2027, 1, 4)),
        next_at: Some(nine),
    })
    .await?;
    claim_due().await?;
    while let Some(run) = lease_next().await? {
        follow(run, provider).await?;
    }
    app.travel(5.seconds());

    Ok(())
}

/// The provider's answer takes most of a second, so the look ends after its tick. The next tick must still look again.
#[laravel::test]
async fn a_fresh_run_is_looked_at_on_every_tick_of_five_seconds(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    going_run(&app, &provider).await?;

    for tick in 1..=5 {
        let run = lease_next().await?;
        assert!(run.is_some(), "tick {tick} passed the run over");
        app.travel(800.milliseconds());
        follow(run.or_abort(404)?, &provider).await?;
        app.travel(4200.milliseconds());
    }

    Ok(())
}

#[laravel::test]
async fn a_provider_that_answers_slowly_is_not_asked_again_at_once(app: Application) -> laravel::Result<()> {
    let provider = FakePower::default();
    going_run(&app, &provider).await?;

    let run = lease_next().await?.or_abort(404)?;
    app.travel(7.seconds());
    follow(run, &provider).await?;

    assert!(lease_next().await?.is_none(), "asked again at once");
    app.travel(3.seconds());
    assert!(lease_next().await?.is_some(), "the next tick passed the run over");

    Ok(())
}
