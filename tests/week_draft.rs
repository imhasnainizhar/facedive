//! "Plan my week": what the agent may suggest, and what the person's answer does with it (BR-MEM-17 to 21).

use app::agent::run;
use app::agent::tools::{self, PlannerAgent};
use app::models::{
    AiChange, AiKey, AiTurn, ChangeAction, Event, EventSource, Provider, Suggestion, SuggestionState, Task, TaskStatus,
    User,
};
use laravel::ai::{Agent, Reply};
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, DatabaseManager};
use laravel::http::client;
use laravel::model::{create, update};
use laravel::str::{Uuid, uuid7};
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};
use serde_json::Value;

/// Friday 26 March 2027, 11:00 in Paris. On Sunday the 28th the clocks there go from 02:00 to 03:00.
const NOW: &str = "2027-03-26T10:00:00Z";
const MONDAY: &str = "2027-03-22";
const FRIDAY: Date = date(2027, 3, 26);
const SATURDAY: Date = date(2027, 3, 27);

fn at(moment: &str) -> Timestamp {
    moment.parse().expect("a timestamp")
}

async fn person(email: &str) -> laravel::Result<User> {
    let user = create!(User {
        name: "Ada",
        email,
        password: "a-long-password",
        timezone: "Europe/Paris",
        ai_provider: Some(Provider::Anthropic),
        ai_model: Some("claude-sonnet-5-5".to_owned()),
        ai_model_name: Some("Claude Sonnet 5.5".to_owned()),
    })
    .await?;
    create!(AiKey {
        user: &user,
        provider: Provider::Anthropic,
        secret: "sk-ant-test-1234",
        last_four: "1234",
    })
    .await?;

    Ok(user)
}

async fn task_of(user: &User, title: &str, slot: Option<(Date, i16)>) -> laravel::Result<Task> {
    create!(Task {
        user: user,
        title,
        status: TaskStatus::Todo,
        due_on: slot.map(|(day, _)| day),
        start_minute: slot.map(|(_, start)| start),
        duration_minutes: slot.map(|_| 60),
    })
    .await
}

async fn event_of(user: &User, starts: &str, ends: &str) -> laravel::Result<Event> {
    create!(Event {
        user: user,
        idempotency_key: uuid7(),
        title: "Review",
        starts_at: at(starts),
        ends_at: at(ends),
        source: EventSource::Own,
    })
    .await
}

fn block(title: &str, day: &str, start: &str) -> Value {
    json!({ "title": title, "date": day, "start": start, "minutes": 60, "why": "You focus well then" })
}

fn placing(task: Uuid, day: &str, start: &str) -> Value {
    json!({ "task_id": task.to_string(), "date": day, "start": start, "minutes": 60, "why": "It is due soon" })
}

async fn ended(turn_id: Uuid) -> laravel::Result<AiTurn> {
    let mut watched = run::watch(&AiTurn::find_or_fail(turn_id).await?);
    task::timeout(5.seconds(), async {
        while watched.next().await?.is_some() {}
        Ok::<_, laravel::Error>(())
    })
    .await??;

    AiTurn::find_or_fail(turn_id).await
}

/// Presses Plan my week while the model answers with these calls, and waits for the end.
async fn drafted_with(app: &Application, user: &User, calls: Vec<(&str, Value)>) -> laravel::Result<AiTurn> {
    let replies = calls
        .into_iter()
        .map(|(tool, arguments)| Reply::call(tool, arguments))
        .chain([Reply::text("Have a look.")]);
    let _fake = PlannerAgent::fake().script(replies);

    let sent = app
        .post("/week-draft")
        .acting_as(user)
        .json(json!({ "weekStart": MONDAY }))
        .await;
    sent.assert_created().assert_json_path("turn.message", "Plan my week");

    ended(serde_json::from_value(sent.json()["turn"]["id"].clone())?).await
}

async fn drafted(app: &Application, user: &User, times: Vec<Value>) -> laravel::Result<AiTurn> {
    drafted_with(app, user, vec![("suggest_times", json!({ "times": times }))]).await
}

/// What the model read back from its tool calls.
fn read_by_the_model(turn: &AiTurn) -> String {
    turn.messages.to_string()
}

async fn suggestions_of(user: &User) -> laravel::Result<Vec<Suggestion>> {
    Suggestion::query()
        .filter(Suggestion::user_id.eq(user.id))
        .order_by(Suggestion::due_on.asc())
        .order_by(Suggestion::start_minute.asc())
        .get()
        .await
}

async fn shown(app: &Application, user: &User) -> Vec<String> {
    let response = app
        .get("/suggestions?from=2027-03-22&to=2027-03-28")
        .acting_as(user)
        .await;
    let body = response.assert_ok().json().clone();

    body["suggestions"]
        .as_array()
        .expect("suggestions")
        .iter()
        .map(|suggestion| suggestion["title"].as_str().expect("a title").to_owned())
        .collect()
}

async fn accept(app: &Application, user: &User, ids: &[Uuid]) -> Value {
    let response = app
        .post("/suggestions/accept")
        .acting_as(user)
        .json(json!({ "ids": ids }))
        .await;

    response.assert_ok().json().clone()
}

#[laravel::test]
async fn a_block_that_is_taken_past_skipped_or_not_the_persons_to_place_is_refused_with_the_reason(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    let other = person("bob@example.com").await?;
    let theirs = task_of(&other, "Their secret", None).await?;
    let timed = task_of(&user, "Dentist", Some((SATURDAY, 14 * 60))).await?;
    let mut finished = task_of(&user, "Filed", None).await?;
    update!(finished {
        status: TaskStatus::Done,
        done_at: Some(at(NOW)),
    })
    .await?;
    let open = task_of(&user, "Report", None).await?;
    // Saturday 10:00 to 11:00 in Paris, and Sunday 10:00 to 11:00, which is an hour earlier in UTC.
    event_of(&user, "2027-03-27T09:00:00Z", "2027-03-27T10:00:00Z").await?;
    event_of(&user, "2027-03-28T08:00:00Z", "2027-03-28T09:00:00Z").await?;

    let cases = [
        (
            block("Over the event", "2027-03-27", "10:30"),
            "That overlaps an event.",
        ),
        (
            block("Over the event after the clocks change", "2027-03-28", "10:30"),
            "That overlaps an event.",
        ),
        (
            block("Over the dentist", "2027-03-27", "14:30"),
            "That overlaps a task that has a time.",
        ),
        (
            block("Over the report", "2027-03-27", "16:30"),
            "That overlaps another suggestion.",
        ),
        (
            block("Ten minutes ago in Paris", "2027-03-26", "10:50"),
            "That time is in the past.",
        ),
        (
            block("Skipped", "2027-03-28", "02:30"),
            "That time does not exist on that day.",
        ),
        (
            block("Next week", "2027-03-29", "09:00"),
            "That day is not one of the days being planned.",
        ),
        (
            placing(theirs.id, "2027-03-27", "18:00"),
            "There is no unfinished task without a time",
        ),
        (
            placing(timed.id, "2027-03-27", "19:00"),
            "There is no unfinished task without a time",
        ),
        (
            placing(finished.id, "2027-03-27", "20:00"),
            "There is no unfinished task without a time",
        ),
        (
            placing(open.id, "2027-03-27", "21:00"),
            "That task already has a time in this draft.",
        ),
    ];
    let mut times = vec![placing(open.id, "2027-03-27", "16:00")];
    times.extend(cases.iter().map(|(proposal, _)| proposal.clone()));

    let turn = drafted(&app, &user, times).await?;

    let kept: Vec<String> = suggestions_of(&user).await?.into_iter().map(|s| s.title).collect();
    assert_eq!(kept, ["Report"]);
    let read = read_by_the_model(&turn);
    for (_, reason) in &cases {
        assert!(read.contains(reason), "{reason} is not in {read}");
    }
    assert_eq!(read.matches("overlaps an event").count(), 2, "{read}");
    assert!(!read.contains("Their secret"), "{read}");
    // Nothing is on the calendar yet.
    let report = Task::find_or_fail(open.id).await?;
    assert_eq!((report.due_on, report.start_minute), (None, None));
    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 3);
    assert_eq!(AiChange::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn accepting_records_a_change_of_the_draft_that_can_be_undone(app: Application) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    let other = person("bob@example.com").await?;
    let report = task_of(&user, "Report", None).await?;
    let turn = drafted(
        &app,
        &user,
        vec![
            placing(report.id, "2027-03-26", "14:00"),
            block("Focus", "2027-03-27", "09:00"),
        ],
    )
    .await?;
    let ids: Vec<Uuid> = suggestions_of(&user).await?.iter().map(|s| s.id).collect();

    // Another person's ids are nothing to them: not shown, accepted or dismissed.
    assert!(shown(&app, &other).await.is_empty());
    assert_eq!(accept(&app, &other, &ids).await, json!({ "changes": [], "left": 0 }));
    app.post("/suggestions/dismiss")
        .acting_as(&other)
        .json(json!({ "ids": ids }))
        .await
        .assert_ok();
    assert_eq!(shown(&app, &user).await, ["Report", "Focus"]);

    let accepted = accept(&app, &user, &ids).await;

    assert_eq!(accepted["left"], 0);
    let placed = Task::find_or_fail(report.id).await?;
    assert_eq!(
        (placed.due_on, placed.start_minute, placed.duration_minutes),
        (Some(FRIDAY), Some(14 * 60), Some(60))
    );
    let changes = AiChange::query().order_by(AiChange::position.asc()).get().await?;
    assert_eq!(
        changes.iter().map(|c| (c.turn_id, c.action)).collect::<Vec<_>>(),
        [(Some(turn.id), ChangeAction::Edit), (Some(turn.id), ChangeAction::Add)]
    );
    let answered = suggestions_of(&user).await?;
    assert_eq!(
        answered.iter().map(|s| (s.state, s.change_id)).collect::<Vec<_>>(),
        changes
            .iter()
            .map(|c| (SuggestionState::Accepted, Some(c.id)))
            .collect::<Vec<_>>()
    );
    assert!(shown(&app, &user).await.is_empty());

    for change in &changes {
        app.post(format!("/agent/changes/{}/undo", change.id))
            .acting_as(&user)
            .await
            .assert_ok();
    }
    let back = Task::find_or_fail(report.id).await?;
    assert_eq!((back.due_on, back.start_minute), (None, None));
    let live = Task::query()
        .filter(Task::user_id.eq(user.id) & Task::deleted_at.is_null())
        .count()
        .await?;
    assert_eq!(live, 1, "the new block is gone");

    Ok(())
}

#[laravel::test]
async fn what_no_longer_fits_is_neither_shown_nor_accepted(app: Application) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    let mut timed_since = task_of(&user, "Timed since", None).await?;
    let mut finished_since = task_of(&user, "Finished since", None).await?;
    drafted(
        &app,
        &user,
        vec![
            block("Already past", "2027-03-26", "11:30"),
            placing(timed_since.id, "2027-03-27", "08:00"),
            placing(finished_since.id, "2027-03-27", "09:30"),
            block("Covered since", "2027-03-27", "11:00"),
            block("Still free", "2027-03-27", "13:00"),
        ],
    )
    .await?;
    let ids: Vec<Uuid> = suggestions_of(&user).await?.iter().map(|s| s.id).collect();

    app.travel_to(at("2027-03-26T11:00:00Z"));
    update!(timed_since {
        due_on: Some(FRIDAY),
        start_minute: Some(18 * 60),
        duration_minutes: Some(30),
    })
    .await?;
    update!(finished_since {
        status: TaskStatus::Done,
        done_at: Some(at(NOW)),
    })
    .await?;
    // 11:30 to 12:30 in Paris.
    event_of(&user, "2027-03-27T10:30:00Z", "2027-03-27T11:30:00Z").await?;

    assert_eq!(shown(&app, &user).await, ["Still free"]);
    let accepted = accept(&app, &user, &ids).await;

    assert_eq!(accepted["left"], 4);
    assert_eq!(accepted["changes"].as_array().map(Vec::len), Some(1));
    let kept = Task::find_or_fail(timed_since.id).await?;
    assert_eq!((kept.due_on, kept.start_minute), (Some(FRIDAY), Some(18 * 60)));
    assert_eq!(Task::find_or_fail(finished_since.id).await?.start_minute, None);
    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 3);

    Ok(())
}

#[laravel::test]
async fn drafting_again_replaces_the_open_ones_and_they_are_gone_after_their_day(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    let report = task_of(&user, "Report", None).await?;
    drafted(
        &app,
        &user,
        vec![
            block("Old", "2027-03-27", "09:00"),
            placing(report.id, "2027-03-27", "11:00"),
        ],
    )
    .await?;

    // The same task and time again, in two calls of one turn: the second adds to the first.
    drafted_with(
        &app,
        &user,
        vec![
            (
                "suggest_times",
                json!({ "times": [placing(report.id, "2027-03-27", "09:00")] }),
            ),
            (
                "suggest_times",
                json!({ "times": [block("New", "2027-03-27", "11:00")] }),
            ),
        ],
    )
    .await?;
    assert_eq!(shown(&app, &user).await, ["Report", "New"]);
    assert_eq!(suggestions_of(&user).await?.len(), 2);

    // Sunday in Paris while it is still Saturday in UTC.
    app.travel_to(at("2027-03-27T23:30:00Z"));
    assert!(shown(&app, &user).await.is_empty());

    Ok(())
}

#[laravel::test]
async fn times_are_suggested_only_in_the_turn_plan_my_week_started_and_it_changes_nothing(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;

    // What the provider is offered, which the AI fake does not show: its answer is refused, so no turn goes further.
    let offered = async |path: &str, body: Value| -> laravel::Result<(Vec<String>, String)> {
        let http = client::fake().with("api.anthropic.com/*", 401);
        let sent = app.post(path).acting_as(&user).json(body).await;
        ended(serde_json::from_value(
            sent.assert_created().json()["turn"]["id"].clone(),
        )?)
        .await?;
        let [(request, _)] = http.recorded().try_into().expect("one request");
        let body = request.data();
        let names = body["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .map(|tool| tool["name"].as_str().expect("a name").to_owned())
            .collect();

        Ok((names, body["system"].to_string()))
    };
    let (names, system) = offered("/week-draft", json!({ "weekStart": MONDAY })).await?;
    assert_eq!(names, ["get_schedule", "find_tasks", "suggest_times"]);
    assert!(
        system.contains("from Friday 2027-03-26 to Sunday 2027-03-28"),
        "{system}"
    );
    let (names, _) = offered("/agent/turns", json!({ "key": uuid7(), "message": "Plan my week" })).await?;
    assert!(
        names.contains(&"add_task".to_owned()) && !names.contains(&"suggest_times".to_owned()),
        "{names:?}"
    );

    // A call of a tool that was not offered still reaches it.
    let turn = drafted_with(&app, &user, vec![("add_task", json!({ "title": "Slipped in" }))]).await?;
    assert!(read_by_the_model(&turn).contains("Nothing is changed until the person accepts."));

    let ordinary = create!(AiTurn {
        chat_id: turn.chat_id,
        user_id: user.id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
    })
    .await?;
    let refused = tools::suggest_times(
        &PlannerAgent {
            user_id: user.id,
            turn_id: ordinary.id,
        },
        vec![serde_json::from_value(block("Focus", "2027-03-27", "09:00"))?],
    )
    .await
    .expect_err("not a draft");
    assert_eq!(refused.status().as_u16(), 422);
    assert_eq!(Task::query().count().await?, 0);
    assert_eq!(Suggestion::query().count().await?, 0);

    Ok(())
}

/// The shared test database runs a whole test on one connection, where two presses cannot overlap.
fn own_database() -> String {
    format!("facedive_drafts_{}", std::process::id())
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
            ("FACEDIVE_MODE", "self-host"),
        ])
        .with_env("DATABASE_URL", database_url(&own_database()))
        .create()
}

#[laravel::test(app = overlapping)]
async fn two_presses_of_accept_at_once_add_a_block_once(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        app.travel_to(at(NOW));
        let other_tab = databases.connect(ConnectionConfig::new(database_url(&own_database())))?;
        let user = person("ada@example.com").await?;
        drafted(&app, &user, vec![block("Focus", "2027-03-27", "09:00")]).await?;
        let ids: Vec<Uuid> = suggestions_of(&user).await?.iter().map(|s| s.id).collect();

        // Both presses are held on the person until each has arrived.
        let mut held = other_tab.begin().await?;
        held.query(AssertSqlSafe(format!(
            "SELECT id FROM users WHERE id = '{}' FOR UPDATE",
            user.id
        )))
        .statement()
        .await?;
        let release_once_both_wait = async {
            for _ in 0..500 {
                let waiting: Option<i64> = other_tab
                    .query(
                        "SELECT count(*) FROM pg_stat_activity
                         WHERE datname = current_database() AND wait_event_type = 'Lock'",
                    )
                    .scalar()
                    .await?;
                if waiting >= Some(2) {
                    break;
                }
                task::sleep(10.milliseconds()).await;
            }

            held.commit().await
        };
        let (first, second, released) = task::join!(
            accept(&app, &user, &ids),
            accept(&app, &user, &ids),
            release_once_both_wait
        );
        released?;

        let made = |answer: &Value| answer["changes"].as_array().map(Vec::len);
        let mut both = [made(&first), made(&second)];
        both.sort_unstable();
        assert_eq!(both, [Some(0), Some(1)]);
        assert_eq!(Task::query().count().await?, 1);

        laravel::Result::Ok(())
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    outcome
}
