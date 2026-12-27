use laravel::db::Transaction;

// `token` holds ciphertext made with the app key (BR-RUN-24); the plain token is never stored.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE claude_routines (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            name text NOT NULL,
            routine_id text NOT NULL,
            token text NOT NULL,
            last_four text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT claude_routines_user_routine_unique UNIQUE (user_id, routine_id),
            CONSTRAINT claude_routines_name_length CHECK (char_length(name) BETWEEN 1 AND 80),
            CONSTRAINT claude_routines_routine_id_shape CHECK (routine_id ~ '^trig_[A-Za-z0-9]+$'),
            CONSTRAINT claude_routines_last_four_length CHECK (char_length(last_four) BETWEEN 1 AND 4)
        )",
    )
    .statement()
    .await?;

    Ok(())
}
