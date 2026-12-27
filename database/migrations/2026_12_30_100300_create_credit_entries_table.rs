use laravel::db::Transaction;

// Append-only. `micros` is signed, so a person's entries add up to their `wallets.credit_micros`.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE credit_entries (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            kind text NOT NULL,
            micros bigint NOT NULL,
            source text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT credit_entries_kind_source_unique UNIQUE (kind, source),
            CONSTRAINT credit_entries_kind_valid CHECK (kind IN ('purchase', 'refund', 'dispute', 'returned', 'use')),
            CONSTRAINT credit_entries_micros_valid CHECK (
                CASE kind
                    WHEN 'purchase' THEN micros IN (10000000, 20000000, 50000000)
                    WHEN 'returned' THEN micros > 0
                    ELSE micros < 0
                END
            )
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX credit_entries_user_created_at_index ON credit_entries (user_id, created_at)")
        .statement()
        .await?;

    Ok(())
}
