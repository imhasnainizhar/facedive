//! What a person makes Facedive forget is not sent to a provider again, not even in an older message (BR-MEM-12).

mod common;

use app::agent::run;
use app::agent::tools::PlannerAgent;
use app::memory::learn::{self, Learned, Learner, Lesson, LessonAction};
use app::models::{AiChat, AiKey, AiTurn, Memory, MemoryKind, MemorySource, Provider, User};
use common::{chat_of, person};
use laravel::ai::Agent;
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, DatabaseManager};
use laravel::model::create;
use laravel::str::{Uuid, uuid7};
use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

async fn remembered(user: &User) -> laravel::Result<Memory> {
    create!(Memory {
        user: user,
        kind: MemoryKind::Preference,
        text: "Likes mornings",
        source: MemorySource::Chat,
    })
    .await
}

/// Someone with a key, a chat and a memory.
async fn planner_of(email: &str) -> laravel::Result<(User, AiChat, Memory)> {
    let user = person(email).await?;
    create!(AiKey {
        user: &user,
        provider: Provider::Anthropic,
        secret: "sk-ant-test",
        last_four: "test",
    })
    .await?;
    let (chat, memory) = (chat_of(&user).await?, remembered(&user).await?);

    Ok((user, chat, memory))
}

/// Sends a message, waits for the answer, and gives everything the provider got for it.
async fn say(app: &Application, user: &User, chat: &AiChat, message: &str) -> laravel::Result<String> {
    let fake = PlannerAgent::fake().reply("Fine.");
    let sent = app
        .post("/agent/turns")
        .acting_as(user)
        .json(json!({ "key": uuid7(), "chatId": chat.id, "message": message }))
        .await;
    answered(&sent).await?;

    Ok(format!("{:?}", fake.recorded()[0].messages))
}

async fn answered(sent: &TestResponse) -> laravel::Result<()> {
    let id: Uuid = serde_json::from_value(sent.assert_created().json()["turn"]["id"].clone())?;
    let mut watched = run::watch(&AiTurn::find_or_fail(id).await?);
    while watched.next().await?.is_some() {}

    Ok(())
}

#[laravel::test]
async fn what_the_person_takes_away_is_gone_from_their_older_messages_too(app: Application) -> laravel::Result<()> {
    let (eve, her_chat, _) = planner_of("eve@example.com").await?;
    say(&app, &eve, &her_chat, "Hello").await?;

    for way in ["delete", "edit", "delete all", "use off"] {
        let (user, chat, memory) = planner_of(&format!("{}@example.com", way.replace(' ', "-"))).await?;
        let path = format!("/memories/{}", memory.id);
        say(&app, &user, &chat, "Plan my Monday").await?;
        let before = say(&app, &user, &chat, "And Tuesday").await?;
        assert_eq!(before.matches("Likes mornings").count(), 2, "{before}");

        let done = match way {
            "delete" => app.delete(&path).acting_as(&user).await,
            "edit" => {
                app.patch(&path)
                    .acting_as(&user)
                    .json(json!({ "kind": "preference", "text": "Likes evenings" }))
                    .await
            }
            "delete all" => app.delete("/memories").acting_as(&user).await,
            _ => {
                app.patch("/settings/memory")
                    .acting_as(&user)
                    .json(json!({ "uses": false }))
                    .await
            }
        };
        done.assert_successful();

        let after = say(&app, &user, &chat, "And Wednesday").await?;
        assert!(!after.contains("Likes mornings"), "{way}: {after}");
        assert!(
            after.contains("Plan my Monday") && after.contains("Now: "),
            "{way}: {after}"
        );
        assert_eq!(after.contains("Likes evenings"), way == "edit", "{way}: {after}");
    }

    let hers = say(&app, &eve, &her_chat, "Still there?").await?;
    assert_eq!(hers.matches("Likes mornings").count(), 2, "{hers}");

    Ok(())
}

#[laravel::test]
async fn what_the_person_asks_the_agent_to_forget_is_gone_from_older_messages_too(
    app: Application,
) -> laravel::Result<()> {
    let (user, chat, _) = planner_of("ada@example.com").await?;
    say(&app, &user, &chat, "Forget that I like the start of the day").await?;
    let _fake = Learner::fake().reply(Learned {
        lessons: vec![Lesson {
            action: LessonAction::Remove,
            note: Some(1),
            message: 1,
            text: None,
            happened_on: None,
        }],
    });

    app.travel(6.minutes());
    learn::tick().await?;

    let after = say(&app, &user, &chat, "Plan my Monday").await?;
    assert!(!after.contains("Likes mornings"), "{after}");

    Ok(())
}

/// The shared test database runs a whole test on one connection, where nothing can overlap. This test gets a database
/// of its own.
fn own_database() -> String {
    format!("facedive_forgetting_{}", std::process::id())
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
async fn a_message_sent_while_a_memory_is_deleted_does_not_carry_it(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        let other_tab = databases.connect(ConnectionConfig::new(database_url(&own_database())))?;
        let (user, chat, memory) = planner_of("ada@example.com").await?;

        // The other tab's deletion is under way when the message arrives, and is committed once the message waits.
        let mut deletion = other_tab.begin().await?;
        for step in [
            format!("SELECT id FROM users WHERE id = '{}' FOR NO KEY UPDATE", user.id),
            format!("DELETE FROM memories WHERE id = '{}'", memory.id),
        ] {
            deletion.query(AssertSqlSafe(step)).statement().await?;
        }
        let commit_once_the_message_waits = async {
            for _ in 0..200 {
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
            deletion.commit().await
        };
        let (sent, committed) = task::join!(say(&app, &user, &chat, "Plan my Monday"), commit_once_the_message_waits);
        committed?;

        sent
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    let sent = outcome?;
    assert!(
        sent.contains("Plan my Monday") && !sent.contains("Likes mornings"),
        "{sent}"
    );

    Ok(())
}
