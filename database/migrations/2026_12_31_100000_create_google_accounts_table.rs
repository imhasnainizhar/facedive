use laravel::db::Transaction;

// `access` and `refresh` hold ciphertext made with the app key (BR-EXT-02). `synced_at` is the last sync that
// succeeded; `next_sync_at` is when the next one is due.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE google_accounts (
            user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
            google_sub text NOT NULL,
            email text NOT NULL,
            access text NOT NULL,
            refresh text NOT NULL,
            expires_at timestamptz NOT NULL,
            sync_token text,
            full_sync_at timestamptz,
            next_sync_at timestamptz NOT NULL DEFAULT now(),
            synced_at timestamptz,
            lease_until timestamptz,
            trouble text,
            connected_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT google_accounts_trouble_valid CHECK (trouble IS NULL OR trouble IN ('access_lost', 'unavailable'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX google_accounts_next_sync_at_index ON google_accounts (next_sync_at)")
        .statement()
        .await?;

    Ok(())
}
