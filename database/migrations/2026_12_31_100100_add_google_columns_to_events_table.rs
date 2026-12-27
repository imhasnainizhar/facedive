use laravel::db::Transaction;

// "An all-day event starts and ends at midnight in the person's zone" reads the zone from `users`, which a CHECK cannot,
// so a trigger holds it. It looks only when a row becomes all-day or its moments change: after a person changes their
// zone, rows written for the old one can still be deleted or marked. Where the clocks skip midnight, the day's first
// moment counts.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE events
            ADD COLUMN google_id text,
            ADD COLUMN google_etag text,
            ADD COLUMN google_link text,
            ADD COLUMN all_day boolean NOT NULL DEFAULT false,
            ADD COLUMN editable boolean NOT NULL DEFAULT true,
            ADD COLUMN read_only_why text,
            ADD COLUMN push text,
            ADD COLUMN push_tries smallint NOT NULL DEFAULT 0,
            ADD COLUMN tried_at timestamptz,
            ADD CONSTRAINT events_user_google_unique UNIQUE (user_id, google_id),
            ADD CONSTRAINT events_read_only_why_valid CHECK (
                read_only_why IS NULL
                OR (NOT editable AND read_only_why IN ('repeats', 'guests', 'not_yours', 'birthday'))
            ),
            ADD CONSTRAINT events_push_valid CHECK (push IS NULL OR push IN ('create', 'change', 'delete')),
            ADD CONSTRAINT events_push_tries_not_negative CHECK (push_tries >= 0)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE FUNCTION events_all_day_at_midnight() RETURNS trigger LANGUAGE plpgsql AS $$
        DECLARE
            zone text;
        BEGIN
            IF TG_OP = 'UPDATE' THEN
                IF (NEW.all_day, NEW.starts_at, NEW.ends_at, NEW.user_id)
                    IS NOT DISTINCT FROM (OLD.all_day, OLD.starts_at, OLD.ends_at, OLD.user_id) THEN
                    RETURN NEW;
                END IF;
            END IF;

            SELECT timezone INTO zone FROM users WHERE id = NEW.user_id;

            IF EXISTS (
                SELECT FROM unnest(ARRAY[NEW.starts_at, NEW.ends_at]) AS moment
                WHERE (moment AT TIME ZONE zone)::time <> '00:00'
                    AND moment <> date_trunc('day', moment AT TIME ZONE zone) AT TIME ZONE zone
            ) THEN
                RAISE EXCEPTION USING
                    ERRCODE = 'check_violation',
                    CONSTRAINT = 'events_all_day_at_midnight',
                    MESSAGE = 'events_all_day_at_midnight: an all-day event starts and ends at midnight';
            END IF;

            RETURN NEW;
        END
        $$",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TRIGGER events_all_day_at_midnight BEFORE INSERT OR UPDATE ON events
            FOR EACH ROW WHEN (NEW.all_day) EXECUTE FUNCTION events_all_day_at_midnight()",
    )
    .statement()
    .await?;

    Ok(())
}
