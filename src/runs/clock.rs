//! Slots: which days a plan falls on, and their moments. Pure, no database.

use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;

use crate::models::Repeats;

/// What a plan's days are worked out from.
#[derive(Clone, Copy, Debug)]
pub struct Schedule {
    pub first_on: Date,
    pub start_minute: i16,
    pub repeats: Repeats,
}

/// One start of a plan: the person's local day and the instant it falls on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub on: Date,
    pub at: Timestamp,
}

/// The first slot whose moment is after `after`, or `None` for a run that does not repeat and has started.
pub fn next_slot_after(schedule: &Schedule, zone: &TimeZone, after: Timestamp) -> laravel::Result<Option<Slot>> {
    let _ = (schedule, zone, after);
    super::not_built()
}

/// Every slot whose day lies in `from..=to`, in order.
pub fn slots_between(schedule: &Schedule, zone: &TimeZone, from: Date, to: Date) -> laravel::Result<Vec<Slot>> {
    let _ = (schedule, zone, from, to);
    super::not_built()
}

/// The instant of `minute` after local midnight on `date`. A skipped time moves later and a repeated one takes the
/// first (BR-RUN-11).
pub fn moment(date: Date, minute: i16, zone: &TimeZone) -> laravel::Result<Timestamp> {
    let _ = (date, minute, zone);
    super::not_built()
}
