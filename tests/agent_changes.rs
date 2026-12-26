use app::agent::changes::{self, CHANGED_SINCE};
use app::agent::tools::{self, ItemRef, PlannerAgent};
use app::models::{AiChange, AiChat, AiTurn, ChangeState, Event, ItemKind, Provider, Task, TaskStatus, User};
use app::planner::events::{self, EditEvent};
use app::planner::tasks::{self, EditTask};
use laravel::ai::{Agent, Reply};
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, Connection, DatabaseManager};
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::Sometimes;

async fn agent_for(email: &str) -> laravel::Result<(User, PlannerAgent)> {
    let user = create!(User {
        name: "Ada",
        email,
        password: "a-long-password",
        timezone: "UTC"
    })
    .await?;
    let chat = create!(AiChat {
        user: &user,
        title: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        model_name: "Claude Sonnet 5.5",
    })
    .await?;
    let turn = create!(AiTurn {
        chat_id: chat.id,
        user_id: user.id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
    })
    .await?;

    Ok((
        user.clone(),
        PlannerAgent {
            user_id: user.id,
            turn_id: turn.id,
        },
    ))
}

fn id_of(result: &serde_json::Value) -> String {
    result["id"].as_str().expect("the result names the id").to_owned()
}

async fn add(agent: &PlannerAgent, title: &str) -> laravel::Result<String> {
    Ok(id_of(
        &tools::add_task(
            agent,
            title.into(),
            Some("2026-12-29".into()),
            Some("09:00".into()),
            None,
            None,
        )
        .await?,
    ))
}

async fn rename(agent: &PlannerAgent, id: &str, title: &str) -> laravel::Result<()> {
    tools::edit_task(agent, id.into(), Some(title.into()), None, None, None, None, None, None).await?;

    Ok(())
}

/// The person's own edit, as the calendar makes it.
async fn person_edits(user: &User, id: &str, input: EditTask) -> laravel::Result<()> {
    tasks::edit(user, id, &input).await?;

    Ok(())
}

fn only_tag(tag: app::models::Tag) -> EditTask {
    EditTask {
        title: Sometimes::Missing,
        status: Sometimes::Missing,
        due_on: Sometimes::Missing,
        start_minute: Sometimes::Missing,
        duration_minutes: Sometimes::Missing,
        tag: Sometimes::Present(Some(tag)),
    }
}

fn only_title(title: &str) -> EditTask {
    EditTask {
        title: Sometimes::Present(title.into()),
        tag: Sometimes::Missing,
        ..only_tag(app::models::Tag::Work)
    }
}

fn nothing() -> EditTask {
    EditTask {
        tag: Sometimes::Missing,
        ..only_tag(app::models::Tag::Work)
    }
}

async fn add_review(agent: &PlannerAgent) -> laravel::Result<String> {
    let day = "2026-12-29".to_owned();

    Ok(id_of(
        &tools::add_event(agent, "Review".into(), day, "10:00".into(), None, "11:00".into()).await?,
    ))
}

fn status_and_message(refused: laravel::Error) -> (u16, String) {
    (refused.status().as_u16(), refused.to_string())
}

async fn change_ids(agent: &PlannerAgent) -> laravel::Result<Vec<String>> {
    Ok(changes::for_turn(agent.turn_id)
        .await?
        .iter()
        .map(|change| change.id.to_string())
        .collect())
}

#[laravel::test]
async fn undo_after_a_later_edit_of_the_same_field_is_refused_and_changes_nothing(
    _app: Application,
) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    rename(&agent, &id, "Call the bank today").await?;
    let edit = change_ids(&agent).await?.remove(1);
    person_edits(&user, &id, only_title("Phone the bank")).await?;

    let refused = changes::undo(&user, &edit).await.expect_err("changed since");

    assert_eq!(
        (refused.status().as_u16(), refused.to_string()),
        (409, CHANGED_SINCE.to_owned())
    );
    assert_eq!(Task::find_live(&user, &id).await?.title, "Phone the bank");
    assert_eq!(
        AiChange::query()
            .filter(AiChange::state.eq(ChangeState::Undone))
            .count()
            .await?,
        0
    );

    Ok(())
}

#[laravel::test]
async fn undo_puts_back_exactly_the_fields_the_agent_touched(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    rename(&agent, &id, "Call the bank today").await?;
    let edit = change_ids(&agent).await?.remove(1);
    // The person changes a field the agent did not touch: the undo must neither refuse nor revert it.
    person_edits(&user, &id, only_tag(app::models::Tag::Health)).await?;

    let undone = changes::undo(&user, &edit).await?;

    assert_eq!(undone.state, ChangeState::Undone);
    let task = Task::find_live(&user, &id).await?;
    assert_eq!(
        (task.title.as_str(), task.tag),
        ("Call the bank", Some(app::models::Tag::Health))
    );

    // Twice is harmless.
    assert_eq!(changes::undo(&user, &edit).await?.state, ChangeState::Undone);

    Ok(())
}

#[laravel::test]
async fn undoing_an_add_deletes_the_item_only_while_it_is_unchanged(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let kept = add(&agent, "Kept").await?;
    let gone = add(&agent, "Gone").await?;
    let ids = change_ids(&agent).await?;
    person_edits(&user, &kept, only_tag(app::models::Tag::Work)).await?;

    assert_eq!(
        changes::undo(&user, &ids[0])
            .await
            .expect_err("edited since")
            .status()
            .as_u16(),
        409
    );
    let undone = changes::undo(&user, &ids[1]).await?;

    assert!(undone.item.is_none());
    assert!(Task::find_live(&user, &gone).await.is_err());
    assert!(Task::find_live(&user, &kept).await.is_ok());

    Ok(())
}

#[laravel::test]
async fn nothing_older_than_30_days_can_be_undone(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    let mut change = AiChange::query()
        .filter(AiChange::turn_id.eq(agent.turn_id))
        .first()
        .await?
        .expect("the add");
    update!(change {
        created_at: laravel::now().checked_sub(31.days())?.timestamp()
    })
    .await?;

    let refused = changes::undo(&user, &change.id.to_string()).await.expect_err("too old");

    assert_eq!(refused.status().as_u16(), 409);
    assert!(Task::find_live(&user, &id).await.is_ok());

    Ok(())
}

#[laravel::test]
async fn a_delete_needs_the_answer_and_answers_are_final(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    tools::ask_to_delete(
        &agent,
        vec![ItemRef {
            kind: ItemKind::Task,
            id: id.clone(),
        }],
    )
    .await?;
    let question = change_ids(&agent).await?.remove(1);

    assert!(Task::find_live(&user, &id).await.is_ok(), "asking deletes nothing");

    let deleted = changes::answer(&user, &question, true).await?;
    assert_eq!((deleted.state, deleted.item.is_none()), (ChangeState::Applied, true));
    assert!(Task::find_live(&user, &id).await.is_err());

    assert_eq!(
        changes::answer(&user, &question, true).await?.state,
        ChangeState::Applied
    );
    let opposite = changes::answer(&user, &question, false).await.expect_err("answered");
    assert_eq!(opposite.status().as_u16(), 409);

    let restored = changes::undo(&user, &question).await?;
    assert_eq!(restored.state, ChangeState::Undone);
    assert!(
        Task::find_live(&user, &id).await.is_ok(),
        "undo brings the deleted item back"
    );

    Ok(())
}

#[laravel::test]
async fn keeping_is_final_and_an_item_that_is_already_gone_counts_as_deleted(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let (first, second) = (add(&agent, "First").await?, add(&agent, "Second").await?);
    let refs = [first.clone(), second.clone()].map(|id| ItemRef {
        kind: ItemKind::Task,
        id,
    });
    tools::ask_to_delete(&agent, refs.to_vec()).await?;
    let ids = change_ids(&agent).await?;

    assert_eq!(changes::answer(&user, &ids[2], false).await?.state, ChangeState::Kept);
    assert_eq!(
        changes::answer(&user, &ids[2], true)
            .await
            .expect_err("answered")
            .status()
            .as_u16(),
        409
    );
    assert!(Task::find_live(&user, &first).await.is_ok());

    tasks::delete(&user, &second).await?;
    assert_eq!(changes::answer(&user, &ids[3], true).await?.state, ChangeState::Applied);

    Ok(())
}

#[laravel::test]
async fn another_persons_changes_read_as_not_found(_app: Application) -> laravel::Result<()> {
    let (_, agent) = agent_for("ada@example.com").await?;
    let (stranger, _) = agent_for("bob@example.com").await?;
    add(&agent, "Call the bank").await?;
    let change = change_ids(&agent).await?.remove(0);

    assert_eq!(
        changes::undo(&stranger, &change)
            .await
            .expect_err("not theirs")
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        changes::answer(&stranger, &change, true)
            .await
            .expect_err("not theirs")
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        changes::undo_all(&stranger, &agent.turn_id.to_string())
            .await
            .expect_err("not theirs")
            .status()
            .as_u16(),
        404
    );

    Ok(())
}

#[laravel::test]
async fn undo_all_goes_newest_first_and_counts_what_was_left(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let renamed = add(&agent, "Call the bank").await?;
    rename(&agent, &renamed, "Call the bank today").await?;
    let changed_by_person = add(&agent, "Pay rent").await?;
    person_edits(&user, &changed_by_person, only_title("Pay the rent")).await?;

    let all = changes::undo_all(&user, &agent.turn_id.to_string()).await?;

    // Oldest first would find the renamed task changed again and leave both of its changes.
    assert_eq!((all.changes.len(), all.left), (2, 1));
    assert!(
        Task::find_live(&user, &renamed).await.is_err(),
        "its edit was undone first, then its add"
    );
    assert_eq!(Task::find_live(&user, &changed_by_person).await?.title, "Pay the rent");
    assert_eq!(
        Task::find_live(&user, &changed_by_person).await?.status,
        TaskStatus::Todo
    );

    let again = changes::undo_all(&user, &agent.turn_id.to_string()).await?;
    assert_eq!((again.changes.len(), again.left), (0, 1), "already undone is not left");

    Ok(())
}

#[laravel::test]
async fn the_day_start_and_length_of_a_task_count_as_one_when_it_was_changed_since(
    _app: Application,
) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;

    // Undo alone would pass midnight.
    let moved = add(&agent, "Call the bank").await?;
    let start = Some("14:00".into());
    tools::edit_task(&agent, moved.clone(), None, None, start, None, None, None, None).await?;
    let to_nine = Some("09:00".into());
    tools::edit_task(&agent, moved.clone(), None, None, to_nine, None, None, None, None).await?;
    let longer = EditTask {
        duration_minutes: Sometimes::Present(Some(720)),
        ..nothing()
    };
    person_edits(&user, &moved, longer).await?;

    // Undo alone would take the person's own start time away with the day.
    let dated = id_of(&tools::add_task(&agent, "Someday".into(), None, None, None, None).await?);
    let day = Some("2026-12-30".into());
    tools::edit_task(&agent, dated.clone(), None, day, None, None, None, None, None).await?;
    let started = EditTask {
        start_minute: Sometimes::Present(Some(600)),
        ..nothing()
    };
    person_edits(&user, &dated, started).await?;

    let ids = change_ids(&agent).await?;
    for change in [&ids[2], &ids[4]] {
        let refused = changes::undo(&user, change).await.expect_err("changed since");
        assert_eq!(status_and_message(refused), (409, CHANGED_SINCE.to_owned()));
    }
    let moved = Task::find_live(&user, &moved).await?;
    assert_eq!((moved.start_minute, moved.duration_minutes), (Some(540), Some(720)));
    let dated = Task::find_live(&user, &dated).await?;
    assert_eq!(
        (dated.due_on, dated.start_minute),
        (Some(date(2026, 12, 30)), Some(600))
    );

    Ok(())
}

#[laravel::test]
async fn undo_all_leaves_an_event_whose_start_was_moved_since_and_goes_on(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let task = add(&agent, "Call the bank").await?;
    let event = add_review(&agent).await?;
    let noon = Some("12:00".into());
    tools::edit_event(&agent, event.clone(), None, None, None, None, noon).await?;
    // Undo would put the end before this start.
    let later = EditEvent {
        title: Sometimes::Missing,
        starts_at: Sometimes::Present("2026-12-29T11:30:00Z".parse()?),
        ends_at: Sometimes::Missing,
    };
    events::edit(&user, &event, &later).await?;

    let all = changes::undo_all(&user, &agent.turn_id.to_string()).await?;

    assert_eq!((all.changes.len(), all.left), (1, 2));
    assert!(
        Task::find_live(&user, &task).await.is_err(),
        "the older change was undone"
    );
    assert!(Event::find_live(&user, &event).await.is_ok());

    Ok(())
}

#[laravel::test]
async fn the_30_days_of_a_delete_start_when_the_person_pressed_delete(app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let mut questions = Vec::new();
    for title in ["Call the bank", "Pay rent"] {
        let kind = ItemKind::Task;
        let id = add(&agent, title).await?;
        tools::ask_to_delete(&agent, vec![ItemRef { kind, id }]).await?;
        questions.extend(change_ids(&agent).await?.pop());
    }

    app.travel(31.days());
    for question in &questions {
        assert!(changes::answer(&user, question, true).await?.undoable);
    }
    let undone = changes::undo(&user, &questions[0]).await?;
    assert_eq!((undone.state, undone.item.is_some()), (ChangeState::Undone, true));

    app.travel(31.days());
    let refused = changes::undo(&user, &questions[1]).await.expect_err("too old");
    assert_eq!(refused.status().as_u16(), 409);

    Ok(())
}

#[laravel::test]
async fn undoing_marked_open_again_puts_back_when_it_was_finished(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    let finished: Timestamp = "2026-12-01T08:00:00Z".parse()?;
    let mut task = Task::find_live(&user, &id).await?;
    update!(task {
        status: TaskStatus::Done,
        done_at: Some(finished),
    })
    .await?;
    tools::edit_task(&agent, id.clone(), None, None, None, None, None, Some(false), None).await?;

    changes::undo(&user, &change_ids(&agent).await?[1]).await?;

    let task = Task::find_live(&user, &id).await?;
    assert_eq!((task.status, task.done_at), (TaskStatus::Done, Some(finished)));

    Ok(())
}

/// The shared test database runs a whole test on one connection, where nothing can overlap. This test gets a database
/// of its own.
fn own_database() -> String {
    format!("facedive_changes_{}", std::process::id())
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

/// Runs `work` while the person's other tab has made `sql` but not committed it: `work` is held up at the row that
/// `sql` changed, and goes on once the tab commits.
async fn during<T>(other_tab: &Connection, sql: String, work: impl Future<Output = T>) -> laravel::Result<T> {
    let mut edit = other_tab.begin().await?;
    edit.query(AssertSqlSafe(sql)).statement().await?;

    let commit_once_work_waits = async {
        for _ in 0..500 {
            let waiting: Option<i64> = other_tab
                .query(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .scalar()
                .await?;
            if waiting > Some(0) {
                break;
            }
            task::sleep(10.milliseconds()).await;
        }
        // Time for a second call of the same step to get as far as it can.
        task::sleep(200.milliseconds()).await;

        edit.commit().await
    };

    let (done, committed) = task::join!(work, commit_once_work_waits);
    committed?;

    Ok(done)
}

#[laravel::test(app = overlapping)]
async fn what_the_person_does_at_the_same_moment_is_never_overwritten_and_no_change_is_lost(
    app: Application,
) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        let other_tab = databases.connect(ConnectionConfig::new(database_url(&own_database())))?;
        let (user, agent) = agent_for("ada@example.com").await?;

        let task = add(&agent, "Call the bank").await?;
        rename(&agent, &task, "Call the bank today").await?;
        let renaming = change_ids(&agent).await?.remove(1);
        let undo = during(
            &other_tab,
            format!("UPDATE tasks SET title = 'Phone the bank' WHERE id = '{task}'"),
            changes::undo(&user, &renaming),
        )
        .await?
        .map_err(status_and_message)
        .map(|change| change.state);
        let title = Task::find_live(&user, &task).await?.title;

        let event = add_review(&agent).await?;
        during(
            &other_tab,
            format!(
                "UPDATE events SET starts_at = '2026-12-29T14:00:00Z', ends_at = '2026-12-29T15:00:00Z'
                 WHERE id = '{event}'"
            ),
            tools::edit_event(&agent, event.clone(), Some("Big review".into()), None, None, None, None),
        )
        .await??;
        let event = Event::find_live(&user, &event).await?;

        // One step that moves a task and adds another. The turn is held, so both get as far as they can first.
        let _fake = PlannerAgent::fake().script([
            Reply::calls(vec![
                ("edit_task".into(), json!({ "id": task, "start": "15:00" })),
                ("add_task".into(), json!({ "title": "Buy milk" })),
            ]),
            Reply::text("Done."),
        ]);
        let before = change_ids(&agent).await?.len();
        let same_agent = PlannerAgent { ..agent };
        during(
            &other_tab,
            format!("UPDATE ai_turns SET activity = activity WHERE id = '{}'", agent.turn_id),
            same_agent
                .prompt("Move the bank call to 3 and add a task to buy milk")
                .into_future(),
        )
        .await??;
        let made = change_ids(&agent).await?.len() - before;

        Ok::<_, laravel::Error>((undo, title, event, made))
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    let (undo, title, event, made) = outcome?;
    assert_eq!(
        (undo, title.as_str()),
        (Err((409, CHANGED_SINCE.to_owned())), "Phone the bank"),
        "undo compares with what the other tab saved"
    );
    assert_eq!(
        (event.title.as_str(), event.starts_at),
        ("Big review", "2026-12-29T14:00:00Z".parse::<Timestamp>()?),
        "renaming an event does not put its old time back"
    );
    assert_eq!(made, 2, "both changes of the step were made");

    Ok(())
}
