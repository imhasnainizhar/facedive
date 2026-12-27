use laravel::db::Transaction;

// The one-time code an app gets after the person pressed Allow. Only its SHA-256 is stored. `connection_id` is set
// when the code is exchanged, so a second use can end the connection it made.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE connect_codes (
            code_hash text PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            client_id text NOT NULL,
            redirect_uri text NOT NULL,
            challenge text NOT NULL,
            resource text NOT NULL,
            scope text NOT NULL,
            expires_at timestamptz NOT NULL,
            used_at timestamptz,
            connection_id uuid REFERENCES connections (id) ON DELETE CASCADE
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX connect_codes_expires_index ON connect_codes (expires_at)")
        .statement()
        .await?;

    Ok(())
}
