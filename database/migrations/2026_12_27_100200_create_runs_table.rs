use laravel::db::Transaction;

// One run is one slot of a plan, or one press of Run now or Again, or both: Run now on a plan that does not repeat
// takes its slot. The unique (plan_id, slot_on) is what lets a slot
// start one run and no more (BR-RUN-03): claiming inserts the row, and a second claim finds the place taken. A
// cancelled day is a row in state `cancelled`. A run copies what it needs from its plan, so a later edit never changes
// the past (BR-RUN-13).
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE runs (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            plan_id uuid NOT NULL REFERENCES run_plans (id) ON DELETE CASCADE,
            slot_on date,
            idempotency_key uuid,
            starts_at timestamptz NOT NULL,
            title text NOT NULL,
            instructions text NOT NULL,
            power text NOT NULL,
            model text,
            routine_id uuid REFERENCES claude_routines (id) ON DELETE SET NULL,
            spend_limit_cents integer,
            state text NOT NULL,
            session_id text,
            url text,
            sent_at timestamptz,
            stop_requested_at timestamptz,
            timed_out boolean NOT NULL DEFAULT false,
            interrupts smallint NOT NULL DEFAULT 0,
            result text,
            reason text,
            cost_cents integer,
            started_at timestamptz,
            finished_at timestamptz,
            check_at timestamptz,
            lease_until timestamptz,
            tries smallint NOT NULL DEFAULT 0,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT runs_one_run_per_slot UNIQUE (plan_id, slot_on),
            CONSTRAINT runs_user_key_unique UNIQUE (user_id, idempotency_key),
            CONSTRAINT runs_slot_or_key CHECK (slot_on IS NOT NULL OR idempotency_key IS NOT NULL),
            CONSTRAINT runs_title_length CHECK (char_length(title) BETWEEN 1 AND 200),
            CONSTRAINT runs_instructions_length CHECK (char_length(instructions) BETWEEN 1 AND 10000),
            CONSTRAINT runs_power_valid CHECK (power IN ('claude', 'openai', 'claude_app')),
            CONSTRAINT runs_state_valid CHECK (
                state IN ('starting', 'running', 'waiting', 'handed_over', 'done', 'failed', 'stopped', 'cancelled')
            ),
            CONSTRAINT runs_spend_limit_valid CHECK (spend_limit_cents IS NULL OR spend_limit_cents BETWEEN 10 AND 5000),
            CONSTRAINT runs_model_and_limit_iff_api CHECK (
                (power = 'claude_app') = (model IS NULL) AND (power = 'claude_app') = (spend_limit_cents IS NULL)
            ),
            CONSTRAINT runs_routine_only_for_claude_app CHECK (routine_id IS NULL OR power = 'claude_app'),
            CONSTRAINT runs_reason_valid CHECK (
                reason IS NULL OR reason IN (
                    'missed', 'overlap', 'no_key', 'no_routine', 'routine_refused', 'key_refused', 'no_credit',
                    'rate_limited', 'unavailable', 'provider_trouble', 'declined', 'model_gone', 'budget',
                    'time_limit', 'unknown_start', 'ended_early', 'stop_unconfirmed', 'other'
                )
            ),
            CONSTRAINT runs_reason_iff_failed_or_timed_out CHECK (
                (reason IS NOT NULL) = (
                    state = 'failed' OR (state = 'stopped' AND reason IS NOT DISTINCT FROM 'time_limit')
                )
            ),
            CONSTRAINT runs_finished_at_iff_ended CHECK (
                (finished_at IS NULL) = (state IN ('starting', 'running', 'waiting'))
            ),
            CONSTRAINT runs_check_at_iff_live CHECK (
                (check_at IS NOT NULL) = (state IN ('starting', 'running', 'waiting'))
            ),
            CONSTRAINT runs_tries_not_negative CHECK (tries >= 0),
            CONSTRAINT runs_timed_out_only_with_a_stop CHECK (NOT timed_out OR stop_requested_at IS NOT NULL),
            CONSTRAINT runs_interrupts_only_after_a_stop CHECK (
                interrupts = 0 OR (interrupts > 0 AND stop_requested_at IS NOT NULL)
            ),
            CONSTRAINT runs_cost_not_negative CHECK (cost_cents IS NULL OR cost_cents >= 0)
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX runs_check_at_index ON runs (check_at) WHERE check_at IS NOT NULL")
        .statement()
        .await?;
    tx.query("CREATE INDEX runs_user_starts_at_index ON runs (user_id, starts_at)")
        .statement()
        .await?;

    Ok(())
}
