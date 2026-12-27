use laravel::db::Transaction;

// `turn_id` is set null, not cascaded: deleting a chat takes its turns, not what was learned from them. The foreign key
// on (user_id, turn_id) keeps a memory to the turns of its own person.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query("CREATE UNIQUE INDEX IF NOT EXISTS ai_turns_user_id_id_unique ON ai_turns (user_id, id)")
        .statement()
        .await?;

    tx.query(
        "CREATE TABLE memories (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            key uuid,
            kind text NOT NULL,
            text text NOT NULL,
            happened_on date,
            source text NOT NULL,
            turn_id uuid,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT memories_user_key_unique UNIQUE (user_id, key),
            CONSTRAINT memories_turn_of_the_person FOREIGN KEY (user_id, turn_id)
                REFERENCES ai_turns (user_id, id) ON DELETE SET NULL (turn_id),
            CONSTRAINT memories_kind_valid CHECK (kind IN ('preference', 'episode')),
            CONSTRAINT memories_happened_on_iff_episode CHECK ((kind = 'episode') = (happened_on IS NOT NULL)),
            CONSTRAINT memories_text_length CHECK (char_length(text) BETWEEN 1 AND 300),
            CONSTRAINT memories_source_valid CHECK (source IN ('chat', 'person'))
        )",
    )
    .statement()
    .await?;

    Ok(())
}
