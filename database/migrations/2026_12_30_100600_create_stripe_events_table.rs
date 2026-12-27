use laravel::db::Transaction;

// The events that were carried out, by Stripe's own id. Written in one transaction with their effects (BR-PLN-19).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE stripe_events (
            id text PRIMARY KEY,
            type text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    Ok(())
}
