use laravel::db::Transaction;

// Access and refresh tokens of a connection, stored only as SHA-256 (docs/architecture/connector.md, "Decisions").
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE connect_tokens (
            id uuid PRIMARY KEY,
            connection_id uuid NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
            kind text NOT NULL,
            token_hash text NOT NULL,
            expires_at timestamptz NOT NULL,
            used_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT connect_tokens_token_hash_unique UNIQUE (token_hash),
            CONSTRAINT connect_tokens_kind_valid CHECK (kind IN ('access', 'refresh'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX connect_tokens_connection_index ON connect_tokens (connection_id)")
        .statement()
        .await?;

    Ok(())
}
