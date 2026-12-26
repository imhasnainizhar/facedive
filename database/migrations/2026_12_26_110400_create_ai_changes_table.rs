use laravel::db::Transaction;

// `item_id` has no foreign key: it points at a task or an event, and a change outlives a purged item.
// `before` and `after` hold only the fields the change touched (agent.md, "Undo compares fields").
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE ai_changes (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            turn_id uuid NOT NULL REFERENCES ai_turns (id) ON DELETE CASCADE,
            position integer NOT NULL,
            action text NOT NULL,
            item_kind text NOT NULL,
            item_id uuid NOT NULL,
            title text NOT NULL,
            detail text NOT NULL,
            before jsonb,
            after jsonb,
            state text NOT NULL,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT ai_changes_turn_position_unique UNIQUE (turn_id, position),
            CONSTRAINT ai_changes_action_valid CHECK (action IN ('add', 'edit', 'delete')),
            CONSTRAINT ai_changes_item_kind_valid CHECK (item_kind IN ('task', 'event')),
            CONSTRAINT ai_changes_state_valid CHECK (state IN ('asked', 'applied', 'undone', 'kept')),
            CONSTRAINT ai_changes_asked_and_kept_only_for_delete CHECK (
                state NOT IN ('asked', 'kept') OR action = 'delete'
            )
        )",
    )
    .statement()
    .await?;

    Ok(())
}
