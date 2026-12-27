use laravel::db::Transaction;

// Which item an app's call made, so the same call within ten minutes returns it instead of making another (BR-CON-15).
// `item_id` has no foreign key: the item may be purged while the row waits to expire.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE connect_calls (
            connection_id uuid NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
            fingerprint text NOT NULL,
            item_kind text NOT NULL,
            item_id uuid NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY (connection_id, fingerprint),
            CONSTRAINT connect_calls_item_kind_valid CHECK (item_kind IN ('task', 'event'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX connect_calls_created_index ON connect_calls (created_at)")
        .statement()
        .await?;

    Ok(())
}
