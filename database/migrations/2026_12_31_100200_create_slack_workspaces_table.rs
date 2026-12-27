use laravel::db::Transaction;

// `token` holds ciphertext made with the app key (BR-EXT-02).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE slack_workspaces (
            id uuid PRIMARY KEY,
            team_id text NOT NULL,
            team_name text NOT NULL,
            bot_user_id text NOT NULL,
            token text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT slack_workspaces_team_unique UNIQUE (team_id)
        )",
    )
    .statement()
    .await?;

    Ok(())
}
