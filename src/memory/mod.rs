//! What Facedive learns about a person, and the week it drafts from that (docs/architecture/memory.md). `store` holds
//! the memories and the hours online, `learn` reads chats, `habits` counts tasks and events, `suggest` drafts.

pub mod habits;
pub mod learn;
pub mod store;
pub mod suggest;

use laravel::prelude::*;

use crate::http::payloads::HabitPayload;
use crate::models::{Memory, MemoryKind, User};
use crate::planner;

/// How long an episode travels with the person's messages.
const EPISODE_DAYS: i64 = 90;
const MOST_CHARACTERS: usize = 6_000;

/// The habits to send with a message. The database may not know the person's time zone. That must not keep them from
/// sending it, and it would end a transaction, so they are counted before one begins.
pub async fn habits_of(user: &User) -> Vec<HabitPayload> {
    if !user.uses_memory {
        return Vec::new();
    }

    habits::of(user).await.unwrap_or_else(|error| {
        laravel::report(error);
        Vec::new()
    })
}

/// What travels with a message as `known`: the preferences, the episodes of the last 90 days and the habits, at most
/// 6,000 characters; empty when the person turned their use off (BR-MEM-14).
pub async fn known(user: &User, habits: &[HabitPayload]) -> laravel::Result<String> {
    if !user.uses_memory {
        return Ok(String::new());
    }

    let since = planner::local_now(user).date().checked_sub(EPISODE_DAYS.days())?;
    let memories = Memory::query()
        .filter(Memory::user_id.eq(user.id))
        .filter(Memory::kind.eq(MemoryKind::Preference) | Memory::happened_on.ge(since))
        .order_by(Memory::kind.desc())
        .order_by(Memory::updated_at.desc())
        .get()
        .await?;

    if habits.is_empty() && memories.is_empty() {
        return Ok(String::new());
    }

    // The habits first: they are few and short, so they never fall off the end.
    let habits = habits
        .iter()
        .map(|habit| format!("- Habit: {} ({})", habit.text, habit.basis));
    let mut known = "What Facedive knows about the person:".to_owned();
    let mut length = known.chars().count();
    for line in habits.chain(memories.iter().map(line)) {
        length += line.chars().count() + 1;
        if length > MOST_CHARACTERS {
            break;
        }
        known.push('\n');
        known.push_str(&line);
    }

    Ok(known)
}

/// Quoted as JSON, so a memory cannot break out of its line.
fn line(memory: &Memory) -> String {
    let text = serde_json::json!(memory.text);

    match memory.happened_on {
        Some(day) => format!("- On {day}: {text}"),
        None => format!("- Preference: {text}"),
    }
}
