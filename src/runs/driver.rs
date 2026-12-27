//! Claim and step: the only code that starts, follows and stops a run.

use crate::models::{Run, User};

/// One tick: claims the plans whose `next_at` has passed, then moves every live run whose `check_at` has passed one step.
pub async fn tick() -> laravel::Result<()> {
    super::not_built()
}

/// Asks for a live run to stop; also answers for a run that already ended. The next steps send the interrupt.
pub async fn request_stop(user: &User, id: &str) -> laravel::Result<Run> {
    let _ = (user, id);
    super::not_built()
}
