use laravel::db::Transaction;

// How far learning has read a chat. It only moves forward, so deleted memories are not learned again (BR-MEM-12).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ai_chats ADD COLUMN learned_until timestamptz")
        .statement()
        .await?;

    Ok(())
}
