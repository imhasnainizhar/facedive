//! What a person makes Facedive forget is not sent to a provider again, not even in an older message (BR-MEM-12).

mod common;

use app::agent::run;
use app::agent::tools::PlannerAgent;
use app::memory::learn::{self, Learned, Learner, Lesson, LessonAction};
use app::models::{AiChat, AiKey, AiTurn, Memory, MemoryKind, MemorySource, Provider, User};
use common::{chat_of, person};
use laravel::ai::Agent;
use laravel::db::{self, AssertSqlSafe, Connection, DatabaseManager};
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

/// Gives back what the provider got, not what it answered.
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

async fn until_someone_waits(other_tab: &Connection) -> laravel::Result<()> {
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

    Ok(())
}

fn overlapping() -> Application {
    common::overlapping("forgetting")
}

#[laravel::test(app = overlapping)]
async fn a_message_sent_while_everything_is_deleted_carries_none_of_it(app: Application) -> laravel::Result<()> {
    let sent = common::in_own_database(&app, "forgetting", async || {
        let database = &laravel::config().database;
        let other_tab = app
            .resolve::<DatabaseManager>()
            .await
            .connect(database.connections[&database.default].clone())?;
        let (user, chat, memory) = planner_of("ada@example.com").await?;
        let user_id = user.id;
        db::query!(
            "INSERT INTO online_hours (user_id, day, hours)
             SELECT {user_id}, current_date - ago, 256 FROM generate_series(14, 20) AS ago"
        )
        .insert()
        .await?;

        // The other tab's deletion is under way when the message arrives, and is committed once the message waits.
        let mut deletion = other_tab.begin().await?;
        for step in [
            format!("SELECT id FROM users WHERE id = '{}' FOR NO KEY UPDATE", user.id),
            format!("DELETE FROM memories WHERE id = '{}'", memory.id),
            format!("DELETE FROM online_hours WHERE user_id = '{}'", user.id),
        ] {
            deletion.query(AssertSqlSafe(step)).statement().await?;
        }
        let commit_once_the_message_waits = async {
            until_someone_waits(&other_tab).await?;
            deletion.commit().await
        };
        let (sent, committed) = task::join!(say(&app, &user, &chat, "Plan my Monday"), commit_once_the_message_waits);
        committed?;

        sent
    })
    .await?;
    assert!(
        sent.contains("Plan my Monday") && !sent.contains("Likes mornings") && !sent.contains("Usually here"),
        "{sent}"
    );

    Ok(())
}

#[laravel::test]
async fn a_memory_that_made_room_is_gone_from_older_messages_too(app: Application) -> laravel::Result<()> {
    let (user, chat, _) = planner_of("ada@example.com").await?;
    create!(Memory {
        user: &user,
        kind: MemoryKind::Episode,
        text: "Launched the site",
        happened_on: Some(laravel::now().date()),
        source: MemorySource::Chat,
    })
    .await?;
    let user_id = user.id;
    db::query!(
        "INSERT INTO memories (id, user_id, kind, text, source)
         SELECT gen_random_uuid(), {user_id}, 'preference', 'P' || place, 'chat'
         FROM generate_series(1, 198) AS place"
    )
    .insert()
    .await?;
    let before = say(&app, &user, &chat, "Plan my Monday").await?;
    assert!(before.contains("Launched the site"), "{before}");

    app.post("/memories")
        .acting_as(&user)
        .json(json!({ "key": uuid7(), "kind": "preference", "text": "Likes tea" }))
        .await
        .assert_created();

    let after = say(&app, &user, &chat, "And Tuesday").await?;
    assert!(!after.contains("Launched the site"), "{after}");

    Ok(())
}

fn with_two_servers() -> Application {
    common::overlapping("two_servers")
}

/// Reading both at once, "forget that I like mornings" would be answered before that memory is there to remove.
#[laravel::test(app = with_two_servers)]
async fn two_servers_do_not_read_two_chats_of_one_person_at_once(app: Application) -> laravel::Result<()> {
    let requests = common::in_own_database(&app, "two_servers", async || {
        let database = &laravel::config().database;
        let other_server = app
            .resolve::<DatabaseManager>()
            .await
            .connect(database.connections[&database.default].clone())?;
        let (user, first, _) = planner_of("ada@example.com").await?;
        let second = chat_of(&user).await?;
        for chat in [&first, &second] {
            say(&app, &user, chat, "I like mornings").await?;
        }
        app.travel(6.minutes());

        let mut lease = other_server.begin().await?;
        for step in [
            format!("SELECT id FROM users WHERE id = '{}' FOR NO KEY UPDATE", user.id),
            format!(
                "UPDATE ai_chats SET learning_until = now() + interval '1 hour' WHERE id = '{}'",
                first.id
            ),
        ] {
            lease.query(AssertSqlSafe(step)).statement().await?;
        }
        let commit_once_this_server_waits = async {
            until_someone_waits(&other_server).await?;
            lease.commit().await
        };
        let fake = Learner::fake().reply(Learned { lessons: vec![] });
        let (read, committed) = task::join!(learn::tick(), commit_once_this_server_waits);
        read?;
        committed?;

        Ok(fake.recorded().len())
    })
    .await?;

    assert_eq!(requests, 0);

    Ok(())
}
