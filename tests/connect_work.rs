//! Runs done by the person's own app and the schedules it reports, through the addresses the browser and the app call.

use app::connect::grants;
use app::models::{Run, RunState, User};
use app::runs::driver::{claim_due, own_app, tick};
use app::runs::reason::Reason;
use laravel::model::update;
use laravel::str::{Uuid, uuid7};
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

mod common;

use common::{app_of, in_own_database, person, rpc, tool};

async fn take(app: &Application, token: &str) -> Value {
    let (work, refused) = tool(app, token, "take_due_work", json!({})).await;
    assert!(!refused, "{work}");

    work
}

fn eight_on_monday(app: &Application) {
    app.travel_to("2027-01-04T08:00:00Z".parse::<Timestamp>().expect("a moment"));
}

/// Plans a run for the person's own app at 9:00 on Monday, as the form does. Answers with the plan's id.
async fn plan_at_nine(app: &Application, owner: &User, title: &str, repeats: &str) -> String {
    let made = app
        .post("/run-plans")
        .acting_as(owner)
        .json(json!({
            "key": uuid7(), "title": title, "instructions": "Read my notes and write a summary.",
            "power": "own_app", "firstOn": "2027-01-04", "startMinute": 540, "repeats": repeats,
        }))
        .await;
    made.assert_created();

    made.json()["plan"]["id"].as_str().expect("an id").to_owned()
}

/// Monday 9:00, with a run offered to the person's apps.
async fn offered(app: &Application, owner: &User) -> laravel::Result<Run> {
    eight_on_monday(app);
    plan_at_nine(app, owner, "Summarise my week", "never").await;
    app.travel(1.hour());
    claim_due().await?;

    only_run(owner).await
}

async fn only_run(owner: &User) -> laravel::Result<Run> {
    let mut runs = Run::query().filter(Run::user_id.eq(owner.id)).get().await?;
    assert_eq!(runs.len(), 1);

    Ok(runs.remove(0))
}

/// The driver as the server runs it, until its background steps are done.
async fn drive(run: &Run) -> laravel::Result<Run> {
    tick().await?;
    for _ in 0..200 {
        let now = Run::find(run.id).await?.or_abort(404)?;
        if now.lease_until.is_none() {
            return Ok(now);
        }
        task::sleep(10.milliseconds()).await;
    }

    panic!("the driver kept its lease on {}", run.id)
}

async fn monday(app: &Application, owner: &User) -> Value {
    let listed = app.get("/runs?from=2027-01-04&to=2027-01-04").acting_as(owner).await;
    listed.assert_successful();

    listed.json().clone()
}

#[laravel::test]
async fn a_planned_run_is_taken_done_and_sent_back_once(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    eight_on_monday(&app);
    plan_at_nine(&app, &owner, "Summarise my week", "never").await;
    assert_eq!(monday(&app, &owner).await["runs"][0]["state"], "planned");
    assert_eq!(take(&app, &token).await, json!({ "result": "Nothing is due." }));

    app.travel(1.hour());
    tick().await?;
    let waiting = monday(&app, &owner).await["runs"][0].clone();
    assert_eq!(
        (&waiting["state"], &waiting["power"]),
        (&json!("offered"), &json!("own_app"))
    );

    let work = take(&app, &token).await;
    assert_eq!(
        work,
        json!({
            "run_id": waiting["id"], "title": "Summarise my week",
            "instructions": "Read my notes and write a summary.", "planned_for": "2027-01-04T09:00:00+00:00", "left": 0,
        })
    );
    assert_eq!(monday(&app, &owner).await["runs"][0]["state"], "running");
    assert_eq!(take(&app, &token).await, json!({ "result": "Nothing is due." }));

    let first = json!({ "run_id": work["run_id"], "result": "Three notes, one <b>summary</b>." });
    let (saved, refused) = tool(&app, &token, "finish_work", first.clone()).await;
    assert!(!refused && saved["saved"] == true, "{saved}");
    // An app that lost the answer sends it again; another result must not replace what the person has read.
    let (again, refused) = tool(&app, &token, "finish_work", first).await;
    assert!(!refused, "{again}");
    let (_, refused) = tool(
        &app,
        &token,
        "finish_work",
        json!({ "run_id": work["run_id"], "result": "Never mind.", "failed": true }),
    )
    .await;
    assert!(refused);

    let shown = app
        .get(format!("/runs/{}", work["run_id"].as_str().expect("an id")))
        .acting_as(&owner)
        .await;
    let run = &shown.json()["run"];
    assert_eq!(
        (&run["state"], &run["result"], &run["reason"]),
        (&json!("done"), &json!("Three notes, one <b>summary</b>."), &Value::Null)
    );

    Ok(())
}

#[laravel::test]
async fn a_stopped_run_ends_at_once_and_takes_no_result(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    let run = offered(&app, &owner).await?;
    let work = take(&app, &token).await;

    let stopped = app.post(format!("/runs/{}/stop", run.id)).acting_as(&owner).await;
    stopped.assert_successful();
    assert_eq!(stopped.json()["run"]["state"], "stopped");
    assert_eq!(stopped.json()["run"]["stopping"], false);

    let (answer, refused) = tool(
        &app,
        &token,
        "finish_work",
        json!({ "run_id": work["run_id"], "result": "Done." }),
    )
    .await;
    assert!(refused, "{answer}");
    let after = only_run(&owner).await?;
    assert_eq!((after.state, after.result), (RunState::Stopped, None));

    let again = app
        .post(format!("/runs/{}/again", run.id))
        .acting_as(&owner)
        .json(json!({ "key": uuid7() }))
        .await;
    assert_eq!(again.json()["run"]["state"], "offered");
    let id = again.json()["run"]["id"].as_str().expect("an id").to_owned();
    app.post(format!("/runs/{id}/stop"))
        .acting_as(&owner)
        .await
        .assert_successful();
    assert_eq!(take(&app, &token).await, json!({ "result": "Nothing is due." }));

    Ok(())
}

#[laravel::test]
async fn cancelling_takes_back_only_work_no_app_has_taken(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    eight_on_monday(&app);
    let whole = plan_at_nine(&app, &owner, "Cancelled whole", "never").await;
    let one_day = plan_at_nine(&app, &owner, "Cancelled today", "daily").await;
    let taken = plan_at_nine(&app, &owner, "Already taken", "never").await;
    app.travel(1.hour());
    claim_due().await?;
    // Taken by hand, so that the test does not depend on which of the three is given out first.
    let running = Run::query()
        .filter(Run::plan_id.eq(taken.parse::<Uuid>()?))
        .first()
        .await?
        .or_abort(404)?;
    let mut held = running.clone();
    update!(held {
        state: RunState::Running,
        started_at: Some(laravel::now().timestamp())
    })
    .await?;

    for path in [
        format!("/run-plans/{whole}"),
        format!("/run-plans/{one_day}/days/2027-01-04"),
        format!("/run-plans/{taken}"),
    ] {
        app.delete(&path).acting_as(&owner).await.assert_no_content();
    }

    assert_eq!(take(&app, &token).await, json!({ "result": "Nothing is due." }));
    let runs = monday(&app, &owner).await["runs"].clone();
    let state_of = |plan: &str| {
        let rows = runs.as_array().expect("a list");
        rows.iter()
            .find(|run| run["planId"] == plan)
            .map(|run| run["state"].clone())
    };
    assert_eq!(state_of(&whole), Some(json!("stopped")), "{runs}");
    assert_eq!(state_of(&one_day), Some(json!("stopped")), "{runs}");
    assert_eq!(state_of(&taken), Some(json!("running")), "{runs}");

    Ok(())
}

#[laravel::test]
async fn undo_offers_cancelled_work_again_within_two_hours_but_not_work_the_person_stopped(
    app: Application,
) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    eight_on_monday(&app);
    let whole = plan_at_nine(&app, &owner, "Cancelled whole", "never").await;
    let one_day = plan_at_nine(&app, &owner, "Cancelled today", "daily").await;
    let stopped = plan_at_nine(&app, &owner, "Stopped by hand", "daily").await;
    app.travel(1.hour());
    claim_due().await?;
    let by_hand = Run::query()
        .filter(Run::plan_id.eq(stopped.parse::<Uuid>()?))
        .first()
        .await?
        .or_abort(404)?;
    app.post(format!("/runs/{}/stop", by_hand.id))
        .acting_as(&owner)
        .await
        .assert_successful();
    app.travel(1.minute());

    let paths = [
        format!("/run-plans/{whole}"),
        format!("/run-plans/{one_day}/days/2027-01-04"),
        format!("/run-plans/{stopped}"),
    ];
    for path in &paths {
        app.delete(path).acting_as(&owner).await.assert_no_content();
    }
    app.travel(2.hours());
    for path in &paths[..2] {
        app.post(format!("{path}/restore"))
            .acting_as(&owner)
            .await
            .assert_status(409)
            .assert_json_path("code", "time_passed");
    }
    app.travel_to("2027-01-04T09:59:00Z".parse::<Timestamp>()?);
    for path in &paths {
        app.post(format!("{path}/restore")).acting_as(&owner).await.assert_ok();
    }

    let mut given = Vec::new();
    while let Some(title) = take(&app, &token).await["title"].as_str() {
        given.push(title.to_owned());
    }
    given.sort_unstable();
    assert_eq!(given, ["Cancelled today", "Cancelled whole"]);

    Ok(())
}

#[laravel::test]
async fn undo_offers_cancelled_work_until_the_offer_would_have_ended(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    eight_on_monday(&app);
    let whole = plan_at_nine(&app, &owner, "Cancelled whole", "never").await;
    let one_day = plan_at_nine(&app, &owner, "Cancelled today", "daily").await;
    let paths = [
        format!("/run-plans/{whole}"),
        format!("/run-plans/{one_day}/days/2027-01-04"),
    ];
    app.travel(1.hour());
    claim_due().await?;
    let cancel = async || {
        for path in &paths {
            app.delete(path).acting_as(&owner).await.assert_no_content();
        }
    };

    cancel().await;
    app.travel_to("2027-01-04T10:59:00Z".parse::<Timestamp>()?);
    for path in &paths {
        app.post(format!("{path}/restore")).acting_as(&owner).await.assert_ok();
    }
    assert_eq!(monday(&app, &owner).await["runs"][0]["state"], "offered");
    assert_eq!(monday(&app, &owner).await["runs"][1]["state"], "offered");

    cancel().await;
    app.travel(1.minute());
    for path in &paths {
        app.post(format!("{path}/restore"))
            .acting_as(&owner)
            .await
            .assert_status(409)
            .assert_json_path("code", "time_passed");
    }
    assert_eq!(take(&app, &token).await, json!({ "result": "Nothing is due." }));

    Ok(())
}

#[laravel::test]
async fn disconnecting_an_app_hands_its_unfinished_work_over_at_once(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (connection, token) = app_of(&owner, "Claude").await?;
    let run = offered(&app, &owner).await?;
    let opened = async || {
        let shown = app.get(format!("/runs/{}", run.id)).acting_as(&owner).await;
        shown.json()["run"].clone()
    };
    take(&app, &token).await;

    let page = app.get("/settings/apps").acting_as(&owner).await;
    assert_eq!(
        page.assert_inertia().page().props["appSettings"]["connections"][0]["workUnderWay"],
        1
    );
    let before = opened().await;
    assert_eq!(
        (&before["state"], &before["appGone"]),
        (&json!("running"), &json!(false))
    );

    grants::end(&owner, &connection.id.to_string()).await?;

    let after = opened().await;
    assert_eq!(
        (&after["state"], &after["appGone"]),
        (&json!("handed_over"), &json!(true))
    );
    assert!(after["finishedAt"].is_string(), "{after}");

    Ok(())
}

#[laravel::test]
async fn without_a_connected_app_no_run_is_started_for_your_own_app(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (connection, token) = app_of(&owner, "Claude").await?;
    let run = offered(&app, &owner).await?;
    take(&app, &token).await;
    grants::end(&owner, &connection.id.to_string()).await?;

    for start in [
        format!("/runs/{}/again", run.id),
        format!("/run-plans/{}/start", run.plan_id),
    ] {
        app.post(start)
            .acting_as(&owner)
            .json(json!({ "key": uuid7() }))
            .await
            .assert_status(409)
            .assert_json_path("code", "no_app");
    }
    only_run(&owner).await?;

    Ok(())
}

#[laravel::test]
async fn an_app_that_is_disconnected_while_it_asks_takes_nothing(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (connection, _) = app_of(&owner, "Claude").await?;
    offered(&app, &owner).await?;

    grants::end(&owner, &connection.id.to_string()).await?;

    assert!(own_app::take_offered(&owner, connection.id).await?.is_none());
    assert_eq!(only_run(&owner).await?.state, RunState::Offered);

    Ok(())
}

#[laravel::test]
async fn work_is_reached_only_by_the_app_that_took_it(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let stranger = person("stranger@example.com").await?;
    let (connection, token) = app_of(&owner, "Claude").await?;
    let (_, other_app) = app_of(&owner, "ChatGPT").await?;
    let (_, foreign) = app_of(&stranger, "Claude").await?;
    let run = offered(&app, &owner).await?;

    assert_eq!(take(&app, &foreign).await, json!({ "result": "Nothing is due." }));
    let result = json!({ "run_id": run.id, "result": "Done." });
    let (_, early) = tool(&app, &token, "finish_work", result.clone()).await;
    assert!(early, "nobody has taken the work yet");

    take(&app, &token).await;
    for other in [&other_app, &foreign] {
        let (answer, refused) = tool(&app, other, "finish_work", result.clone()).await;
        assert!(refused, "{answer}");
    }

    grants::end(&owner, &connection.id.to_string()).await?;
    rpc(
        &app,
        &token,
        "tools/call",
        json!({ "name": "finish_work", "arguments": result }),
    )
    .await
    .assert_unauthorized();
    let after = only_run(&owner).await?;
    assert_eq!((after.state, after.result), (RunState::HandedOver, None));

    Ok(())
}

#[laravel::test]
async fn offered_work_fails_after_two_hours_even_when_the_last_app_is_gone(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (connection, _) = app_of(&owner, "Claude").await?;
    let ready = async || {
        let page = app.get("/settings/apps").acting_as(&owner).await;
        page.assert_inertia().page().props["runs"]["powers"][3].clone()
    };
    assert_eq!(ready().await, json!({ "id": "own_app", "ready": true }));
    let run = offered(&app, &owner).await?;

    grants::end(&owner, &connection.id.to_string()).await?;
    assert_eq!(ready().await, json!({ "id": "own_app", "ready": false }));

    // No key, no routine and no app: none of that may end the run early, as it would for a run with a provider.
    app.travel(119.minutes());
    assert_eq!(drive(&run).await?.state, RunState::Offered);

    app.travel(1.minute());
    let after = drive(&run).await?;
    assert_eq!(
        (after.state, after.reason),
        (RunState::Failed, Some(Reason::NotPickedUp))
    );

    Ok(())
}

#[laravel::test]
async fn work_without_an_answer_is_handed_over_until_its_result_comes(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "Claude").await?;
    let run = offered(&app, &owner).await?;
    app.travel(90.minutes());
    let work = take(&app, &token).await;

    // The hour counts from the moment the app took it, not from the run's time.
    app.travel(59.minutes());
    assert_eq!(drive(&run).await?.state, RunState::Running);
    app.travel(1.minute());
    assert_eq!(drive(&run).await?.state, RunState::HandedOver);

    app.travel(3.hours());
    let (answer, refused) = tool(
        &app,
        &token,
        "finish_work",
        json!({ "run_id": work["run_id"], "result": "The notes were locked.", "failed": true }),
    )
    .await;
    assert!(!refused, "{answer}");
    let after = only_run(&owner).await?;
    assert_eq!(
        (after.state, after.reason, after.result.as_deref()),
        (
            RunState::Failed,
            Some(Reason::AppFailed),
            Some("The notes were locked.")
        )
    );

    Ok(())
}

#[laravel::test]
async fn a_slot_does_not_start_while_earlier_work_is_still_on_offer(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    app_of(&owner, "Claude").await?;
    eight_on_monday(&app);
    let plan = plan_at_nine(&app, &owner, "Summarise my day", "daily").await;
    app.travel_to("2027-01-04T07:30:00Z".parse::<Timestamp>()?);
    app.post(format!("/run-plans/{plan}/start"))
        .acting_as(&owner)
        .json(json!({ "key": uuid7() }))
        .await
        .assert_created();

    // 90 minutes on, longer than a run may take but not than an offer lasts.
    app.travel(90.minutes());
    claim_due().await?;

    let runs = monday(&app, &owner).await["runs"].clone();
    assert_eq!(runs[0]["state"], "offered");
    assert_eq!(runs[1]["reason"]["code"], "overlap", "{runs}");

    Ok(())
}

#[laravel::test]
async fn a_report_replaces_the_apps_list_and_goes_with_its_connection(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (connection, token) = app_of(&owner, "ChatGPT").await?;
    let (_, other) = app_of(&owner, "Claude").await?;
    let listed = async || {
        let page = app.get("/settings/apps").acting_as(&owner).await;
        page.assert_inertia().page().props["appSettings"]["reported"].clone()
    };
    let names = |reported: &Value| -> Vec<String> {
        let rows = reported.as_array().expect("a list");
        rows.iter()
            .map(|row| row["name"].as_str().unwrap_or_default().to_owned())
            .collect()
    };

    let news = json!({ "name": "News", "runs_when": "every day at 7", "next_at": "2027-01-04T07:00:00+01:00" });
    tool(&app, &other, "report_schedules", json!({ "schedules": [news] })).await;
    tool(
        &app,
        &token,
        "report_schedules",
        json!({ "schedules": [{ "name": "Old", "runs_when": "never again" }] }),
    )
    .await;
    let (answer, refused) = tool(
        &app,
        &token,
        "report_schedules",
        json!({ "schedules": [
            { "name": "Inbox", "runs_when": "every Monday at 9", "next_at": "2027-01-04T09:00:00Z" },
            { "name": "Later", "runs_when": "every Tuesday at 9", "next_at": "2027-01-05T09:00:00Z" },
            { "name": "Someday", "runs_when": "when asked" },
        ] }),
    )
    .await;
    assert!(!refused && answer["shown"] == 3, "{answer}");

    // The browser refuses the whole calendar over one entry without a moment, so those stay in Settings.
    let calendar = monday(&app, &owner).await["reported"].clone();
    assert_eq!(names(&calendar), ["News", "Inbox"]);
    let inbox = calendar[1].as_object().expect("an entry");
    assert_eq!(
        (&inbox["app"], &inbox["runsWhen"], &inbox["nextAt"]),
        (
            &json!("ChatGPT"),
            &json!("every Monday at 9"),
            &json!("2027-01-04T09:00:00Z")
        )
    );
    assert!(inbox["id"].is_string() && inbox["seenAt"].is_string(), "{inbox:?}");
    let all = listed().await;
    assert_eq!(names(&all), ["Inbox", "Later", "News", "Someday"]);
    assert_eq!(all[3].get("nextAt"), Some(&Value::Null));

    let too_many = vec![json!({ "name": "One", "runs_when": "daily" }); 51];
    let (_, refused) = tool(&app, &token, "report_schedules", json!({ "schedules": too_many })).await;
    assert!(refused);
    assert_eq!(names(&listed().await).len(), 4, "a refused report changes nothing");

    grants::end(&owner, &connection.id.to_string()).await?;
    assert_eq!(names(&listed().await), ["News"]);
    assert_eq!(names(&monday(&app, &owner).await["reported"]), ["News"]);

    Ok(())
}

#[laravel::test]
async fn a_new_report_keeps_the_id_of_a_schedule_with_the_same_name(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let (_, token) = app_of(&owner, "ChatGPT").await?;
    let report = async |schedules: Value| {
        let (answer, refused) = tool(&app, &token, "report_schedules", json!({ "schedules": schedules })).await;
        assert!(!refused, "{answer}");
        let page = app.get("/settings/apps").acting_as(&owner).await;
        let listed = page.assert_inertia().page().props["appSettings"]["reported"].clone();

        listed.as_array().expect("a list").clone()
    };

    let first = report(json!([
        { "name": "Digest", "runs_when": "at 9" },
        { "name": "Digest", "runs_when": "at 17" },
        { "name": "Inbox", "runs_when": "at 9", "next_at": "2027-01-04T09:00:00Z" },
        { "name": "Old", "runs_when": "never" },
    ]))
    .await;
    let second = report(json!([
        { "name": "Inbox", "runs_when": "at 10", "next_at": "2027-01-04T10:00:00Z" },
        { "name": "Digest", "runs_when": "at 9" },
        { "name": "Digest", "runs_when": "at 17" },
        { "name": "New", "runs_when": "daily" },
    ]))
    .await;

    let (ids, names) = (
        |rows: &[Value]| -> Vec<Value> { rows[..3].iter().map(|row| row["id"].clone()).collect() },
        |rows: &[Value]| -> Vec<Value> { rows.iter().map(|row| row["name"].clone()).collect() },
    );
    assert_eq!(names(&second), ["Digest", "Digest", "Inbox", "New"]);
    assert_eq!(ids(&second), ids(&first));
    assert_eq!(
        (&second[2]["runsWhen"], &second[2]["nextAt"]),
        (&json!("at 10"), &json!("2027-01-04T10:00:00Z"))
    );

    Ok(())
}

fn overlapping() -> Application {
    common::overlapping("connect_work")
}

#[laravel::test(app = overlapping)]
async fn apps_asking_at_once_never_get_the_same_work(app: Application) -> laravel::Result<()> {
    let outcome = in_own_database(&app, "connect_work", async || {
        let owner = person("owner@example.com").await?;
        let (_, claude) = app_of(&owner, "Claude").await?;
        let (_, chatgpt) = app_of(&owner, "ChatGPT").await?;
        eight_on_monday(&app);
        for title in ["One", "Two", "Three", "Four"] {
            plan_at_nine(&app, &owner, title, "never").await;
        }
        app.travel(1.hour());
        claim_due().await?;

        let (a, b, c, d, e, f) = task::join!(
            take(&app, &claude),
            take(&app, &chatgpt),
            take(&app, &claude),
            take(&app, &chatgpt),
            take(&app, &claude),
            take(&app, &chatgpt)
        );

        Ok([a, b, c, d, e, f])
    })
    .await;

    let answers = outcome?;
    let mut given: Vec<&str> = answers.iter().filter_map(|work| work["title"].as_str()).collect();
    given.sort_unstable();
    assert_eq!(given, ["Four", "One", "Three", "Two"], "{answers:?}");

    Ok(())
}
