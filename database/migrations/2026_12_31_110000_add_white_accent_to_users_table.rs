use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for change in [
        "ALTER TABLE users
            DROP CONSTRAINT users_accent_valid,
            ADD CONSTRAINT users_accent_valid CHECK (
                accent IN ('white', 'blue', 'red', 'orange', 'green', 'purple', 'pink')
            ),
            ALTER COLUMN accent SET DEFAULT 'white'",
        "UPDATE users SET accent = 'white' WHERE accent = 'blue'",
    ] {
        tx.query(change).statement().await?;
    }

    Ok(())
}
