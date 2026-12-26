use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE users (
            id uuid PRIMARY KEY,
            name text NOT NULL,
            email text NOT NULL,
            password text NOT NULL,
            remember_token varchar(100),
            timezone text NOT NULL,
            plan text NOT NULL DEFAULT 'basic',
            accent text NOT NULL DEFAULT 'blue',
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT users_plan_valid CHECK (plan IN ('basic', 'pro')),
            CONSTRAINT users_accent_valid CHECK (accent IN ('blue', 'red', 'orange', 'green', 'purple', 'pink'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE UNIQUE INDEX users_email_lower_unique ON users (lower(email))")
        .statement()
        .await?;

    Ok(())
}
