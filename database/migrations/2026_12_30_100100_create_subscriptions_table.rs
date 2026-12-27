use laravel::db::Transaction;

// Stripe's subscription as it was when last read. The partial index allows one that gives Pro (BR-PLN-09).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE subscriptions (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            stripe_id text NOT NULL,
            status text NOT NULL,
            period_start timestamptz NOT NULL,
            period_end timestamptz NOT NULL,
            cancel_at_period_end boolean NOT NULL DEFAULT false,
            synced_at timestamptz NOT NULL,
            CONSTRAINT subscriptions_stripe_id_unique UNIQUE (stripe_id),
            CONSTRAINT subscriptions_status_valid CHECK (
                status IN (
                    'incomplete', 'incomplete_expired', 'trialing', 'active', 'past_due', 'canceled', 'unpaid', 'paused'
                )
            ),
            CONSTRAINT subscriptions_period_forward CHECK (period_end > period_start)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX subscriptions_one_live_per_user ON subscriptions (user_id)
         WHERE status IN ('active', 'past_due', 'trialing')",
    )
    .statement()
    .await?;

    Ok(())
}
