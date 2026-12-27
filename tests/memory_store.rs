//! What a person does with their memories, and what of them travels with a message (BR-MEM-02, 10, 14).

mod common;

use app::memory::known;
use app::memory::store::forget_old_hours;
use app::models::{Event, EventSource, Memory, MemoryKind, MemorySource, User};
use common::person;
use laravel::db;
use laravel::model::create;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, date};

async fn a_memory(user: &User, text: &str, happened_on: Option<Date>) -> laravel::Result<Memory> {
    create!(Memory {
        user: user,
        kind: if happened_on.is_some() {
            MemoryKind::Episode
        } else {
            MemoryKind::Preference
        },
        text,
        happened_on,
        source: MemorySource::Chat,
    })
    .await
}

#[laravel::test]
async fn nobody_reaches_the_memories_of_another_person(app: Application) -> laravel::Result<()> {
    let (ada, eve) = (person("ada@example.com").await?, person("eve@example.com").await?);
    let hers = a_memory(&ada, "Likes mornings", None).await?;
    let path = format!("/memories/{}", hers.id);

    app.patch(&path)
        .acting_as(&eve)
        .json(json!({ "kind": "preference", "text": "Changed" }))
        .await
        .assert_not_found();
    app.delete(&path).acting_as(&eve).await.assert_not_found();
    app.delete("/memories").acting_as(&eve).await.assert_no_content();

    assert_eq!(Memory::find_or_fail(hers.id).await?.text, "Likes mornings");
    assert_eq!(known(&eve).await?, "");

    Ok(())
}

#[laravel::test]
async fn what_the_person_edits_becomes_their_own(app: Application) -> laravel::Result<()> {
    let ada = person("ada@example.com").await?;
    let learned = a_memory(&ada, "Likes mornings", None).await?;

    app.patch(format!("/memories/{}", learned.id))
        .acting_as(&ada)
        .json(json!({ "kind": "episode", "text": " Liked\nmornings ", "happenedOn": "2027-01-04" }))
        .await
        .assert_ok()
        .assert_json_path("memory.text", "Liked mornings")
        .assert_json_path("memory.happenedOn", "2027-01-04");
    assert!(Memory::find_or_fail(learned.id).await?.source == MemorySource::Person);
    app.get("/settings/memory")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_see("memorySettings")
        .assert_see("Liked mornings");

    app.post("/memories")
        .acting_as(&ada)
        .json(json!({ "key": uuid7(), "kind": "episode", "text": "Launched" }))
        .await
        .assert_unprocessable();

    let secret = json!({ "key": uuid7(), "kind": "preference", "text": "Pays with 4242 4242 4242 4242" });
    let refused = [
        app.post("/memories").acting_as(&ada).json(secret.clone()).await,
        app.patch(format!("/memories/{}", learned.id))
            .acting_as(&ada)
            .json(secret)
            .await,
    ];
    for answer in refused {
        answer.assert_unprocessable().assert_see("card numbers");
    }
    assert_eq!(
        Memory::query().value(Memory::text).await?.as_deref(),
        Some("Liked mornings")
    );

    Ok(())
}

#[laravel::test]
async fn at_the_limit_the_oldest_episode_goes_and_never_a_preference(app: Application) -> laravel::Result<()> {
    let ada = person("ada@example.com").await?;
    for place in 0..199 {
        a_memory(&ada, &format!("Preference {place}"), None).await?;
    }
    let episode = a_memory(&ada, "Launched", Some(date(2026, 1, 1))).await?;
    let add = async |text: &str| {
        app.post("/memories")
            .acting_as(&ada)
            .json(json!({ "key": uuid7(), "kind": "preference", "text": text }))
            .await
    };

    add("Likes tea").await.assert_created();
    assert!(Memory::find(episode.id).await?.is_none());
    add("Likes coffee").await.assert_unprocessable();
    assert_eq!(Memory::query().count().await?, 200);

    Ok(())
}

#[laravel::test]
async fn a_message_carries_only_what_still_counts(app: Application) -> laravel::Result<()> {
    app.travel_to("2027-04-10T09:00:00Z".parse::<Timestamp>()?);
    let ada = person("ada@example.com").await?;
    a_memory(&ada, "Likes mornings", None).await?;
    a_memory(&ada, "Ninety days ago", Some(date(2027, 1, 10))).await?;
    a_memory(&ada, "Longer ago", Some(date(2027, 1, 9))).await?;

    let context = known(&ada).await?;
    assert!(
        context.contains("Likes mornings") && context.contains("Ninety days ago"),
        "{context}"
    );
    assert!(!context.contains("Longer ago"), "{context}");

    for place in 0..30 {
        a_memory(&ada, &format!("{place} {}", "é".repeat(290)), None).await?;
    }
    let length = known(&ada).await?.chars().count();
    assert!((5_000..=6_000).contains(&length), "{length}");

    app.patch("/settings/memory")
        .acting_as(&ada)
        .json(json!({ "uses": false }))
        .await
        .assert_ok();
    let ada = User::find_or_fail(ada.id).await?;
    assert_eq!(known(&ada).await?, "");
    assert!(ada.learns, "the other switch stays");

    Ok(())
}

#[laravel::test]
async fn hours_online_follow_the_person_and_their_switch(app: Application) -> laravel::Result<()> {
    let mut ada = person("ada@example.com").await?;
    laravel::model::update!(ada {
        timezone: "Australia/Brisbane"
    })
    .await?;
    let online = async || {
        app.post("/online").acting_as(&ada).await.assert_no_content();
    };
    let hours = async || -> laravel::Result<Vec<(Date, i32)>> {
        db::query!("SELECT day, hours FROM online_hours ORDER BY day")
            .select_as()
            .await
    };

    // 23:30 on Monday there, then midnight.
    app.travel_to("2027-01-04T13:30:00Z".parse::<Timestamp>()?);
    online().await;
    online().await;
    app.travel(30.minutes());
    online().await;
    app.travel(3.hours());
    online().await;
    let kept = [(date(2027, 1, 4), 1 << 23), (date(2027, 1, 5), 1 | 1 << 3)];
    assert_eq!(hours().await?, kept);

    app.patch("/settings/memory")
        .acting_as(&ada)
        .json(json!({ "learns": false }))
        .await
        .assert_ok();
    app.travel(3.hours());
    online().await;
    assert_eq!(hours().await?, kept);

    app.travel_to("2027-03-06T00:00:00Z".parse::<Timestamp>()?);
    forget_old_hours().await?;
    assert_eq!(hours().await?, kept[1..]);

    Ok(())
}

#[laravel::test]
async fn a_secret_is_recognised_and_ordinary_text_is_not_taken_for_one(app: Application) -> laravel::Result<()> {
    let ada = person("ada@example.com").await?;
    let status = async |text: &str| {
        app.post("/memories")
            .acting_as(&ada)
            .json(json!({ "key": uuid7(), "kind": "preference", "text": text }))
            .await
            .status()
            .as_u16()
    };

    for secret in [
        "Pays with 4242 4242 4242 4242",
        "Card 4111/1111/1111/1111",
        "Card 4111-11-11-1111-1111",
        "Passport AB1234567",
        "Passport number: X123",
        "Has the number 123-45-6789",
        "SSN 1234",
        "Wi-Fi pwd: hunter2",
        "Wi-Fi-password=swordfish",
        "The password for the office Wi-Fi is swordfish",
        "The password for my Google account at work is hunter2",
        "The password for the router in the hall of the old house is swordfish",
        "Password hunter2",
        "Passwort: geheim",
        "Bank PIN is 4921",
        "My pin code 4921",
        "IBAN: DE89",
        "Uses the key sk-ant-api03-Ab12Cd34Ef56",
    ] {
        assert_eq!(status(secret).await, 422, "{secret}");
    }
    for ordinary in [
        "Trip 14.01.2026 - 16.01.2026",
        "Trip 14/01/2026-16/01/2026",
        "Away 2027-01-14 to 2027-01-16, back 1/17/27",
        "The password reset project ends in March",
        "The password reset project is late",
        "Changes the password every month",
        "Passport renewal is due in 2027",
        "The PIN is at the front desk",
        "The password for the office app changes every month, which is annoying",
        "Has a password for the bank and one for the shop. Friday is for shopping",
        "Launch is on 2027-01-14 at noon",
        "Plans work from 09:00-12:30 and 13:30-18:00",
        "Runs 10 km on Tuesdays",
    ] {
        assert_eq!(status(ordinary).await, 201, "{ordinary}");
    }

    Ok(())
}

#[laravel::test]
async fn sending_a_memory_again_keeps_it_once(app: Application) -> laravel::Result<()> {
    let (ada, eve) = (person("ada@example.com").await?, person("eve@example.com").await?);
    let memory = json!({ "key": uuid7(), "kind": "preference", "text": "Likes mornings" });
    let send = async |user: &User| app.post("/memories").acting_as(user).json(memory.clone()).await;

    let first = send(&ada).await;
    first.assert_created();
    let again = send(&ada).await;
    again.assert_ok();
    assert_eq!(again.json()["memory"]["id"], first.json()["memory"]["id"]);
    send(&eve).await.assert_created();
    assert_eq!(Memory::query().count().await?, 2);

    Ok(())
}

#[laravel::test]
async fn a_time_zone_the_database_does_not_know_closes_neither_settings_nor_chats(
    app: Application,
) -> laravel::Result<()> {
    let mut ada = person("ada@example.com").await?;
    laravel::model::update!(ada {
        timezone: "Mars/Olympus"
    })
    .await?;
    let ada = User::find_or_fail(ada.id).await?;
    a_memory(&ada, "Likes mornings", None).await?;
    let yesterday = laravel::now().timestamp() - 24.hours();
    create!(Event {
        user: &ada,
        idempotency_key: uuid7(),
        title: "Call",
        starts_at: yesterday,
        ends_at: yesterday + 30.minutes(),
        source: EventSource::Own,
    })
    .await?;

    app.get("/settings/memory")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_see("Likes mornings");
    // As a message does it: what comes after in the same transaction still counts.
    let (told, still_works) = db::transaction(async |_| {
        let told = known(&ada).await?;
        Ok((told, Memory::query().count().await?))
    })
    .await?;
    assert!(told.contains("Likes mornings"), "{told}");
    assert_eq!(still_works, 1);

    Ok(())
}
