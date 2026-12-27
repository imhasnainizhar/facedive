use laravel::db::Transaction;

// `learned_until` only moves forward, so deleted memories are not learned again (BR-MEM-12). `learning_until` is the
// lease of the server that is reading the chat, or the time of the next try after `learning_tries` failed ones.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE ai_chats
            ADD COLUMN learned_until timestamptz,
            ADD COLUMN learning_until timestamptz,
            ADD COLUMN learning_tries smallint NOT NULL DEFAULT 0",
    )
    .statement()
    .await?;

    // Chats from before count as read, so the update costs nobody a request.
    tx.query("UPDATE ai_chats SET learned_until = now()").statement().await?;

    Ok(())
}
