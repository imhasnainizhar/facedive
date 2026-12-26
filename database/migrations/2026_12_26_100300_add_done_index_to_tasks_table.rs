use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE INDEX tasks_user_done_at_index ON tasks (user_id, done_at DESC, id DESC)
            WHERE deleted_at IS NULL AND status = 'done'",
    )
    .statement()
    .await?;

    Ok(())
}
