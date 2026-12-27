use laravel::db::Transaction;

// A drafted block the person has not kept yet. It takes the same titles, times and tags as a task, so accepting one
// can never be refused by the tasks table.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE suggestions (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            turn_id uuid NOT NULL REFERENCES ai_turns (id) ON DELETE CASCADE,
            task_id uuid REFERENCES tasks (id) ON DELETE CASCADE,
            title text NOT NULL,
            due_on date NOT NULL,
            start_minute smallint NOT NULL,
            duration_minutes smallint NOT NULL,
            tag text,
            why text NOT NULL,
            state text NOT NULL DEFAULT 'open',
            change_id uuid REFERENCES ai_changes (id) ON DELETE SET NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT suggestions_title_length CHECK (char_length(title) BETWEEN 1 AND 200),
            CONSTRAINT suggestions_start_minute_range CHECK (start_minute BETWEEN 0 AND 1435),
            CONSTRAINT suggestions_duration_range CHECK (duration_minutes BETWEEN 5 AND 1440),
            CONSTRAINT suggestions_ends_by_midnight CHECK (start_minute + duration_minutes <= 1440),
            CONSTRAINT suggestions_tag_valid CHECK (tag IS NULL OR tag IN ('work', 'personal', 'admin', 'health')),
            CONSTRAINT suggestions_why_length CHECK (char_length(why) BETWEEN 1 AND 120),
            CONSTRAINT suggestions_state_valid CHECK (state IN ('open', 'accepted', 'dismissed'))
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX suggestions_one_open_per_task ON suggestions (user_id, task_id) WHERE state = 'open'",
    )
    .statement()
    .await?;
    tx.query("CREATE INDEX suggestions_user_due_on_index ON suggestions (user_id, due_on)")
        .statement()
        .await?;

    Ok(())
}
