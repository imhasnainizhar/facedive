use laravel::db::Transaction;

// The schedules an app says it has on its own side. Each report replaces the app's earlier list (BR-CON-23), so a row
// is only what the app said last, at `seen_at`.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE reported_schedules (
            id uuid PRIMARY KEY,
            connection_id uuid NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
            name text NOT NULL,
            runs_when text NOT NULL,
            next_at timestamptz,
            seen_at timestamptz NOT NULL,
            CONSTRAINT reported_schedules_name_length CHECK (char_length(name) BETWEEN 1 AND 200),
            CONSTRAINT reported_schedules_runs_when_length CHECK (char_length(runs_when) BETWEEN 1 AND 200)
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX reported_schedules_connection_index ON reported_schedules (connection_id)")
        .statement()
        .await?;

    Ok(())
}
