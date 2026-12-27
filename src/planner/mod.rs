//! The person's own calendar: their zone, their month, their week, and the trash.

mod done;
pub mod events;
pub mod files;
pub(crate) mod synced;
pub mod tasks;
mod trash;

use laravel::str::Uuid;
use laravel::time::civil::{Date, date};
use laravel::time::tz::TimeZone;
use laravel::time::{Dates, Timestamp, ToSpan, ZonedDateTime};

use crate::http::payloads::LimitPayload;
use crate::models::{TaskCreation, User};

pub use done::{DoneCursor, DonePage};
pub use trash::{TRASH_DAYS, purge_trash, trash_cutoff};

/// The longest title of a task, an event or a run.
pub const TITLE_MAX: usize = 200;

/// New tasks a Basic person may create in one calendar month (BR-TSK-08).
pub const MONTHLY_LIMIT: u32 = 50;

/// The first and last day the calendar covers. Browsers read years below 100 as 19xx, and dates end at 9999.
const FIRST_DAY: Date = date(1900, 1, 1);
const LAST_DAY: Date = date(2199, 12, 31);

/// What people read when a date is refused for lying outside the calendar.
pub const OUTSIDE_CALENDAR: &str = "Choose a date from 1900 to 2199.";

pub fn in_calendar(day: Date) -> bool {
    (FIRST_DAY..=LAST_DAY).contains(&day)
}

/// A minute of the day as `HH:MM`.
pub fn clock(minute: impl Into<i32>) -> String {
    let minute = minute.into();

    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// A change as it was and as it is now, for callers that must record or undo it.
pub struct Edited<T> {
    pub before: T,
    pub after: T,
}

/// A malformed id is the same 404 as an unknown one (BR-ACC-08).
pub fn parse_id(id: &str) -> laravel::Result<Uuid> {
    id.parse().map_err(|_| laravel::abort(404))
}

pub fn zone(user: &User) -> TimeZone {
    TimeZone::get(&user.timezone).unwrap_or(TimeZone::UTC)
}

pub fn local_now(user: &User) -> ZonedDateTime {
    laravel::now().timestamp().to_zoned_datetime(zone(user))
}

/// `YYYY-MM` of the person's own month right now.
pub fn local_month(user: &User) -> String {
    local_now(user).format("%Y-%m")
}

pub async fn used_in_month(user: &User, month: &str) -> laravel::Result<u32> {
    let used = TaskCreation::query()
        .filter(TaskCreation::user_id.eq(user.id))
        .filter(TaskCreation::created_on_local_month.eq(month))
        .count()
        .await?;

    Ok(u32::try_from(used).unwrap_or(u32::MAX))
}

/// `None` when limits are off for this person (BR-ACC-02).
pub async fn limit_for(user: &User) -> laravel::Result<Option<LimitPayload>> {
    if !user.limits_on() {
        return Ok(None);
    }

    Ok(Some(LimitPayload {
        used: used_in_month(user, &local_month(user)).await?,
        max: MONTHLY_LIMIT,
    }))
}

/// A Monday-to-Sunday week.
pub struct Week {
    pub start: Date,
}

impl Week {
    pub fn containing(date: Date) -> laravel::Result<Self> {
        let back = i64::from(date.weekday().to_monday_zero_offset());

        Ok(Self {
            start: date.checked_sub(back.days())?,
        })
    }

    pub fn end(&self) -> laravel::Result<Date> {
        Ok(self.start.checked_add(6.days())?)
    }

    /// The instants the week begins and ends at, on the person's own clock.
    pub fn instants(&self, zone: &TimeZone) -> laravel::Result<(Timestamp, Timestamp)> {
        let next_monday = self.start.checked_add(7.days())?;

        Ok((
            self.start.to_zoned_datetime(zone.clone())?.timestamp(),
            next_monday.to_zoned_datetime(zone.clone())?.timestamp(),
        ))
    }
}
