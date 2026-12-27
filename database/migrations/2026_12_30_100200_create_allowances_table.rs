use laravel::db::Transaction;

// The AI usage a paid month includes. It is written once, by the paid invoice, so a failed renewal gives nothing
// (BR-PLN-08) and a repeated one changes nothing (BR-PLN-19).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE allowances (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            period_start timestamptz NOT NULL,
            period_end timestamptz NOT NULL,
            granted_micros bigint NOT NULL,
            used_micros bigint NOT NULL DEFAULT 0,
            invoice_id text NOT NULL,
            CONSTRAINT allowances_user_period_unique UNIQUE (user_id, period_start),
            CONSTRAINT allowances_invoice_unique UNIQUE (invoice_id),
            CONSTRAINT allowances_period_forward CHECK (period_end > period_start),
            CONSTRAINT allowances_used_within_granted CHECK (used_micros BETWEEN 0 AND granted_micros)
        )",
    )
    .statement()
    .await?;

    Ok(())
}
