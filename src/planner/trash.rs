//! Deleted tasks and events stay restorable for a while, then go for good (BR-TSK-12).

use laravel::prelude::*;
use laravel::schedule::{self, Schedule};
use laravel::time::{Timestamp, ToSpan};

use crate::models::{Event, GoogleAccount, PendingPush, Task};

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
    // A deletion that Google has not had yet waits for it: without the row, the next sync would bring the event back.
    let connected = GoogleAccount::query().select_column(GoogleAccount::user_id);
    Event::query()
        .filter(Event::deleted_at.lt(cutoff))
        .filter(Event::push.is_null() | Event::push.ne(PendingPush::Delete) | Event::user_id.is_not_in(connected))
        .delete()
        .await?;

    Ok(())
}
