use laravel::db::Transaction;

// A change now comes from a chat turn or from a connected app, never both and never neither. Existing rows all have
// a turn, so they satisfy the new check as they are.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ai_changes ALTER COLUMN turn_id DROP NOT NULL")
        .statement()
        .await?;
    tx.query("ALTER TABLE ai_changes ADD COLUMN connection_id uuid REFERENCES connections (id) ON DELETE CASCADE")
        .statement()
        .await?;
    tx.query(
        "ALTER TABLE ai_changes ADD CONSTRAINT ai_changes_exactly_one_source CHECK (
            (turn_id IS NULL) <> (connection_id IS NULL)
        )",
    )
    .statement()
    .await?;
    tx.query(
        "ALTER TABLE ai_changes ADD CONSTRAINT ai_changes_connection_position_unique UNIQUE (connection_id, position)",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX ai_changes_connection_index ON ai_changes (connection_id, created_at DESC) WHERE connection_id IS NOT NULL")
        .statement()
        .await?;

    Ok(())
}
