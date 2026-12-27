use app::models::{
    AiChat, AiTurn, Memory, MemoryKind, MemorySource, Provider, Suggestion, SuggestionState, Task, TaskStatus, User,
};
use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::civil::{Date, date};

const DAY: Date = date(2027, 1, 4);

async fn a_memory(owner: &User, kind: MemoryKind, happened_on: Option<Date>, text: &str) -> laravel::Result<Memory> {
    create!(Memory {
        user: owner,
        kind,
        text,
        happened_on,
        source: MemorySource::Person,
    })
    .await
}

async fn a_suggestion(
    owner: &User,
    turn: &AiTurn,
    task: Option<&Task>,
    start: i16,
    minutes: i16,
    why: &str,
) -> laravel::Result<Suggestion> {
    create!(Suggestion {
        user: owner,
        turn_id: turn.id,
        task_id: task.map(|task| task.id),
        title: "Write the report",
        due_on: DAY,
        start_minute: start,
        duration_minutes: minutes,
        why,
    })
    .await
}

/// In a savepoint, so the test's transaction survives the refusal.
async fn refused<T>(what: &str, constraint: &str, write: impl AsyncFn() -> laravel::Result<T>) {
    let attempt = db::transaction(async |_| write().await.map(|_| ())).await;
    let error = attempt.expect_err(what).to_string();
    assert!(error.contains(constraint), "{what}: {error}");
}

#[laravel::test]
async fn the_database_refuses_what_the_memory_tables_forbid(_app: Application) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let long = "a".repeat(301);

    let memory = a_memory(&owner, MemoryKind::Preference, None, &"a".repeat(300)).await?;
    a_memory(&owner, MemoryKind::Episode, Some(DAY), "Launch moved").await?;
    refused("an undated episode", "memories_happened_on_iff_episode", async || {
        a_memory(&owner, MemoryKind::Episode, None, "Launch moved").await
    })
    .await;
    refused("a dated preference", "memories_happened_on_iff_episode", async || {
        a_memory(&owner, MemoryKind::Preference, Some(DAY), "Likes mornings").await
    })
    .await;
    for text in ["", long.as_str()] {
        refused("a text outside 1 to 300", "memories_text_length", async || {
            a_memory(&owner, MemoryKind::Preference, None, text).await
        })
        .await;
    }
    let row = || db::table("memories").filter(col("id").eq(memory.id));
    refused("an unknown kind", "memories_kind_valid", async || {
        row().update(db::values! { kind: "habit" }).await
    })
    .await;
    refused("an unknown source", "memories_source_valid", async || {
        row().update(db::values! { source: "run" }).await
    })
    .await;

    let hours = async |hours: i32, day: Date| {
        let user_id = owner.id;
        db::query!("INSERT INTO online_hours (user_id, day, hours) VALUES ({user_id}, {day}, {hours})")
            .insert()
            .await
    };
    hours(0, DAY).await?;
    hours((1 << 24) - 1, date(2027, 1, 5)).await?;
    for bits in [-1, 1 << 24] {
        refused("bits outside a day", "online_hours_bits_range", async || {
            hours(bits, date(2027, 1, 6)).await
        })
        .await;
    }
    refused("a second row for a day", "online_hours_pkey", async || {
        hours(1, DAY).await
    })
    .await;

    let task = create!(Task {
        user: &owner,
        title: "Write the report",
        status: TaskStatus::Todo,
    })
    .await?;
    let chat = create!(AiChat {
        user: &owner,
        title: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        model_name: "Claude Sonnet 5.5",
    })
    .await?;
    let turn = create!(AiTurn {
        chat_id: chat.id,
        user_id: owner.id,
        idempotency_key: laravel::str::uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
    })
    .await?;
    let stranger = User::factory().create().await?;
    for (user, key, constraint) in [
        (&stranger, None, "memories_turn_of_the_person"),
        (&owner, Some(turn.id), "memories_user_key_unique"),
    ] {
        refused(constraint, constraint, async || {
            for _ in 0..2 {
                create!(Memory {
                    user: user,
                    key,
                    kind: MemoryKind::Preference,
                    text: "Likes mornings",
                    source: MemorySource::Chat,
                    turn_id: Some(turn.id),
                })
                .await?;
            }
            Ok(())
        })
        .await;
    }
    for (start, minutes, why, constraint) in [
        (600, 30, "", "suggestions_why_length"),
        (600, 30, &long[..121], "suggestions_why_length"),
        (-1, 30, "why", "suggestions_start_minute_range"),
        (600, 4, "why", "suggestions_duration_range"),
        (1410, 60, "why", "suggestions_ends_by_midnight"),
    ] {
        refused(constraint, constraint, async || {
            a_suggestion(&owner, &turn, None, start, minutes, why).await
        })
        .await;
    }
    let mut open = a_suggestion(&owner, &turn, Some(&task), 600, 30, &long[..120]).await?;
    let row = || db::table("suggestions").filter(col("id").eq(open.id));
    refused("an empty title", "suggestions_title_length", async || {
        row().update(db::values! { title: "" }).await
    })
    .await;
    refused("an unknown tag", "suggestions_tag_valid", async || {
        row().update(db::values! { tag: "home" }).await
    })
    .await;
    refused("an unknown state", "suggestions_state_valid", async || {
        row().update(db::values! { state: "kept" }).await
    })
    .await;
    refused(
        "a second open place for a task",
        "suggestions_one_open_per_task",
        async || a_suggestion(&owner, &turn, Some(&task), 700, 30, "why").await,
    )
    .await;

    // Only open ones count, so drafting again after an answer is allowed.
    update!(open {
        state: SuggestionState::Dismissed
    })
    .await?;
    a_suggestion(&owner, &turn, Some(&task), 700, 30, "why").await?;

    Ok(())
}
