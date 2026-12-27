use laravel::db::Transaction;

// Whether Facedive learns about a person, and whether it uses what it learned (BR-MEM-02, 14).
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
