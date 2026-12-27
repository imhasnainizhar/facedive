use laravel::db::Transaction;

// Apart from `learning_until`, which from here on is only the lease of the server that is reading the chat: a chat that
// waits for its next try does not keep the person's other chats from being read.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ai_chats ADD COLUMN learn_after timestamptz")
        .statement()
        .await?;

    Ok(())
}
