use laravel::db::Transaction;

// The Claude agent and environment made once for a person and a model, and reused by every run. `revision` goes up
// when our design of the agent changes, so a row of an older design is never used again.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE run_agents (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            model text NOT NULL,
            revision integer NOT NULL,
            agent_id text NOT NULL,
            environment_id text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT run_agents_user_model_revision_unique UNIQUE (user_id, model, revision)
        )",
    )
    .statement()
    .await?;

    Ok(())
}
