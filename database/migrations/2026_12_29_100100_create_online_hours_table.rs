use laravel::db::Transaction;

// Which hours of a day Facedive was in use: bit 0 is the hour from midnight, bit 23 the last one (BR-MEM-03).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE online_hours (
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            day date NOT NULL,
            hours integer NOT NULL,
            PRIMARY KEY (user_id, day),
            CONSTRAINT online_hours_bits_range CHECK (hours BETWEEN 0 AND 16777215)
        )",
    )
    .statement()
    .await?;

    Ok(())
}
