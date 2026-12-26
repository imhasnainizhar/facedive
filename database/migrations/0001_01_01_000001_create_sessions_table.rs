use laravel::db::Transaction;

// The framework's `sessions` table, with a uuid `user_id` because our users have uuid keys.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sessions", |table| {
            table.string("id").primary();
            table.uuid("user_id").nullable().index();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.long_text("payload");
            table.timestamp("last_activity").index();
        })
        .await
}
