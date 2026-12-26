use laravel::db::Transaction;

// An answer cut at the token limit ends as `stopped` with its own notice (BH-AGT-35).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ai_turns DROP CONSTRAINT ai_turns_notice_code_valid")
        .statement()
        .await?;
    tx.query(
        "ALTER TABLE ai_turns ADD CONSTRAINT ai_turns_notice_code_valid CHECK (
            notice_code IS NULL OR notice_code IN (
                'key_refused', 'no_credit', 'rate_limited', 'unavailable', 'declined', 'too_long',
                'model_gone', 'no_key', 'step_limit', 'length_limit', 'interrupted', 'other'
            )
        )",
    )
    .statement()
    .await?;

    Ok(())
}
