//! What a chat may teach Facedive, and what it never may (BR-MEM-06 to 14).

mod common;

use app::agent::{prompt, run};
use app::memory::learn::{self, Learned, Learner, Lesson, LessonAction};
use app::models::{AiChat, AiKey, AiTurn, Memory, MemoryKind, MemorySource, Provider, StoredPart, TurnStatus, User};
use common::{chat_of, person};
use laravel::ai::{Agent, Reply};
use laravel::db;
use laravel::http::client;
use laravel::model::create;
use laravel::str::uuid7;
use laravel::task;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;

const ANTHROPIC: &str = "api.anthropic.com/*";

fn monday_at_nine() -> Timestamp {
    "2027-01-04T09:00:00Z".parse().expect("a timestamp")
}

/// Someone with a key, whose clock is ten hours ahead of UTC.
async fn learner(app: &Application) -> laravel::Result<(User, AiChat)> {
    learner_called(app, "ada@example.com").await
}

async fn learner_called(app: &Application, email: &str) -> laravel::Result<(User, AiChat)> {
    app.travel_to(monday_at_nine());
    let mut user = person(email).await?;
    laravel::model::update!(user {
        timezone: "Australia/Brisbane"
    })
    .await?;
    create!(AiKey {
        user: &user,
        provider: Provider::Anthropic,
        secret: "sk-ant-test",
        last_four: "test",
    })
    .await?;
    let chat = chat_of(&user).await?;

    Ok((user, chat))
}

async fn says(chat: &AiChat, message: &str) -> laravel::Result<AiTurn> {
    create!(AiTurn {
        chat_id: chat.id,
        user_id: chat.user_id,
        idempotency_key: uuid7(),
        message,
        status: TurnStatus::Done,
        messages: json!([]),
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        finished_at: Some(laravel::now().timestamp()),
    })
    .await
}

fn add(text: &str) -> Lesson {
    Lesson {
        action: LessonAction::Add,
        note: None,
        message: 1,
        text: Some(text.into()),
        happened_on: None,
    }
}

fn learned(lessons: impl Into<Vec<Lesson>>) -> Learned {
    Learned {
        lessons: lessons.into(),
    }
}

async fn a_memory(user: &User, text: &str, source: MemorySource) -> laravel::Result<Memory> {
    create!(Memory {
        user: user,
        kind: MemoryKind::Preference,
        text,
        source,
    })
    .await
}

async fn texts(user: &User) -> laravel::Result<Vec<String>> {
    let memories = Memory::query()
        .filter(Memory::user_id.eq(user.id))
        .order_by(Memory::text.asc())
        .get()
        .await?;

    Ok(memories.into_iter().map(|memory| memory.text).collect())
}

#[laravel::test]
async fn only_what_the_person_wrote_is_read(app: Application) -> laravel::Result<()> {
    let (_user, chat) = learner(&app).await?;
    create!(AiTurn {
        chat_id: chat.id,
        user_id: chat.user_id,
        idempotency_key: uuid7(),
        message: "What is planned today?",
        context: "The person undid your adding of the task \"PLANTED in a title\"",
        status: TurnStatus::Done,
        parts: vec![StoredPart::Text {
            text: "PLANTED in an answer".into()
        }],
        messages: json!([{ "role": "tool", "content": "PLANTED in a result" }]),
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        finished_at: Some(laravel::now().timestamp()),
    })
    .await?;
    let fake = Learner::fake().reply(Learned::default());

    app.travel(6.minutes());
    learn::tick().await?;

    let asked = &fake.recorded()[0];
    assert!(asked.text.contains("What is planned today?"), "{}", asked.text);
    assert!(asked.text.contains("Monday 4 January 2027, 19:00"), "{}", asked.text);
    let everything = format!("{asked:?}");
    assert!(!everything.contains("PLANTED"), "{everything}");

    Ok(())
}

#[laravel::test]
async fn secrets_are_refused_whatever_the_model_says(app: Application) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;

    for (secret, ordinary) in [
        (
            "Uses the key sk-ant-api03-Ab12Cd34Ef56",
            "Plans work from 09:00-12:30 and 13:30-18:00",
        ),
        ("Pays with 4242 4242 4242 4242", "Launch is on 2027-01-14 at noon"),
        (
            "Pays with 4242-4242-4242-4242",
            "Works for back-to-back-meetings-in-a-row",
        ),
        ("Has the number 123-45-6789", "Runs 10 km on Tuesdays"),
        ("The Wi-Fi password is swordfish", "Likes deep work before noon"),
    ] {
        says(&chat, "Remember this").await?;
        let _fake = Learner::fake().reply(learned([add(secret), add(ordinary)]));
        app.travel(6.minutes());
        learn::tick().await?;

        let kept = texts(&user).await?;
        assert!(!kept.contains(&secret.to_owned()), "{secret}");
        assert!(kept.contains(&ordinary.to_owned()), "{ordinary}");
    }

    Ok(())
}

#[laravel::test]
async fn a_deleted_memory_does_not_come_back(app: Application) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;
    let forgotten = a_memory(&user, "Likes mornings", MemorySource::Chat).await?;
    says(&chat, "I like mornings").await?;
    app.travel(6.minutes());
    // As the learning pass found it, before the person deletes the memory.
    let being_read = AiChat::find_or_fail(chat.id).await?;
    let fake = Learner::fake().reply_with(|_| learned([add("Likes mornings")]));

    app.delete(format!("/memories/{}", forgotten.id))
        .acting_as(&user)
        .await
        .assert_no_content();
    learn::learn(being_read).await?;
    fake.assert_prompted_times(1);
    learn::tick().await?;

    fake.assert_prompted_times(1);
    assert_eq!(texts(&user).await?, Vec::<String>::new());
    assert_eq!(
        AiChat::find_or_fail(chat.id).await?.updated_at,
        chat.updated_at,
        "the list of chats keeps its order"
    );

    // What is said later is learned.
    app.travel(1.second());
    says(&chat, "I like mornings after all").await?;
    app.travel(6.minutes());
    learn::tick().await?;
    assert_eq!(texts(&user).await?, ["Likes mornings"]);

    Ok(())
}

#[laravel::test]
async fn nothing_said_while_learning_is_off_is_learned(app: Application) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;
    let fake = Learner::fake().reply(learned([add("Likes mornings")]));
    let switch = async |learns: bool| {
        app.patch("/settings/memory")
            .acting_as(&user)
            .json(json!({ "learns": learns }))
            .await
            .assert_ok();
    };

    switch(false).await;
    app.travel(1.second());
    says(&chat, "I like mornings").await?;
    app.travel(6.minutes());
    learn::tick().await?;
    switch(true).await;
    learn::tick().await?;

    fake.assert_not_prompted();

    Ok(())
}

#[laravel::test]
async fn learning_changes_what_it_learned_and_never_what_the_person_wrote(app: Application) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;
    a_memory(&user, "Likes mornings", MemorySource::Chat).await?;
    app.travel(1.minute());
    a_memory(&user, "Never works on Fridays", MemorySource::Person).await?;
    says(&chat, "I like evenings now, and Fridays are fine").await?;
    let on = |action, note, text: Option<&str>| Lesson {
        action,
        note: Some(note),
        message: 1,
        text: text.map(str::to_owned),
        happened_on: None,
    };
    let _fake = Learner::fake().reply(learned([
        on(LessonAction::Change, 1, Some("Likes evenings")),
        on(LessonAction::Change, 2, Some("Works on Fridays")),
        on(LessonAction::Remove, 2, None),
        on(LessonAction::Change, 9, Some("About a note that is not there")),
    ]));

    app.travel(6.minutes());
    learn::tick().await?;

    assert_eq!(texts(&user).await?, ["Likes evenings", "Never works on Fridays"]);

    Ok(())
}

#[laravel::test]
async fn a_quiet_chat_costs_one_request(app: Application) -> laravel::Result<()> {
    let (_user, chat) = learner(&app).await?;
    let fake = Learner::fake().reply(Learned::default());
    says(&chat, "I like mornings").await?;

    app.travel(4.minutes());
    learn::tick().await?;
    fake.assert_not_prompted();

    app.travel(2.minutes());
    let (one, other) = task::join!(learn::tick(), learn::tick());
    one?;
    other?;
    app.travel(10.minutes());
    learn::tick().await?;
    fake.assert_prompted_times(1);
    drop(fake);

    // An answer nobody can read is a failed request, and is not asked for again.
    let fake = Learner::fake().script([Reply::text("no json"), Reply::text("no json")]);
    says(&chat, "I like evenings").await?;
    app.travel(6.minutes());
    learn::tick().await?;
    app.travel(10.minutes());
    learn::tick().await?;
    fake.assert_prompted_times(1);

    Ok(())
}

#[laravel::test]
async fn learning_makes_room_only_among_the_episodes_it_learned(app: Application) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;
    for place in 0..198 {
        a_memory(&user, &format!("Preference {place}"), MemorySource::Chat).await?;
    }
    for (text, day, source) in [
        ("The person's own, longest ago", date(2020, 1, 1), MemorySource::Person),
        ("Learned", date(2026, 1, 1), MemorySource::Chat),
    ] {
        create!(Memory {
            user: &user,
            kind: MemoryKind::Episode,
            text,
            happened_on: Some(day),
            source,
        })
        .await?;
    }
    says(&chat, "I like mornings and tea").await?;
    let _fake = Learner::fake().reply(learned([add("Likes mornings"), add("Likes tea")]));

    app.travel(6.minutes());
    learn::tick().await?;

    let kept = texts(&user).await?;
    assert_eq!(kept.len(), 200);
    assert!(kept.contains(&"Likes mornings".into()) && !kept.contains(&"Learned".into()));
    assert!(kept.contains(&"The person's own, longest ago".into()) && !kept.contains(&"Likes tea".into()));

    Ok(())
}

#[laravel::test]
async fn the_chat_shows_what_was_remembered_and_replays_as_before(app: Application) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;
    let told = says(&chat, "The launch moved to 14 January").await?;
    says(&chat, "Thanks").await?;
    let next = says(&chat, "And now?").await?;
    let replayed = serde_json::to_value(prompt::history(&next).await?)?;
    let _fake = Learner::fake().reply(learned([Lesson {
        happened_on: Some("2027-01-14".into()),
        ..add("Launch moved to 14 January")
    }]));

    app.travel(6.minutes());
    learn::tick().await?;

    let memory = Memory::query().first().await?.expect("a memory");
    assert_eq!((memory.kind, memory.turn_id), (MemoryKind::Episode, Some(told.id)));
    let shown = async || -> laravel::Result<_> {
        let turn = AiTurn::find_or_fail(told.id).await?;
        Ok(serde_json::to_value(run::shown(&turn).await?)?["parts"].clone())
    };
    let line = |text: &str, forgotten: bool| json!([{ "kind": "memory", "memory": { "id": memory.id, "text": text, "forgotten": forgotten } }]);
    assert_eq!(shown().await?, line("Launch moved to 14 January", false));
    assert_eq!(serde_json::to_value(prompt::history(&next).await?)?, replayed);

    app.delete("/memories").acting_as(&user).await.assert_no_content();
    assert_eq!(shown().await?, line("", true));

    Ok(())
}

#[laravel::test]
async fn with_their_use_off_no_memory_goes_to_the_learning_request(app: Application) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;
    a_memory(&user, "Likes mornings", MemorySource::Chat).await?;
    app.patch("/settings/memory")
        .acting_as(&user)
        .json(json!({ "uses": false }))
        .await
        .assert_ok();
    says(&chat, "I like the start of the day, and tea").await?;
    let fake = Learner::fake().reply(learned([
        Lesson {
            action: LessonAction::Remove,
            note: Some(1),
            ..add("")
        },
        add("likes mornings"),
        add("Likes tea"),
    ]));

    app.travel(6.minutes());
    learn::tick().await?;

    let asked = format!("{:?}", fake.recorded()[0]);
    assert!(!asked.contains("Likes mornings"), "{asked}");
    assert_eq!(texts(&user).await?, ["Likes mornings", "Likes tea"]);

    Ok(())
}

#[laravel::test]
async fn a_chat_read_late_does_not_bring_back_what_was_removed_since(app: Application) -> laravel::Result<()> {
    let (user, busy_chat) = learner(&app).await?;
    let other_chat = chat_of(&user).await?;
    a_memory(&user, "Likes mornings", MemorySource::Chat).await?;
    let _fake = Learner::fake().reply_with(|asked| {
        if asked.text.contains("Forget that") {
            learned([Lesson {
                action: LessonAction::Remove,
                note: Some(1),
                ..add("")
            }])
        } else if asked.text.contains("I like mornings") {
            learned([add("Likes mornings")])
        } else {
            Learned::default()
        }
    });

    says(&busy_chat, "I like mornings").await?;
    app.travel(10.minutes());
    says(&other_chat, "Forget that I like the start of the day").await?;
    app.travel(1.minute());
    says(&busy_chat, "Thanks").await?;
    app.travel(270.seconds());
    learn::tick().await?;
    assert_eq!(texts(&user).await?, Vec::<String>::new());
    app.travel(1.minute());
    learn::tick().await?;

    assert_eq!(texts(&user).await?, Vec::<String>::new());

    Ok(())
}

#[laravel::test]
async fn of_two_chats_the_later_words_count_whichever_is_read_last(app: Application) -> laravel::Result<()> {
    for (said_after, kept) in [(0, "Likes evenings"), (12, "Likes mornings")] {
        let (user, busy_chat) = learner_called(&app, &format!("{said_after}@example.com")).await?;
        let other_chat = chat_of(&user).await?;
        a_memory(&user, "Likes afternoons", MemorySource::Chat).await?;
        let change = |text| Lesson {
            action: LessonAction::Change,
            note: Some(1),
            ..add(text)
        };
        let _fake = Learner::fake().reply_with(move |asked| {
            if asked.text.contains("I like evenings") {
                learned([change("Likes evenings")])
            } else {
                learned([change("Likes mornings")])
            }
        });

        // The other chat speaks after 10 minutes and is read first.
        app.travel_to(monday_at_nine() + said_after.minutes());
        says(&busy_chat, "I like mornings").await?;
        app.travel_to(monday_at_nine() + 10.minutes());
        says(&other_chat, "I like evenings").await?;
        app.travel_to(monday_at_nine() + 14.minutes());
        says(&busy_chat, "Thanks").await?;
        app.travel_to(monday_at_nine() + 16.minutes());
        learn::tick().await?;
        assert_eq!(texts(&user).await?, ["Likes evenings"]);
        app.travel_to(monday_at_nine() + 20.minutes());
        learn::tick().await?;

        assert_eq!(texts(&user).await?, [kept]);
    }

    Ok(())
}

#[laravel::test]
async fn a_request_that_a_limit_or_an_outage_stopped_is_sent_twice_more(app: Application) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;

    for (status, requests) in [(429, 3), (529, 3), (400, 1), (401, 1)] {
        let http = client::fake().with(ANTHROPIC, status);
        app.travel(1.second());
        says(&chat, "I like mornings").await?;
        app.travel(6.minutes());
        learn::tick().await?;
        app.travel(9.minutes());
        learn::tick().await?;
        http.assert_sent_count(1);
        for _ in 0..4 {
            app.travel(2.minutes());
            learn::tick().await?;
            app.travel(9.minutes());
        }
        http.assert_sent_count(requests);
    }

    // The next message is read as if nothing had failed.
    says(&chat, "I like evenings").await?;
    let _fake = Learner::fake().reply(learned([add("Likes evenings")]));
    app.travel(6.minutes());
    learn::tick().await?;
    assert_eq!(texts(&user).await?, ["Likes evenings"]);

    Ok(())
}

#[laravel::test]
async fn a_message_that_counts_as_read_costs_no_request_and_the_next_one_is_read(
    app: Application,
) -> laravel::Result<()> {
    let (_user, chat) = learner(&app).await?;
    let fake = Learner::fake().reply(Learned::default());
    let drafted = says(&chat, "Plan my week").await?;
    learn::count_as_read(&drafted).await?;

    app.travel(6.minutes());
    learn::tick().await?;
    fake.assert_not_prompted();

    says(&chat, "Never before ten").await?;
    app.travel(6.minutes());
    learn::tick().await?;
    let asked = &fake.recorded()[0].text;
    assert!(
        asked.contains("Never before ten") && !asked.contains("Plan my week"),
        "{asked}"
    );

    Ok(())
}

#[laravel::test]
async fn a_chat_waits_while_another_of_the_same_person_is_read_but_not_for_a_retry(
    app: Application,
) -> laravel::Result<()> {
    let (user, first) = learner(&app).await?;
    let second = chat_of(&user).await?;
    let (_other, theirs) = learner_called(&app, "eve@example.com").await?;
    for (chat, message) in [
        (&first, "I like mornings"),
        (&second, "Forget it"),
        (&theirs, "I like tea"),
    ] {
        says(chat, message).await?;
    }

    app.travel(6.minutes());
    // Another server is reading the first chat.
    let (id, until) = (first.id, laravel::now().timestamp() + 3.minutes());
    db::query!("UPDATE ai_chats SET learning_until = {until} WHERE id = {id}")
        .update()
        .await?;
    let fake = Learner::fake().reply(Learned::default());
    learn::tick().await?;
    fake.assert_prompted_times(1);
    assert!(fake.recorded()[0].text.contains("I like tea"));
    drop(fake);

    // That server is gone. The first chat of the two has to wait for a retry, and the second does not wait for that.
    app.travel(4.minutes());
    let http = client::fake().with(ANTHROPIC, 429);
    learn::tick().await?;
    http.assert_sent_count(2);

    Ok(())
}

#[laravel::test]
async fn what_failed_before_a_deletion_does_not_count_for_what_is_said_after_it(
    app: Application,
) -> laravel::Result<()> {
    let (user, chat) = learner(&app).await?;
    let memory = a_memory(&user, "Likes mornings", MemorySource::Chat).await?;
    let http = client::fake().with(ANTHROPIC, 429);
    says(&chat, "I like tea").await?;
    app.travel(6.minutes());
    learn::tick().await?;
    app.travel(11.minutes());
    learn::tick().await?;
    http.assert_sent_count(2);

    app.delete(format!("/memories/{}", memory.id))
        .acting_as(&user)
        .await
        .assert_no_content();
    app.travel(1.second());
    says(&chat, "I like coffee").await?;
    app.travel(6.minutes());
    for _ in 0..4 {
        learn::tick().await?;
        app.travel(11.minutes());
    }
    http.assert_sent_count(5);

    Ok(())
}
