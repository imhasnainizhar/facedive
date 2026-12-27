use laravel::db::Transaction;

// How far learning has read a chat. It only moves forward, so deleted memories are not learned again (BR-MEM-12).
// `learning_until` is the lease of the server that is reading it.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE ai_chats
            ADD COLUMN learned_until timestamptz,
            ADD COLUMN learning_until timestamptz",
    )
    .statement()
    .await?;

    // Chats from before count as read, so the update costs nobody a request.
    tx.query("UPDATE ai_chats SET learned_until = now()").statement().await?;

    Ok(())
}
