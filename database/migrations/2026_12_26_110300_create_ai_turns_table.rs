use laravel::db::Transaction;

// One message and the answer to it. The unique index on running turns is what keeps a person to one answer at a
// time (BR-AGT-20); no code has to remember to check.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE ai_turns (
            id uuid PRIMARY KEY,
            chat_id uuid NOT NULL REFERENCES ai_chats (id) ON DELETE CASCADE,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            idempotency_key uuid NOT NULL,
            message text NOT NULL,
            context text NOT NULL DEFAULT '',
            status text NOT NULL DEFAULT 'running',
            activity text,
            parts jsonb NOT NULL DEFAULT '[]',
            messages jsonb NOT NULL DEFAULT '[]',
            notice_code text,
            provider text NOT NULL,
            model text NOT NULL,
            input_tokens bigint NOT NULL DEFAULT 0,
            output_tokens bigint NOT NULL DEFAULT 0,
            cache_read_tokens bigint NOT NULL DEFAULT 0,
            cache_write_tokens bigint NOT NULL DEFAULT 0,
            stop_requested boolean NOT NULL DEFAULT false,
            beat_at timestamptz NOT NULL DEFAULT now(),
            created_at timestamptz NOT NULL DEFAULT now(),
            finished_at timestamptz,
            CONSTRAINT ai_turns_user_key_unique UNIQUE (user_id, idempotency_key),
            CONSTRAINT ai_turns_message_length CHECK (char_length(message) BETWEEN 1 AND 4000),
            CONSTRAINT ai_turns_status_valid CHECK (status IN ('running', 'done', 'stopped', 'failed')),
            CONSTRAINT ai_turns_finished_at_iff_ended CHECK ((status = 'running') = (finished_at IS NULL)),
            CONSTRAINT ai_turns_provider_valid CHECK (provider IN ('anthropic', 'openai', 'google', 'local')),
            CONSTRAINT ai_turns_notice_code_valid CHECK (
                notice_code IS NULL OR notice_code IN (
                    'key_refused', 'no_credit', 'rate_limited', 'unavailable', 'declined', 'too_long',
                    'model_gone', 'no_key', 'step_limit', 'interrupted', 'other'
                )
            ),
            CONSTRAINT ai_turns_tokens_not_negative CHECK (
                input_tokens >= 0 AND output_tokens >= 0 AND cache_read_tokens >= 0 AND cache_write_tokens >= 0
            )
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE UNIQUE INDEX ai_turns_one_running_per_user ON ai_turns (user_id) WHERE status = 'running'")
        .statement()
        .await?;
    tx.query("CREATE INDEX ai_turns_chat_created_at_index ON ai_turns (chat_id, created_at)")
        .statement()
        .await?;

    Ok(())
}
