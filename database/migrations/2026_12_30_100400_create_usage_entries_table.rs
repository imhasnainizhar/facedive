use laravel::db::Transaction;

// Append-only. `micros` is the cost at list price; what passed the end of the money is in neither `from_` column
// (BR-PLN-13).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE usage_entries (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            kind text NOT NULL,
            source text NOT NULL,
            model text NOT NULL,
            micros bigint NOT NULL,
            from_allowance bigint NOT NULL,
            from_credits bigint NOT NULL,
            estimated boolean NOT NULL DEFAULT false,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT usage_entries_kind_source_unique UNIQUE (kind, source),
            CONSTRAINT usage_entries_kind_valid CHECK (kind IN ('turn', 'learning', 'run')),
            CONSTRAINT usage_entries_parts_within_cost CHECK (
                from_allowance >= 0 AND from_credits >= 0 AND from_allowance + from_credits <= micros
            )
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX usage_entries_user_created_at_index ON usage_entries (user_id, created_at)")
        .statement()
        .await?;

    Ok(())
}
