use laravel::db::Transaction;

// What a person allowed: one app, one person. Ending sets `ended_at`; the row stays so the changes the app made
// stay listed and undoable. `client_id` has no foreign key: a client's row may be dropped and fetched again.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE connections (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            client_id text NOT NULL,
            name text NOT NULL,
            redirect_host text NOT NULL,
            scope text NOT NULL,
            last_used_at timestamptz,
            ended_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX connections_user_index ON connections (user_id, created_at DESC)")
        .statement()
        .await?;

    Ok(())
}
