//! Push our waiting changes, then pull what changed: who is due, and what wins.

/// One tick: every account whose `sync_at` has passed.
pub async fn tick() -> laravel::Result<()> {
    Ok(())
}
