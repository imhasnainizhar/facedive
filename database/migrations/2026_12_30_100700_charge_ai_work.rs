use laravel::db::Transaction;

// A turn and a run can end because Pro or the money is missing (BR-PLN-07, 13, 14). `unpaid_requests` holds what was
// sent to a provider on Facedive's keys and is not charged yet, so that a crash loses no charge. `turn_id` is no
// foreign key: deleting a chat must not take the charge of its last step with it.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE ai_turns DROP CONSTRAINT ai_turns_notice_code_valid")
        .statement()
        .await?;
    tx.query(
        "ALTER TABLE ai_turns ADD CONSTRAINT ai_turns_notice_code_valid CHECK (
            notice_code IS NULL OR notice_code IN (
                'key_refused', 'no_credit', 'rate_limited', 'unavailable', 'declined', 'too_long',
                'model_gone', 'no_key', 'step_limit', 'length_limit', 'interrupted', 'no_money', 'needs_pro', 'other'
            )
        )",
    )
    .statement()
    .await?;

    tx.query("ALTER TABLE runs DROP CONSTRAINT runs_reason_valid")
        .statement()
        .await?;
    tx.query(
        "ALTER TABLE runs ADD CONSTRAINT runs_reason_valid CHECK (
            reason IS NULL OR reason IN (
                'missed', 'overlap', 'no_key', 'no_routine', 'routine_refused', 'key_refused', 'no_credit',
                'rate_limited', 'unavailable', 'provider_trouble', 'declined', 'model_gone', 'budget',
                'time_limit', 'unknown_start', 'ended_early', 'stop_unconfirmed', 'not_picked_up', 'app_failed',
                'needs_pro', 'no_money', 'other'
            )
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE unpaid_requests (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            turn_id uuid,
            step integer,
            model text NOT NULL,
            micros bigint NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT unpaid_requests_turn_and_step CHECK ((turn_id IS NULL) = (step IS NULL)),
            CONSTRAINT unpaid_requests_turn_step_unique UNIQUE (turn_id, step),
            CONSTRAINT unpaid_requests_micros_not_negative CHECK (micros >= 0)
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX unpaid_requests_created_at_index ON unpaid_requests (created_at)")
        .statement()
        .await?;

    Ok(())
}
