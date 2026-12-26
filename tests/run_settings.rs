use app::models::{ClaudeRoutine, PowerKind, Repeats, Run, RunPlan, RunState, User};
use laravel::db;
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;

const TOKEN: &str = "sk-ant-oat01-SECRET-TOKEN-9z8y";

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

async fn save(app: &Application, user: &User, name: &str, routine_id: &str) -> TestResponse {
    app.post("/settings/runs/routines")
        .acting_as(user)
        .json(json!({ "name": name, "routineId": routine_id, "token": TOKEN }))
        .await
}

#[laravel::test]
async fn a_saved_routine_keeps_its_token_encrypted_and_shows_only_the_last_four(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    // An address pasted whole is understood.
    let created = save(
        &app,
        &user,
        "  Weekly digest ",
        "https://api.anthropic.com/v1/claude_code/routines/trig_01AbC9/fire",
    )
    .await;
    created
        .assert_created()
        .assert_json_path("routine.routineId", "trig_01AbC9");
    created.assert_json_path("routine.name", "Weekly digest");
    created.assert_json_path("routine.lastFour", "9z8y");
    assert!(!created.text().contains(TOKEN), "{}", created.text());

    let routine = ClaudeRoutine::query().first().await?.expect("saved");
    assert_eq!(routine.token.as_str(), TOKEN);
    let stored = db::query!("SELECT token FROM claude_routines")
        .scalar::<String>()
        .await?;
    let stored = stored.expect("a stored token");
    assert!(!stored.contains("SECRET"), "{stored}");

    let page = app.get("/settings/runs").acting_as(&user).await;
    page.assert_ok().assert_see("Weekly digest");
    assert!(
        !page.text().contains(TOKEN) && !page.text().contains("SECRET"),
        "{}",
        page.text()
    );

    Ok(())
}

#[laravel::test]
async fn a_bad_id_or_a_second_copy_is_refused_on_the_field_and_the_token_is_not_echoed(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    save(&app, &user, "Digest", "trig_01AbC9").await.assert_created();
    let twice = save(&app, &user, "Again", "trig_01AbC9").await;
    twice.assert_unprocessable().assert_invalid(&["routine_id"]);
    assert!(!twice.text().contains("SECRET"), "{}", twice.text());

    for bad in ["routine_01", "trig_", "trig_a-b", "https://example.com/"] {
        let refused = save(&app, &user, "Digest", bad).await;
        refused.assert_unprocessable().assert_invalid(&["routine_id"]);
        assert!(!refused.text().contains("SECRET"), "{bad}: {}", refused.text());
    }
    assert_eq!(ClaudeRoutine::query().get().await?.len(), 1);

    // Another person may add the same routine id.
    let other = User::factory().create().await?;
    save(&app, &other, "Mine", "trig_01AbC9").await.assert_created();

    Ok(())
}

#[laravel::test]
async fn another_persons_routine_cannot_be_removed(app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    save(&app, &owner, "Digest", "trig_01AbC9").await.assert_created();
    let id = ClaudeRoutine::query().first().await?.expect("saved").id;
    let path = format!("/settings/runs/routines/{id}");

    app.delete(&path).acting_as(&other).await.assert_not_found();
    app.delete("/settings/runs/routines/not-an-id")
        .acting_as(&owner)
        .await
        .assert_not_found();
    assert_eq!(ClaudeRoutine::query().get().await?.len(), 1);

    app.delete(&path).acting_as(&owner).await.assert_no_content();
    assert!(ClaudeRoutine::query().first().await?.is_none());

    Ok(())
}

#[laravel::test(app = platform)]
async fn removing_a_routine_answers_404_on_the_platform(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.delete("/settings/runs/routines/0198f5a0-0000-7000-8000-000000000000")
        .acting_as(&user)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_routine_that_a_working_run_uses_cannot_be_removed_until_the_run_is_handed_over(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    save(&app, &user, "Digest", "trig_01AbC9").await.assert_created();
    let routine = ClaudeRoutine::query().first().await?.expect("saved");
    let plan = create!(RunPlan {
        user: &user,
        idempotency_key: uuid7(),
        title: "Weekly digest",
        instructions: "Go.",
        power: PowerKind::ClaudeApp,
        routine_id: Some(routine.id),
        first_on: date(2027, 1, 4),
        start_minute: 540,
        repeats: Repeats::Never,
    })
    .await?;
    let now = laravel::now().timestamp();
    let mut run = create!(Run {
        user_id: user.id,
        plan_id: plan.id,
        idempotency_key: Some(uuid7()),
        starts_at: now,
        title: "Weekly digest",
        instructions: "Go.",
        power: PowerKind::ClaudeApp,
        routine_id: Some(routine.id),
        state: RunState::Running,
        check_at: now,
    })
    .await?;
    let path = format!("/settings/runs/routines/{}", routine.id);

    let refused = app.delete(&path).acting_as(&user).await;

    refused.assert_status(409).assert_json_path("code", "routine_in_use");
    assert!(
        refused.json()["message"].as_str().unwrap().contains("Weekly digest"),
        "{}",
        refused.text()
    );
    assert_eq!(ClaudeRoutine::query().get().await?.len(), 1);

    update!(run {
        state: RunState::HandedOver,
        finished_at: Some(now),
        check_at: None::<Timestamp>
    })
    .await?;
    app.delete(&path).acting_as(&user).await.assert_no_content();
    assert!(ClaudeRoutine::query().first().await?.is_none());

    Ok(())
}

#[laravel::test]
async fn a_token_of_four_characters_or_fewer_is_not_shown(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let created = app
        .post("/settings/runs/routines")
        .acting_as(&user)
        .json(json!({ "name": "Digest", "routineId": "trig_01AbC9", "token": "abcd" }))
        .await;

    created.assert_created().assert_json_path("routine.lastFour", "****");
    assert!(!created.text().contains("abcd"), "{}", created.text());

    Ok(())
}
