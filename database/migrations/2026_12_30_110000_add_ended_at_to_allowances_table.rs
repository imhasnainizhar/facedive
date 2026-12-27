use laravel::db::Transaction;

// Set while the bill of the month is refunded or disputed in full (BR-PLN-18). Then `granted_micros` is what was used and
// what runs had set aside.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE allowances ADD COLUMN ended_at timestamptz",
    )
    .statement()
    .await?;

    Ok(())
}
