use laravel::db::Transaction;

// `secret` holds ciphertext made with the app key (BR-AGT-29); the plain key is never stored.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE ai_keys (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            provider text NOT NULL,
            secret text NOT NULL,
            last_four text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT ai_keys_user_provider_unique UNIQUE (user_id, provider),
            CONSTRAINT ai_keys_provider_valid CHECK (provider IN ('anthropic', 'openai', 'google')),
            CONSTRAINT ai_keys_last_four_length CHECK (char_length(last_four) BETWEEN 1 AND 4)
        )",
    )
    .statement()
    .await?;

    Ok(())
}
