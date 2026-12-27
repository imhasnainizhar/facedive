use laravel::db::Transaction;

// Money set aside for a run that is still working (BR-PLN-14). It goes with its run, so none is left behind.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE run_holds (
            run_id uuid PRIMARY KEY REFERENCES runs (id) ON DELETE CASCADE,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            micros bigint NOT NULL,
            CONSTRAINT run_holds_micros_positive CHECK (micros > 0)
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX run_holds_user_index ON run_holds (user_id)")
        .statement()
        .await?;

    Ok(())
}
