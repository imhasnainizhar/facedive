use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE events (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            idempotency_key uuid NOT NULL,
            title text NOT NULL,
            starts_at timestamptz NOT NULL,
            ends_at timestamptz NOT NULL,
            source text NOT NULL DEFAULT 'own',
            deleted_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT events_user_key_unique UNIQUE (user_id, idempotency_key),
            CONSTRAINT events_title_length CHECK (char_length(title) BETWEEN 1 AND 200),
            CONSTRAINT events_ends_after_start CHECK (ends_at > starts_at),
            CONSTRAINT events_source_valid CHECK (source IN ('own', 'google'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX events_user_starts_at_index ON events (user_id, starts_at) WHERE deleted_at IS NULL")
        .statement()
        .await?;

    Ok(())
}
