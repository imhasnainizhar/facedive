use laravel::db::Transaction;

// One sentence Facedive knows about a person. A chat that goes takes its turns, not what was learned from them.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE memories (
            id uuid PRIMARY KEY,
            user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            kind text NOT NULL,
            text text NOT NULL,
            happened_on date,
            source text NOT NULL,
            turn_id uuid REFERENCES ai_turns (id) ON DELETE SET NULL,
            own boolean NOT NULL DEFAULT false,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now(),
            CONSTRAINT memories_kind_valid CHECK (kind IN ('preference', 'episode')),
            CONSTRAINT memories_happened_on_iff_episode CHECK ((kind = 'episode') = (happened_on IS NOT NULL)),
            CONSTRAINT memories_text_length CHECK (char_length(text) BETWEEN 1 AND 300),
            CONSTRAINT memories_source_valid CHECK (source IN ('chat', 'person'))
        )",
    )
    .statement()
    .await?;

    tx.query("CREATE INDEX memories_user_index ON memories (user_id)")
        .statement()
        .await?;

    Ok(())
}
