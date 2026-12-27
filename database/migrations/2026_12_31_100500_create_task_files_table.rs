use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r"CREATE TABLE task_files (
            id uuid PRIMARY KEY,
            task_id uuid NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
            drive_id text NOT NULL,
            name text NOT NULL,
            mime text NOT NULL,
            link text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT task_files_task_drive_unique UNIQUE (task_id, drive_id),
            CONSTRAINT task_files_name_length CHECK (char_length(name) BETWEEN 1 AND 300),
            CONSTRAINT task_files_link_on_google CHECK (link ~ '^https://([A-Za-z0-9-]+\.)*google\.com(/|$)')
        )",
    )
    .statement()
    .await?;

    Ok(())
}
