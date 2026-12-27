//! "Plan my week": what the agent may suggest, and what the person's answer does with it (BR-MEM-17 to 21).

mod common;

use app::agent::run;
use app::agent::tools::{self, PlannerAgent};
use app::memory::learn::{self, Learned, Learner};
use app::models::{
    AiChange, AiKey, AiTurn, ChangeAction, Event, EventSource, Provider, Suggestion, SuggestionState, Task, TaskStatus,
    TurnStatus, User,
};
use common::in_own_database;
use laravel::ai::{Agent, Reply};
use laravel::db::{self, AssertSqlSafe, Connection};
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

    // The task and both times are in the first draft, which no longer counts; of two calls in one turn, the second adds
    // to the first.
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

#[laravel::test]
async fn trying_a_failed_draft_again_drafts_again(app: Application) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    let http = client::fake().with("api.anthropic.com/*", 401);
    let sent = app
        .post("/week-draft")
        .acting_as(&user)
        .json(json!({ "weekStart": MONDAY }))
        .await;
    let turn = ended(serde_json::from_value(
        sent.assert_created().json()["turn"]["id"].clone(),
    )?)
    .await?;
    assert_eq!(turn.status, TurnStatus::Failed);
    drop(http);

    let chat = app.get(format!("/agent/chats/{}", turn.chat_id)).acting_as(&user).await;
    let failed = &chat.assert_ok().json()["turns"][0];
    assert_eq!(failed["draftWeek"], "2027-03-26");

    // Saturday: the week the draft was for is planned from the day it is now.
    app.travel_to(at("2027-03-27T10:00:00Z"));
    let _fake = PlannerAgent::fake().script([Reply::text("Have a look.")]);
    app.post("/week-draft")
        .acting_as(&user)
        .json(json!({ "weekStart": failed["draftWeek"] }))
        .await
        .assert_created()
        .assert_json_path("turn.draftWeek", "2027-03-27");

    Ok(())
}

#[laravel::test]
async fn a_draft_that_suggests_nothing_takes_the_earlier_suggestions_away_once_it_is_done(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    drafted(&app, &user, vec![block("Old", "2027-03-27", "09:00")]).await?;
    let old: Vec<Uuid> = suggestions_of(&user).await?.iter().map(|s| s.id).collect();

    app.travel_to(at("2027-03-26T10:05:00Z"));
    let failing = client::fake().with("api.anthropic.com/*", 401);
    let sent = app
        .post("/week-draft")
        .acting_as(&user)
        .json(json!({ "weekStart": MONDAY }))
        .await;
    ended(serde_json::from_value(
        sent.assert_created().json()["turn"]["id"].clone(),
    )?)
    .await?;
    drop(failing);
    assert_eq!(shown(&app, &user).await, ["Old"], "a failed draft replaces nothing");

    app.travel_to(at("2027-03-26T10:10:00Z"));
    let empty = drafted_with(&app, &user, vec![]).await?;

    assert!(shown(&app, &user).await.is_empty());
    assert_eq!(accept(&app, &user, &old).await, json!({ "changes": [], "left": 0 }));

    app.delete(format!("/agent/chats/{}", empty.chat_id))
        .acting_as(&user)
        .await
        .assert_successful();
    assert!(
        shown(&app, &user).await.is_empty(),
        "they do not return without the draft that replaced them"
    );

    Ok(())
}

#[laravel::test]
async fn a_task_with_a_day_stays_on_it_unless_that_day_has_passed(app: Application) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    let on = async |title: &'static str, day: Date| {
        create!(Task {
            user: &user,
            title,
            status: TaskStatus::Todo,
            due_on: Some(day),
        })
        .await
    };
    let today = on("Today", FRIDAY).await?;
    let mut saturday = on("Saturday", SATURDAY).await?;
    let overdue = on("Overdue", date(2027, 3, 24)).await?;

    let turn = drafted(
        &app,
        &user,
        vec![
            placing(today.id, "2027-03-27", "09:00"),
            placing(saturday.id, "2027-03-27", "11:00"),
            placing(overdue.id, "2027-03-27", "13:00"),
        ],
    )
    .await?;

    assert_eq!(shown(&app, &user).await, ["Saturday", "Overdue"]);
    let read = read_by_the_model(&turn);
    assert!(read.contains("The person planned that task for 2027-03-26."), "{read}");

    // The person moves it to Sunday after the draft.
    update!(saturday {
        due_on: Some(date(2027, 3, 28)),
    })
    .await?;
    assert_eq!(shown(&app, &user).await, ["Overdue"]);

    Ok(())
}

#[laravel::test]
async fn a_draft_costs_no_learning_request(app: Application) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    drafted(&app, &user, vec![block("Focus", "2027-03-27", "09:00")]).await?;

    let learning = Learner::fake().reply(Learned::default());
    app.travel_to(at("2027-03-26T10:10:00Z"));
    learn::tick().await?;

    learning.assert_not_prompted();

    Ok(())
}

#[laravel::test]
async fn a_suggestion_cannot_name_a_turn_or_a_task_of_someone_else(app: Application) -> laravel::Result<()> {
    app.travel_to(at(NOW));
    let user = person("ada@example.com").await?;
    let other = person("bob@example.com").await?;
    let turn = drafted(&app, &user, vec![]).await?;
    let theirs = task_of(&other, "Their task", None).await?;

    for (owner, task_id, constraint) in [
        (&other, None, "suggestions_turn_of_same_user"),
        (&user, Some(theirs.id), "suggestions_task_of_same_user"),
    ] {
        let refused = db::transaction(async |_| {
            create!(Suggestion {
                user: owner,
                turn_id: turn.id,
                task_id,
                title: "Focus",
                due_on: SATURDAY,
                start_minute: 600,
                duration_minutes: 60,
                why: "why",
            })
            .await
        })
        .await
        .expect_err(constraint)
        .to_string();
        assert!(refused.contains(constraint), "{refused}");
    }

    Ok(())
}

fn with_two_presses() -> Application {
    common::overlapping("week_draft_presses")
}

fn with_an_edit() -> Application {
    common::overlapping("week_draft_edit")
}

async fn until_waiting(other_tab: &Connection, requests: i64) -> laravel::Result<()> {
    for _ in 0..500 {
        let waiting: Option<i64> = other_tab
            .query(
                "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'",
            )
            .scalar()
            .await?;
        if waiting >= Some(requests) {
            break;
        }
        task::sleep(10.milliseconds()).await;
    }

    Ok(())
}

#[laravel::test(app = with_two_presses)]
async fn two_presses_of_accept_at_once_add_a_block_once(app: Application) -> laravel::Result<()> {
    let (first, second, tasks) = in_own_database(&app, "week_draft_presses", async || {
        app.travel_to(at(NOW));
        let other_tab = db::default_connection()?;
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
            until_waiting(&other_tab, 2).await?;
            held.commit().await
        };
        let (first, second, released) = task::join!(
            accept(&app, &user, &ids),
            accept(&app, &user, &ids),
            release_once_both_wait
        );
        released?;

        Ok((first, second, Task::query().count().await?))
    })
    .await?;

    let made = |answer: &Value| answer["changes"].as_array().map(Vec::len);
    let mut both = [made(&first), made(&second)];
    both.sort_unstable();
    assert_eq!(both, [Some(0), Some(1)]);
    assert_eq!(tasks, 1);

    Ok(())
}

#[laravel::test(app = with_an_edit)]
async fn accepting_waits_for_an_edit_of_the_same_task_instead_of_deadlocking(app: Application) -> laravel::Result<()> {
    let (accepted, edited) = in_own_database(&app, "week_draft_edit", async || {
        app.travel_to(at(NOW));
        let other_tab = db::default_connection()?;
        let user = person("ada@example.com").await?;
        let report = task_of(&user, "Report", None).await?;
        // The new block comes first: making it is what takes the person against every insert.
        drafted(
            &app,
            &user,
            vec![
                block("Focus", "2027-03-27", "09:00"),
                placing(report.id, "2027-03-27", "11:00"),
            ],
        )
        .await?;
        let ids: Vec<Uuid> = suggestions_of(&user).await?.iter().map(|s| s.id).collect();

        // As the agent's edit_task: it holds the task, then adds a row that refers to the person.
        let mut edit = other_tab.begin().await?;
        edit.query(AssertSqlSafe(format!(
            "SELECT id FROM tasks WHERE id = '{}' FOR UPDATE",
            report.id
        )))
        .statement()
        .await?;
        let record_once_accept_waits = async {
            until_waiting(&other_tab, 1).await?;
            edit.query(AssertSqlSafe(format!(
                "INSERT INTO online_hours (user_id, day, hours) VALUES ('{}', '2027-03-26', 1)",
                user.id
            )))
            .statement()
            .await?;
            edit.commit().await
        };

        let press = app
            .post("/suggestions/accept")
            .acting_as(&user)
            .json(json!({ "ids": ids }))
            .into_future();
        Ok(task::join!(press, record_once_accept_waits))
    })
    .await?;

    edited?;
    assert_eq!(accepted.assert_ok().json()["changes"].as_array().map(Vec::len), Some(2));

    Ok(())
}
