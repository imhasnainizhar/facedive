use laravel::db::Transaction;

// known is apart from context so that it can be taken out of older messages when the person makes Facedive forget
// something (BR-MEM-12).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE ai_turns
            ADD COLUMN known text NOT NULL DEFAULT '',
            ADD COLUMN draft_first date,
            ADD COLUMN draft_last date,
            ADD CONSTRAINT ai_turns_draft_days CHECK (
                (draft_first IS NULL) = (draft_last IS NULL) AND draft_first <= draft_last
            )",
    )
    .statement()
    .await?;

    Ok(())
}
