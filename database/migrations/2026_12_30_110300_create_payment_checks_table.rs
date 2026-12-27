use laravel::db::Transaction;

// When Stripe was last asked what became of a payment, so that an older answer never replaces a newer one.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE payment_checks (
            payment_intent text PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            asked_at timestamptz NOT NULL
        )",
    )
    .statement()
    .await?;

    Ok(())
}
