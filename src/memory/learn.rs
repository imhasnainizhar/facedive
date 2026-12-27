//! Learning from chats: one small request of its own once a chat has been quiet for 5 minutes (BR-MEM-06, 07, 09).

use crate::models::AiChat;

/// Finds the chats that are due and learns from each. Does nothing until learning is built.
pub async fn tick() -> laravel::Result<()> {
    Ok(())
}

/// Reads the person's own messages after `learned_until` and adds, changes or removes at most 5 memories.
pub async fn learn(_chat: AiChat) -> laravel::Result<()> {
    todo!()
}
