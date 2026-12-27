//! What Facedive learns about a person, and the week it drafts from that (docs/architecture/memory.md). `store` holds
//! the memories and the hours online, `learn` reads chats, `habits` counts tasks and events, `suggest` drafts.

pub mod habits;
pub mod learn;
pub mod store;
pub mod suggest;

use crate::models::User;

/// What travels in a turn's `context`: the preferences, the episodes of the last 90 days and the habits, at most 6,000
/// characters; empty when the person turned their use off (BR-MEM-14).
pub async fn context(_user: &User) -> laravel::Result<String> {
    todo!()
}
