use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE users
            ADD COLUMN learns boolean NOT NULL DEFAULT true,
            ADD COLUMN uses_memory boolean NOT NULL DEFAULT true",
    )
    .statement()
    .await?;

    Ok(())
}
