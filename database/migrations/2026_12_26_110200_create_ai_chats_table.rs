use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE ai_chats (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            title text NOT NULL,
            provider text NOT NULL,
            model text NOT NULL,
            model_name text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT ai_chats_title_length CHECK (char_length(title) BETWEEN 1 AND 80),
            CONSTRAINT ai_chats_provider_valid CHECK (provider IN ('anthropic', 'openai', 'google', 'local'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX ai_chats_user_updated_at_index ON ai_chats (user_id, updated_at DESC)")
        .statement()
        .await?;

    Ok(())
}
