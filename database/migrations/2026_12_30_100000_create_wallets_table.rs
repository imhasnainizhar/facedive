use laravel::db::Transaction;

// One row per person, locked first by every change of money. `credit_micros` is the sum of the person's
// credit_entries and goes below zero when credits that were used already are taken back (BR-PLN-18).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE wallets (
            user_id uuid PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
            stripe_customer_id text,
            credit_micros bigint NOT NULL DEFAULT 0,
            open_checkout_id text,
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT wallets_customer_unique UNIQUE (stripe_customer_id)
        )",
    )
    .statement()
    .await?;

    Ok(())
}
