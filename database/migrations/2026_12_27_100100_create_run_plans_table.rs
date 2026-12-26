use laravel::db::Transaction;

// What a person planned: a start, a repeat and the work. The slots it falls on are worked out, not stored (the
// runs table holds only the ones claimed or cancelled). `next_at` is the next slot nobody has claimed yet.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE run_plans (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            idempotency_key uuid NOT NULL,
            title text NOT NULL,
            instructions text NOT NULL,
            power text NOT NULL,
            model text,
            routine_id uuid REFERENCES claude_routines (id) ON DELETE SET NULL,
            spend_limit_cents integer,
            first_on date NOT NULL,
            start_minute smallint NOT NULL,
            repeats text NOT NULL,
            next_on date,
            next_at timestamptz,
            deleted_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT run_plans_user_key_unique UNIQUE (user_id, idempotency_key),
            CONSTRAINT run_plans_title_length CHECK (char_length(title) BETWEEN 1 AND 200),
            CONSTRAINT run_plans_instructions_length CHECK (char_length(instructions) BETWEEN 1 AND 10000),
            CONSTRAINT run_plans_power_valid CHECK (power IN ('claude', 'openai', 'claude_app')),
            CONSTRAINT run_plans_repeats_valid CHECK (repeats IN ('never', 'daily', 'weekdays', 'weekly')),
            CONSTRAINT run_plans_start_minute_valid CHECK (start_minute BETWEEN 0 AND 1439),
            CONSTRAINT run_plans_spend_limit_valid CHECK (spend_limit_cents IS NULL OR spend_limit_cents BETWEEN 10 AND 5000),
            CONSTRAINT run_plans_model_and_limit_iff_api CHECK (
                (power = 'claude_app') = (model IS NULL) AND (power = 'claude_app') = (spend_limit_cents IS NULL)
            ),
            CONSTRAINT run_plans_routine_only_for_claude_app CHECK (routine_id IS NULL OR power = 'claude_app'),
            CONSTRAINT run_plans_next_on_iff_next_at CHECK ((next_on IS NULL) = (next_at IS NULL))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX run_plans_next_at_index ON run_plans (next_at) WHERE next_at IS NOT NULL AND deleted_at IS NULL")
        .statement()
        .await?;

    Ok(())
}
