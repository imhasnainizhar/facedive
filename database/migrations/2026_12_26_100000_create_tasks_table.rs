use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE tasks (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            title text NOT NULL,
            status text NOT NULL,
            done_at timestamptz,
            due_on date,
            start_minute smallint,
            duration_minutes smallint,
            tag text,
            deleted_at timestamptz,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT tasks_title_length CHECK (char_length(title) BETWEEN 1 AND 200),
            CONSTRAINT tasks_status_valid CHECK (status IN ('todo', 'done')),
            CONSTRAINT tasks_done_at_iff_done CHECK ((status = 'done') = (done_at IS NOT NULL)),
            CONSTRAINT tasks_start_minute_range CHECK (start_minute BETWEEN 0 AND 1435),
            CONSTRAINT tasks_start_minute_needs_due_on CHECK (start_minute IS NULL OR due_on IS NOT NULL),
            CONSTRAINT tasks_duration_range CHECK (duration_minutes BETWEEN 5 AND 1440),
            CONSTRAINT tasks_duration_iff_start CHECK ((start_minute IS NULL) = (duration_minutes IS NULL)),
            CONSTRAINT tasks_ends_by_midnight CHECK (start_minute + duration_minutes <= 1440),
            CONSTRAINT tasks_tag_valid CHECK (tag IS NULL OR tag IN ('work', 'personal', 'admin', 'health'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX tasks_user_due_on_index ON tasks (user_id, due_on) WHERE deleted_at IS NULL")
        .statement()
        .await?;
    tx.query("CREATE INDEX tasks_user_status_due_on_index ON tasks (user_id, status, due_on) WHERE deleted_at IS NULL")
        .statement()
        .await?;

    Ok(())
}
