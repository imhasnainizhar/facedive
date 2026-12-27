//! What Facedive learns about a person, and the week it drafts from that (docs/architecture/memory.md).

pub mod habits;
pub mod learn;
mod secrets;
pub mod store;
pub mod suggest;

use laravel::prelude::*;

use crate::models::{Memory, MemoryKind, User};
use crate::planner;

/// How long an episode travels with the person's messages.
const EPISODE_DAYS: i64 = 90;
const MAX_KNOWN: usize = 6_000;

/// What travels with a message as `known`; empty when there is nothing to tell or the person turned the use of their
/// memories off (BR-MEM-14).
pub async fn known(user: &User) -> laravel::Result<String> {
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

    let habits = habits::or_none(user).await;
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
        if length > MAX_KNOWN {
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
