use laravel::db::Transaction;

// Runs done by the person's own app (BR-CON-18): the power `own_app`, the state `offered` while the work waits for an
// app, and the connection that took it. No earlier row has any of these, so every row satisfies the new checks.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for change in [
        "ALTER TABLE run_plans
            DROP CONSTRAINT run_plans_power_valid,
            DROP CONSTRAINT run_plans_model_and_limit_iff_api,
            ADD CONSTRAINT run_plans_power_valid CHECK (power IN ('claude', 'openai', 'claude_app', 'own_app')),
            ADD CONSTRAINT run_plans_model_and_limit_iff_api CHECK (
                (power IN ('claude_app', 'own_app')) = (model IS NULL)
                AND (power IN ('claude_app', 'own_app')) = (spend_limit_cents IS NULL)
            )",
        "ALTER TABLE runs
            ADD COLUMN connection_id uuid REFERENCES connections (id) ON DELETE SET NULL,
            DROP CONSTRAINT runs_power_valid,
            DROP CONSTRAINT runs_state_valid,
            DROP CONSTRAINT runs_model_and_limit_iff_api,
            DROP CONSTRAINT runs_reason_valid,
            DROP CONSTRAINT runs_finished_at_iff_ended,
            DROP CONSTRAINT runs_check_at_iff_live,
            ADD CONSTRAINT runs_power_valid CHECK (power IN ('claude', 'openai', 'claude_app', 'own_app')),
            ADD CONSTRAINT runs_state_valid CHECK (
                state IN (
                    'starting', 'offered', 'running', 'waiting', 'handed_over', 'done', 'failed', 'stopped', 'cancelled'
                )
            ),
            ADD CONSTRAINT runs_model_and_limit_iff_api CHECK (
                (power IN ('claude_app', 'own_app')) = (model IS NULL)
                AND (power IN ('claude_app', 'own_app')) = (spend_limit_cents IS NULL)
            ),
            ADD CONSTRAINT runs_reason_valid CHECK (
                reason IS NULL OR reason IN (
                    'missed', 'overlap', 'no_key', 'no_routine', 'routine_refused', 'key_refused', 'no_credit',
                    'rate_limited', 'unavailable', 'provider_trouble', 'declined', 'model_gone', 'budget',
                    'time_limit', 'unknown_start', 'ended_early', 'stop_unconfirmed', 'not_picked_up', 'app_failed',
                    'other'
                )
            ),
            ADD CONSTRAINT runs_finished_at_iff_ended CHECK (
                (finished_at IS NULL) = (state IN ('starting', 'offered', 'running', 'waiting'))
            ),
            ADD CONSTRAINT runs_check_at_iff_live CHECK (
                (check_at IS NOT NULL) = (state IN ('starting', 'offered', 'running', 'waiting'))
            ),
            ADD CONSTRAINT runs_offered_only_to_own_app CHECK (state <> 'offered' OR power = 'own_app'),
            ADD CONSTRAINT runs_connection_only_for_own_app CHECK (connection_id IS NULL OR power = 'own_app')",
    ] {
        tx.query(change).statement().await?;
    }

    Ok(())
}
