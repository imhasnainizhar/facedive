//! What a person does with their memories, and what of them travels with a message (BR-MEM-02, 10, 14).

mod common;

use app::memory::store::forget_old_hours;
use app::memory::{habits_of, known};
use app::models::{Memory, MemoryKind, MemorySource, OnlineHour, User};
use common::person;
use laravel::model::create;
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
    assert_eq!(known(&eve, &habits_of(&eve).await).await?, "");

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
    assert!(Memory::find_or_fail(learned.id).await?.own);
    app.get("/settings/memory")
        .acting_as(&ada)
        .await
        .assert_ok()
        .assert_see("memorySettings")
        .assert_see("Liked mornings");

    app.post("/memories")
        .acting_as(&ada)
        .json(json!({ "kind": "episode", "text": "Launched" }))
        .await
        .assert_unprocessable();

    let secret = json!({ "kind": "preference", "text": "Pays with 4242 4242 4242 4242" });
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
            .json(json!({ "kind": "preference", "text": text }))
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

    let context = known(&ada, &[]).await?;
    assert!(
        context.contains("Likes mornings") && context.contains("Ninety days ago"),
        "{context}"
    );
    assert!(!context.contains("Longer ago"), "{context}");

    for place in 0..30 {
        a_memory(&ada, &format!("{place} {}", "é".repeat(290)), None).await?;
    }
    let length = known(&ada, &[]).await?.chars().count();
    assert!((5_000..=6_000).contains(&length), "{length}");

    app.patch("/settings/memory")
        .acting_as(&ada)
        .json(json!({ "uses": false }))
        .await
        .assert_ok();
    let ada = User::find_or_fail(ada.id).await?;
    assert_eq!(known(&ada, &[]).await?, "");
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
        let rows = OnlineHour::query().order_by(OnlineHour::day).get().await?;
        Ok(rows.into_iter().map(|row| (row.day, row.hours)).collect())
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
