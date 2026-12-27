use app::models::{ClaudeRoutine, PowerKind, Repeats, Run, RunPlan, RunState, User};
use app::runs::driver::claim_due;
use app::runs::reason::Reason;
use laravel::model::{create, update};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};
use serde_json::Value;

fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a test moment")
}

/// Friday 1 January 2027, noon: the plans below start after it, unless a test sets out to plan one that has passed.
fn friday(app: &Application) {
    app.travel_to(at("2027-01-01T12:00:00Z"));
}

async fn person(timezone: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email: format!("{}@example.com", uuid7()),
        password: "a-long-password",
        timezone: timezone
    })
    .await
}

fn plan_body(first_on: &str, repeats: &str) -> Value {
    json!({
        "key": uuid7(), "title": "Summarise my week", "instructions": "Read the notes and write a summary.",
        "power": "claude", "model": "claude-sonnet-5-5", "firstOn": first_on, "startMinute": 540, "repeats": repeats,
    })
}

async fn planned(app: &Application, owner: &User, body: Value) -> TestResponse {
    app.post("/run-plans").acting_as(owner).json(body).await
}

async fn plan_id(app: &Application, owner: &User, first_on: &str, repeats: &str) -> laravel::Result<String> {
    let made = planned(app, owner, plan_body(first_on, repeats)).await;
    made.assert_created();

    Ok(made.json()["plan"]["id"].as_str().expect("an id").to_owned())
}

/// What the driver does when it claims a slot: a row for the day, live.
async fn claim(plan: &RunPlan, day: Date) -> laravel::Result<Run> {
    create!(Run {
        user_id: plan.user_id,
        plan_id: plan.id,
        slot_on: Some(day),
        idempotency_key: None::<Uuid>,
        starts_at: plan.next_at.expect("a slot to claim"),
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

async fn plan_of(id: &str) -> laravel::Result<RunPlan> {
    RunPlan::find_or_fail(id.parse::<Uuid>().expect("an id")).await
}

fn next_at(response: &TestResponse) -> Value {
    response.json()["plan"]["nextAt"].clone()
}

#[laravel::test]
async fn a_plan_is_saved_once_per_key_for_a_future_time_with_what_its_power_needs(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let stranger = person("UTC").await?;
    let theirs = create!(ClaudeRoutine {
        user: &stranger,
        name: "Weekly",
        routine_id: "trig_abc123",
        token: "secret-token-1234",
        last_four: "1234"
    })
    .await?;

    let body = plan_body("2027-01-04", "daily");
    let first = planned(&app, &owner, body.clone()).await;
    first.assert_created().assert_json(json!({ "plan": {
        "title": "Summarise my week", "model": "claude-sonnet-5-5", "spendLimitCents": 200, "nextAt": "2027-01-04T09:00:00Z",
    } }));
    let again = planned(&app, &owner, body).await;
    again.assert_ok();
    assert_eq!(again.json(), first.json());
    assert_eq!(RunPlan::query().count().await?, 1);

    // A time that has passed, a blank title, no model, and a routine that belongs to someone else.
    planned(&app, &owner, plan_body("2026-12-31", "never"))
        .await
        .assert_unprocessable()
        .assert_invalid(&["firstOn"]);
    let mut blank = plan_body("2027-01-04", "never");
    blank["title"] = json!("   ");
    planned(&app, &owner, blank)
        .await
        .assert_unprocessable()
        .assert_invalid(&["title"]);
    let mut no_model = plan_body("2027-01-04", "never");
    no_model.as_object_mut().unwrap().remove("model");
    planned(&app, &owner, no_model)
        .await
        .assert_unprocessable()
        .assert_invalid(&["model"]);
    let stolen = json!({
        "key": uuid7(), "title": "Hand over", "instructions": "Go.", "power": "claude_app", "routineId": theirs.id,
        "firstOn": "2027-01-04", "startMinute": 540, "repeats": "never",
    });
    planned(&app, &owner, stolen)
        .await
        .assert_unprocessable()
        .assert_invalid(&["routineId"]);
    assert_eq!(RunPlan::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_weekday_plan_that_starts_on_a_saturday_waits_for_monday(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;

    let made = planned(&app, &owner, plan_body("2027-01-02", "weekdays")).await;

    made.assert_created();
    assert_eq!(next_at(&made), json!("2027-01-04T09:00:00Z"));

    Ok(())
}

#[laravel::test]
async fn editing_moves_the_next_slot_past_a_claimed_one_and_keeps_the_past_run(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    let claimed = claim(&plan_of(&id).await?, date(2027, 1, 4)).await?;
    // The driver moved `next_at` on when it claimed the day; the edit works it out from the rows, not from that.
    app.travel_to(at("2027-01-04T09:30:00Z"));

    let edited = app
        .patch(format!("/run-plans/{id}"))
        .acting_as(&owner)
        .json(json!({ "title": "Summarise my month", "startMinute": 600 }))
        .await;

    edited
        .assert_ok()
        .assert_json(json!({ "plan": { "title": "Summarise my month" } }));
    assert_eq!(next_at(&edited), json!("2027-01-05T10:00:00Z"));
    let past = Run::find_or_fail(claimed.id).await?;
    assert_eq!(
        (past.title.as_str(), past.starts_at),
        ("Summarise my week", claimed.starts_at)
    );

    Ok(())
}

#[laravel::test]
async fn a_single_run_that_started_cannot_be_edited_and_one_that_has_not_can(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let started = plan_id(&app, &owner, "2027-01-04", "never").await?;
    let waiting = plan_id(&app, &owner, "2027-01-05", "never").await?;
    claim(&plan_of(&started).await?, date(2027, 1, 4)).await?;

    app.patch(format!("/run-plans/{started}"))
        .acting_as(&owner)
        .json(json!({ "title": "Too late" }))
        .await
        .assert_status(409)
        .assert_json_path("code", "already_started");
    app.patch(format!("/run-plans/{waiting}"))
        .acting_as(&owner)
        .json(json!({ "startMinute": 600 }))
        .await
        .assert_ok()
        .assert_json(json!({ "plan": { "nextAt": "2027-01-05T10:00:00Z" } }));

    Ok(())
}

#[laravel::test]
async fn a_single_plan_is_not_restored_after_its_time_and_a_repeating_one_is(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let single = plan_id(&app, &owner, "2027-01-04", "never").await?;
    let daily = plan_id(&app, &owner, "2027-01-04", "daily").await?;

    for id in [&single, &daily] {
        app.delete(format!("/run-plans/{id}"))
            .acting_as(&owner)
            .await
            .assert_no_content();
        app.get(format!("/run-plans/{id}"))
            .acting_as(&owner)
            .await
            .assert_not_found();
        app.delete(format!("/run-plans/{id}"))
            .acting_as(&owner)
            .await
            .assert_not_found();
    }
    app.travel_to(at("2027-01-10T08:00:00Z"));

    let single_back = app.post(format!("/run-plans/{single}/restore")).acting_as(&owner).await;
    single_back.assert_conflict().assert_json_path("code", "time_passed");
    let daily_back = app.post(format!("/run-plans/{daily}/restore")).acting_as(&owner).await;
    daily_back.assert_ok();
    assert_eq!(next_at(&daily_back), json!("2027-01-10T09:00:00Z"));
    app.get(format!("/run-plans/{daily}"))
        .acting_as(&owner)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn one_day_can_be_cancelled_and_restored_and_the_list_shows_every_slot_once(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    let listed = async || -> Vec<String> {
        let answer = app.get("/runs?from=2027-01-04&to=2027-01-06").acting_as(&owner).await;
        answer.assert_ok();
        answer.json()["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| format!("{} {}", run["slotOn"].as_str().unwrap(), run["state"].as_str().unwrap()))
            .collect()
    };
    assert_eq!(
        listed().await,
        ["2027-01-04 planned", "2027-01-05 planned", "2027-01-06 planned"]
    );

    app.delete(format!("/run-plans/{id}/days/2027-01-04"))
        .acting_as(&owner)
        .await
        .assert_no_content();
    // A second press is harmless.
    app.delete(format!("/run-plans/{id}/days/2027-01-04"))
        .acting_as(&owner)
        .await
        .assert_no_content();

    assert_eq!(listed().await, ["2027-01-05 planned", "2027-01-06 planned"]);
    let cancelled = Run::query().get().await?;
    assert_eq!(cancelled.len(), 1);
    assert_eq!(cancelled[0].state, RunState::Cancelled);
    let after = app.get(format!("/run-plans/{id}")).acting_as(&owner).await;
    assert_eq!(next_at(&after), json!("2027-01-05T09:00:00Z"));

    let back = app
        .post(format!("/run-plans/{id}/days/2027-01-04/restore"))
        .acting_as(&owner)
        .await;
    back.assert_ok();
    assert_eq!(next_at(&back), json!("2027-01-04T09:00:00Z"));
    assert_eq!(Run::query().count().await?, 0);

    // A day that has passed, and a day the plan does not fall on, are not coming days.
    app.delete(format!("/run-plans/{id}/days/2026-12-31"))
        .acting_as(&owner)
        .await
        .assert_not_found();
    let weekdays = plan_id(&app, &owner, "2027-01-04", "weekdays").await?;
    app.delete(format!("/run-plans/{weekdays}/days/2027-01-09"))
        .acting_as(&owner)
        .await
        .assert_not_found();
    app.delete(format!("/run-plans/{weekdays}/days/not-a-date"))
        .acting_as(&owner)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn a_claimed_slot_is_shown_as_its_run_and_never_twice(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    claim(&plan_of(&id).await?, date(2027, 1, 4)).await?;

    let answer = app.get("/runs?from=2027-01-04&to=2027-01-05").acting_as(&owner).await;

    answer.assert_ok();
    let runs = answer.json()["runs"].clone();
    let shown: Vec<(&str, bool)> = runs
        .as_array()
        .unwrap()
        .iter()
        .map(|run| (run["slotOn"].as_str().unwrap(), run["id"].is_null()))
        .collect();
    assert_eq!(shown, [("2027-01-04", false), ("2027-01-05", true)]);

    app.get("/runs?from=2027-01-01&to=2027-02-12")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_unprocessable()
        .assert_invalid(&["to"]);
    app.get("/runs?from=2027-01-05&to=2027-01-04")
        .acting_as(&owner)
        .header("Accept", "application/json")
        .await
        .assert_unprocessable()
        .assert_invalid(&["to"]);
    app.get("/runs?from=2027-01-01&to=2027-02-11")
        .acting_as(&owner)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn run_now_and_again_make_one_run_per_key_and_never_two_at_once(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    let key = uuid7();

    let now = app
        .post(format!("/run-plans/{id}/start"))
        .acting_as(&owner)
        .json(json!({ "key": key }))
        .await;
    now.assert_created()
        .assert_json(json!({ "run": { "state": "starting", "slotOn": null, "title": "Summarise my week" } }));
    let twice = app
        .post(format!("/run-plans/{id}/start"))
        .acting_as(&owner)
        .json(json!({ "key": key }))
        .await;
    twice.assert_ok();
    assert_eq!(twice.json(), now.json());
    app.post(format!("/run-plans/{id}/start"))
        .acting_as(&owner)
        .json(json!({ "key": uuid7() }))
        .await
        .assert_status(409)
        .assert_json_path("code", "still_running");
    let run_id = now.json()["run"]["id"].as_str().unwrap().to_owned();
    app.post(format!("/runs/{run_id}/again"))
        .acting_as(&owner)
        .json(json!({ "key": uuid7() }))
        .await
        .assert_status(409)
        .assert_json_path("code", "still_running");
    assert_eq!(Run::query().count().await?, 1);

    let mut run = Run::find_or_fail(run_id.parse::<Uuid>().unwrap()).await?;
    update!(run {
        state: RunState::Failed,
        reason: Some(Reason::Other),
        finished_at: Some(laravel::now().timestamp()),
        check_at: None::<Timestamp>
    })
    .await?;
    let key = uuid7();
    let again = app
        .post(format!("/runs/{run_id}/again"))
        .acting_as(&owner)
        .json(json!({ "key": key }))
        .await;
    again
        .assert_created()
        .assert_json(json!({ "run": { "state": "starting", "slotOn": null } }));
    app.post(format!("/runs/{run_id}/again"))
        .acting_as(&owner)
        .json(json!({ "key": key }))
        .await
        .assert_ok();
    assert_eq!(Run::query().count().await?, 2);
    assert_eq!(
        Run::find_or_fail(run_id.parse::<Uuid>().unwrap()).await?.state,
        RunState::Failed
    );

    Ok(())
}

#[laravel::test]
async fn another_persons_plans_days_and_runs_answer_404(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let stranger = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    let run = claim(&plan_of(&id).await?, date(2027, 1, 4)).await?;
    let body = json!({ "key": uuid7() });

    app.get(format!("/run-plans/{id}"))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.patch(format!("/run-plans/{id}"))
        .acting_as(&stranger)
        .json(json!({ "title": "Mine now" }))
        .await
        .assert_not_found();
    app.delete(format!("/run-plans/{id}"))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.post(format!("/run-plans/{id}/restore"))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.delete(format!("/run-plans/{id}/days/2027-01-05"))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.post(format!("/run-plans/{id}/days/2027-01-05/restore"))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.post(format!("/run-plans/{id}/start"))
        .acting_as(&stranger)
        .json(body.clone())
        .await
        .assert_not_found();
    app.get(format!("/runs/{}", run.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    app.post(format!("/runs/{}/again", run.id))
        .acting_as(&stranger)
        .json(body)
        .await
        .assert_not_found();

    let theirs = app
        .get("/runs?from=2027-01-04&to=2027-01-06")
        .acting_as(&stranger)
        .await;
    assert_eq!(theirs.json()["runs"], json!([]));
    assert_eq!(plan_of(&id).await?.title, "Summarise my week");
    assert!(plan_of(&id).await?.deleted_at.is_none());

    Ok(())
}

#[laravel::test]
async fn a_new_time_zone_moves_the_next_slot_but_a_claimed_slot_stays_claimed(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    claim(&plan_of(&id).await?, date(2027, 1, 4)).await?;

    app.patch("/settings/account")
        .acting_as(&owner)
        .json(json!({ "timezone": "Asia/Tokyo" }))
        .await
        .assert_ok();

    // 09:00 in Tokyo is 00:00 UTC; the 4th is taken, so the next free slot is the 5th.
    let moved = plan_of(&id).await?;
    assert_eq!(moved.next_at, Some(at("2027-01-05T00:00:00Z")));
    assert_eq!(moved.next_on, Some(date(2027, 1, 5)));
    assert_eq!((moved.power, moved.repeats), (PowerKind::Claude, Repeats::Daily));

    Ok(())
}

async fn listed_on(app: &Application, owner: &User, day: &str) -> Vec<(String, String)> {
    let answer = app.get(format!("/runs?from={day}&to={day}")).acting_as(owner).await;
    answer.assert_ok();

    answer.json()["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|run| {
            (
                run["startsAt"].as_str().unwrap().to_owned(),
                run["state"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[laravel::test]
async fn a_slot_that_is_due_and_not_yet_claimed_is_still_listed_as_planned(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    plan_id(&app, &owner, "2027-01-04", "daily").await?;
    app.travel_to(at("2027-01-04T09:00:02Z"));

    assert_eq!(
        listed_on(&app, &owner, "2027-01-04").await,
        [("2027-01-04T09:00:00Z".to_owned(), "planned".to_owned())]
    );

    Ok(())
}

#[laravel::test]
async fn a_change_while_a_slot_is_due_keeps_it_unless_its_day_is_cancelled_or_its_time_changes(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let once = plan_id(&app, &owner, "2027-01-04", "never").await?;
    let daily = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    app.travel_to(at("2027-01-04T09:00:02Z"));
    let due = json!("2027-01-04T09:00:00Z");
    let edit = async |id: &str, body: Value| {
        let answer = app.patch(format!("/run-plans/{id}")).acting_as(&owner).json(body).await;
        answer.assert_ok();
        next_at(&answer)
    };

    assert_eq!(edit(&once, json!({ "title": "Renamed" })).await, due);
    assert_eq!(edit(&daily, json!({ "title": "Renamed" })).await, due);
    app.delete(format!("/run-plans/{daily}/days/2027-01-06"))
        .acting_as(&owner)
        .await
        .assert_no_content();
    assert_eq!(
        next_at(&app.post(format!("/run-plans/{daily}/restore")).acting_as(&owner).await),
        due
    );
    assert_eq!(
        next_at(&app.get(format!("/run-plans/{daily}")).acting_as(&owner).await),
        due
    );

    // Cancelling the due day takes it away, and undoing that brings it back.
    app.delete(format!("/run-plans/{daily}/days/2027-01-04"))
        .acting_as(&owner)
        .await
        .assert_no_content();
    assert_eq!(
        next_at(&app.get(format!("/run-plans/{daily}")).acting_as(&owner).await),
        json!("2027-01-05T09:00:00Z")
    );
    let back = app
        .post(format!("/run-plans/{daily}/days/2027-01-04/restore"))
        .acting_as(&owner)
        .await;
    back.assert_ok();
    assert_eq!(next_at(&back), due);

    // A new time takes it away too.
    assert_eq!(
        edit(&once, json!({ "startMinute": 600 })).await,
        json!("2027-01-04T10:00:00Z")
    );

    Ok(())
}

#[laravel::test]
async fn a_new_time_zone_keeps_the_old_moment_of_a_coming_slot_whose_new_time_has_passed(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let once = plan_id(&app, &owner, "2027-01-04", "never").await?;
    let daily = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    app.travel_to(at("2027-01-04T06:00:00Z"));

    // 09:00 in Tokyo was at 00:00 UTC, three hours ago.
    app.patch("/settings/account")
        .acting_as(&owner)
        .json(json!({ "timezone": "Asia/Tokyo" }))
        .await
        .assert_ok();

    for id in [&once, &daily] {
        let plan = plan_of(id).await?;
        assert_eq!(plan.next_at, Some(at("2027-01-04T09:00:00Z")), "{id}");
        assert_eq!(plan.next_on, Some(date(2027, 1, 4)), "{id}");
    }
    // Tokyo is already on the 4th at 15:00, and the 5th comes after.
    let listed = listed_on(&app, &owner, "2027-01-04").await;
    assert_eq!(
        listed
            .iter()
            .filter(|(starts, _)| starts == "2027-01-04T09:00:00Z")
            .count(),
        2
    );

    Ok(())
}

#[laravel::test]
async fn a_plan_changed_to_never_can_still_be_edited_after_its_earlier_days_ran(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    claim(&plan_of(&id).await?, date(2027, 1, 4)).await?;
    app.travel_to(at("2027-01-04T12:00:00Z"));

    app.patch(format!("/run-plans/{id}"))
        .acting_as(&owner)
        .json(json!({ "repeats": "never", "firstOn": "2027-01-10" }))
        .await
        .assert_ok();

    app.patch(format!("/run-plans/{id}"))
        .acting_as(&owner)
        .json(json!({ "title": "Fixed" }))
        .await
        .assert_ok()
        .assert_json(json!({ "plan": { "title": "Fixed", "nextAt": "2027-01-10T09:00:00Z" } }));

    Ok(())
}

#[laravel::test]
async fn a_known_key_with_other_content_answers_409_with_the_saved_plan(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let body = plan_body("2027-01-04", "daily");
    let first = planned(&app, &owner, body.clone()).await;
    first.assert_created();

    let mut corrected = body.clone();
    corrected["startMinute"] = json!(600);
    let refused = planned(&app, &owner, corrected).await;

    refused.assert_status(409);
    assert_eq!(
        refused.json(),
        json!({
            "code": "key_used",
            "message": "This run was already saved, with other content. What is saved is in plan.",
            "plan": first.json()["plan"],
        })
    );
    // The same content with spaces around the text is the same save.
    let mut spaced = body;
    spaced["title"] = json!("  Summarise my week ");
    planned(&app, &owner, spaced).await.assert_ok();
    assert_eq!(RunPlan::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_save_sent_again_after_its_start_time_finds_the_plan_it_made(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let body = plan_body("2027-01-04", "never");
    planned(&app, &owner, body.clone()).await.assert_created();
    app.travel_to(at("2027-01-04T09:00:05Z"));

    planned(&app, &owner, body).await.assert_ok();

    assert_eq!(RunPlan::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn run_now_on_a_plan_that_does_not_repeat_is_the_planned_run_and_does_not_run_again(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "never").await?;

    let started = app
        .post(format!("/run-plans/{id}/start"))
        .acting_as(&owner)
        .json(json!({ "key": uuid7() }))
        .await;
    started.assert_created();
    assert_eq!(
        next_at(&app.get(format!("/run-plans/{id}")).acting_as(&owner).await),
        Value::Null
    );

    app.travel_to(at("2027-01-04T09:00:10Z"));
    claim_due().await?;

    assert_eq!(Run::query().count().await?, 1);
    assert!(listed_on(&app, &owner, "2027-01-04").await.is_empty());

    Ok(())
}

#[laravel::test]
async fn run_now_pressed_again_after_a_lost_answer_finds_its_run_even_when_that_has_ended(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "never").await?;
    let key = uuid7();
    let press = async || {
        app.post(format!("/run-plans/{id}/start"))
            .acting_as(&owner)
            .json(json!({ "key": key }))
            .await
    };

    let first = press().await;
    first.assert_created();
    press().await.assert_ok();
    let mut run = Run::query().first().await?.or_abort(404)?;
    update!(run {
        state: RunState::Done,
        finished_at: Some(laravel::now().timestamp()),
        check_at: None::<Timestamp>
    })
    .await?;

    let again = press().await;
    again.assert_ok();
    assert_eq!(again.json()["run"]["id"], first.json()["run"]["id"]);
    assert_eq!(Run::query().count().await?, 1, "the work would be paid for twice");

    Ok(())
}

#[laravel::test]
async fn undo_brings_back_a_slot_that_passed_less_than_an_hour_ago_and_says_when_it_is_too_late(
    app: Application,
) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let once = plan_id(&app, &owner, "2027-01-04", "never").await?;
    let daily = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    let whole = format!("/run-plans/{once}");
    let day = format!("/run-plans/{daily}/days/2027-01-04");

    app.travel_to(at("2027-01-04T08:59:55Z"));
    for path in [&whole, &day] {
        app.delete(path).acting_as(&owner).await.assert_no_content();
    }
    app.travel_to(at("2027-01-04T10:00:01Z"));
    for path in [&whole, &day] {
        app.post(format!("{path}/restore"))
            .acting_as(&owner)
            .await
            .assert_status(409)
            .assert_json_path("code", "time_passed");
    }
    app.travel_to(at("2027-01-04T09:00:02Z"));
    for path in [&whole, &day] {
        let back = app.post(format!("{path}/restore")).acting_as(&owner).await;
        back.assert_ok();
        assert_eq!(next_at(&back), json!("2027-01-04T09:00:00Z"), "{path}");
    }

    Ok(())
}

#[laravel::test]
async fn a_due_run_still_starts_when_only_its_repeat_is_changed(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let id = plan_id(&app, &owner, "2027-01-04", "never").await?;
    app.travel_to(at("2027-01-04T09:00:02Z"));

    let edited = app
        .patch(format!("/run-plans/{id}"))
        .acting_as(&owner)
        .json(json!({ "repeats": "daily" }))
        .await;

    edited.assert_ok();
    assert_eq!(next_at(&edited), json!("2027-01-04T09:00:00Z"));

    Ok(())
}

#[laravel::test]
async fn a_slot_claimed_after_a_move_west_does_not_come_a_second_time(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let once = plan_id(&app, &owner, "2027-01-04", "never").await?;
    let daily = plan_id(&app, &owner, "2027-01-04", "daily").await?;
    app.travel_to(at("2027-01-04T09:00:02Z"));
    app.patch("/settings/account")
        .acting_as(&owner)
        .json(json!({ "timezone": "America/New_York" }))
        .await
        .assert_ok();

    claim_due().await?;

    assert_eq!(plan_of(&once).await?.next_at, None);
    assert_eq!(plan_of(&daily).await?.next_at, Some(at("2027-01-05T14:00:00Z")));

    Ok(())
}

#[laravel::test]
async fn a_key_finds_the_plan_it_made_for_its_owner_only(app: Application) -> laravel::Result<()> {
    friday(&app);
    let owner = person("UTC").await?;
    let stranger = person("UTC").await?;
    let body = plan_body("2027-01-04", "never");
    let path = format!("/run-plans/{}?by=key", body["key"].as_str().unwrap());

    app.get(&path).acting_as(&owner).await.assert_not_found();
    let made = planned(&app, &owner, body).await;
    let found = app.get(&path).acting_as(&owner).await;
    found.assert_ok();
    assert_eq!(found.json(), made.json());
    app.get(&path).acting_as(&stranger).await.assert_not_found();

    // A cancelled plan used its key up all the same.
    let id = made.json()["plan"]["id"].as_str().unwrap().to_owned();
    app.delete(format!("/run-plans/{id}"))
        .acting_as(&owner)
        .await
        .assert_no_content();
    app.get(&path).acting_as(&owner).await.assert_ok();

    Ok(())
}
