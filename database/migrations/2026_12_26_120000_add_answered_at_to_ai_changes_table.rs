use laravel::db::Transaction;

// The 30 days to undo a delete start when the person pressed Delete, not when the agent asked (BH-AGT-13).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ai_changes ADD COLUMN answered_at timestamptz")
        .statement()
        .await?;
    // The last write to an answered question is its answer, or the undo that came after it.
    tx.query("UPDATE ai_changes SET answered_at = updated_at WHERE action = 'delete' AND state <> 'asked'")
        .statement()
        .await?;
    tx.query(
        "ALTER TABLE ai_changes ADD CONSTRAINT ai_changes_answered_at_iff_answered CHECK (
            (answered_at IS NOT NULL) = (action = 'delete' AND state <> 'asked')
        )",
    )
    .statement()
    .await?;

    Ok(())
}
