use laravel::db::Transaction;

// The key is Slack's trigger id, so a command sent twice never makes two tasks (BR-SLK-06). Rows are kept a day.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE slack_receipts (
            key text PRIMARY KEY,
            task_id uuid NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    Ok(())
}
