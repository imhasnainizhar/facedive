//! Deleted tasks and events stay restorable for a while, then go for good (BR-TSK-12).

use laravel::prelude::*;
use laravel::schedule::{self, Schedule};
use laravel::time::{Timestamp, ToSpan};

use crate::models::{Event, Task};

/// How long something deleted can still be restored.
pub const TRASH_DAYS: i64 = 30;

pub fn trash_cutoff() -> Timestamp {
    laravel::now().minus(TRASH_DAYS.days()).timestamp()
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(purge_trash).daily();
}

pub async fn purge_trash() -> laravel::Result<()> {
    let cutoff = trash_cutoff();

    Task::query().filter(Task::deleted_at.lt(cutoff)).delete().await?;
    Event::query().filter(Event::deleted_at.lt(cutoff)).delete().await?;

    Ok(())
}
