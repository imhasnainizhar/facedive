use laravel::db::Transaction;

// The default model of the agent (AGT-25): a provider, a model id and a name to show, all set or all null.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE users
            ADD COLUMN ai_provider text,
            ADD COLUMN ai_model text,
            ADD COLUMN ai_model_name text,
            ADD CONSTRAINT users_ai_provider_valid CHECK (ai_provider IN ('anthropic', 'openai', 'google', 'local')),
            ADD CONSTRAINT users_ai_model_all_or_none CHECK (
                (ai_provider IS NULL) = (ai_model IS NULL) AND (ai_provider IS NULL) = (ai_model_name IS NULL)
            )",
    )
    .statement()
    .await?;

    Ok(())
}
