use laravel::db::Transaction;

// A run whose money was set aside after its month had ended has no part in what that month keeps for runs.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE run_holds ADD COLUMN credits_only boolean NOT NULL DEFAULT false",
    )
    .statement()
    .await?;

    Ok(())
}
