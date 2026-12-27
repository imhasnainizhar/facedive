use laravel::db::Transaction;

// What Facedive knew about the person when they sent the message. Apart from `context`, so that it can be taken out of
// older messages when the person makes Facedive forget something (BR-MEM-12).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ai_turns ADD COLUMN known text NOT NULL DEFAULT ''")
        .statement()
        .await?;

    Ok(())
}
