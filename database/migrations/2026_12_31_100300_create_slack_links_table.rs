use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE slack_links (
            user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
            workspace_id uuid NOT NULL REFERENCES slack_workspaces (id) ON DELETE CASCADE,
            slack_user_id text NOT NULL,
            plan_minute smallint,
            plan_next_at timestamptz,
            trouble text,
            CONSTRAINT slack_links_workspace_user_unique UNIQUE (workspace_id, slack_user_id),
            CONSTRAINT slack_links_plan_both_or_neither CHECK ((plan_minute IS NULL) = (plan_next_at IS NULL)),
            CONSTRAINT slack_links_plan_minute_in_day CHECK (plan_minute BETWEEN 0 AND 1439),
            CONSTRAINT slack_links_trouble_valid CHECK (trouble IS NULL OR trouble IN ('access_lost'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX slack_links_plan_next_at_index ON slack_links (plan_next_at) WHERE plan_next_at IS NOT NULL")
        .statement()
        .await?;

    Ok(())
}
