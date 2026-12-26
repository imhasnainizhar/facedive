use laravel::db::Transaction;

// No foreign key to tasks: a creation row outlives its task, so deleting a task never gives a place back (TSK-09).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE task_creations (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            idempotency_key uuid NOT NULL,
            task_id uuid NOT NULL,
            created_on_local_month char(7) NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT task_creations_user_key_unique UNIQUE (user_id, idempotency_key)
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX task_creations_user_month_index ON task_creations (user_id, created_on_local_month)")
        .statement()
        .await?;

    Ok(())
}
