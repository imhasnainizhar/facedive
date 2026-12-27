use laravel::db::Transaction;

// What second subscriptions cost and Stripe refused to refund at first (BR-PLN-09). A row goes once the money is back. It
// does not go with the person: the money is owed all the same.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE owed_refunds (
            payment_intent text PRIMARY KEY,
            customer_id text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    Ok(())
}
