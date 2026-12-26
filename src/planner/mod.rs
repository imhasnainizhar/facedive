//! The person's own calendar: their zone, their month, their week, and the 30-day trash.

mod trash;

use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{Dates, Timestamp, ToSpan, ZonedDateTime};

use crate::http::payloads::LimitPayload;
use crate::models::{TaskCreation, User};

pub use trash::{purge_trash, trash_cutoff};

/// New tasks a Basic person may create in one calendar month (BR-TSK-08).
pub const MONTHLY_LIMIT: u32 = 50;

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

pub async fn used_this_month(user: &User) -> laravel::Result<u32> {
    let used = TaskCreation::query()
        .filter(TaskCreation::user_id.eq(user.id))
        .filter(TaskCreation::created_on_local_month.eq(local_month(user)))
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
        used: used_this_month(user).await?,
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
