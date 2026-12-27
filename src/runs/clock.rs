//! Slots: which days a plan falls on, and their moments. Pure, no database.

use laravel::time::civil::Date;
use laravel::time::tz::{AmbiguousOffset, TimeZone};
use laravel::time::{Timestamp, ToSpan, Weekday};

use crate::models::{Repeats, RunPlan};

/// What a plan's days are worked out from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schedule {
    pub first_on: Date,
    pub start_minute: i16,
    pub repeats: Repeats,
}

impl From<&RunPlan> for Schedule {
    fn from(plan: &RunPlan) -> Self {
        Self {
            first_on: plan.first_on,
            start_minute: plan.start_minute,
            repeats: plan.repeats,
        }
    }
}

/// One start of a plan: the person's local day and the instant it falls on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub on: Date,
    pub at: Timestamp,
}

/// The first slot of the plan, past or not. A weekday plan whose first day is a weekend starts on the Monday.
pub fn first_slot(schedule: &Schedule, zone: &TimeZone) -> laravel::Result<Slot> {
    let on = day_on_or_after(schedule, schedule.first_on)?.unwrap_or(schedule.first_on);

    slot_on(schedule, zone, on)
}

/// The first slot whose moment is after `after`, or `None` for a run that does not repeat and has started.
pub fn next_slot_after(schedule: &Schedule, zone: &TimeZone, after: Timestamp) -> laravel::Result<Option<Slot>> {
    // A moment is on its own day or a day later at most, so one day back is enough to not miss a slot.
    let local = after.to_zoned_datetime(zone.clone()).date();
    let mut day = day_on_or_after(schedule, local.checked_sub(1.days())?)?;

    while let Some(on) = day {
        let slot = slot_on(schedule, zone, on)?;
        if slot.at > after {
            return Ok(Some(slot));
        }
        day = day_on_or_after(schedule, on.checked_add(1.days())?)?;
    }

    Ok(None)
}

/// Every slot whose day lies in `from..=to`, in order.
pub fn slots_between(schedule: &Schedule, zone: &TimeZone, from: Date, to: Date) -> laravel::Result<Vec<Slot>> {
    let mut slots = Vec::new();
    let mut day = day_on_or_after(schedule, from)?;

    while let Some(on) = day.filter(|on| *on <= to) {
        slots.push(slot_on(schedule, zone, on)?);
        day = day_on_or_after(schedule, on.checked_add(1.days())?)?;
    }

    Ok(slots)
}

pub fn falls_on(schedule: &Schedule, day: Date) -> laravel::Result<bool> {
    Ok(day_on_or_after(schedule, day)? == Some(day))
}

/// The moments the local days `from..=to` begin and end; the end belongs to the next day.
pub fn span(from: Date, to: Date, zone: &TimeZone) -> laravel::Result<(Timestamp, Timestamp)> {
    Ok((moment(from, 0, zone)?, moment(to.checked_add(1.days())?, 0, zone)?))
}

/// The instant of `minute` after local midnight on `date`. A skipped time moves to the first minute after the skip
/// and a repeated one takes the first (BR-RUN-11).
pub fn moment(date: Date, minute: i16, zone: &TimeZone) -> laravel::Result<Timestamp> {
    let local = date.at((minute / 60) as i8, (minute % 60) as i8, 0, 0);
    let ambiguous = zone.to_ambiguous_timestamp(local);
    let earlier = ambiguous.earlier()?;

    if let AmbiguousOffset::Gap { .. } = ambiguous.offset() {
        // `earlier` lies before the jump, and the next change of the zone is the jump itself.
        return match zone.following(earlier).next() {
            Some(jump) => Ok(jump.timestamp()),
            None => Ok(ambiguous.later()?),
        };
    }

    Ok(earlier)
}

fn slot_on(schedule: &Schedule, zone: &TimeZone, on: Date) -> laravel::Result<Slot> {
    Ok(Slot {
        on,
        at: moment(on, schedule.start_minute, zone)?,
    })
}

/// The first day of the plan that is `day` or later; `None` when a run that does not repeat is behind it.
fn day_on_or_after(schedule: &Schedule, day: Date) -> laravel::Result<Option<Date>> {
    let day = day.max(schedule.first_on);

    Ok(match schedule.repeats {
        Repeats::Never => (day == schedule.first_on).then_some(day),
        Repeats::Daily => Some(day),
        Repeats::Weekdays => Some(match day.weekday() {
            Weekday::Saturday => day.checked_add(2.days())?,
            Weekday::Sunday => day.checked_add(1.days())?,
            _ => day,
        }),
        Repeats::Weekly => {
            let behind = i64::from(schedule.first_on.until(day)?.get_days()) % 7;
            Some(if behind == 0 {
                day
            } else {
                day.checked_add((7 - behind).days())?
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;

    use super::*;

    fn zone(name: &str) -> TimeZone {
        TimeZone::get(name).expect("a known zone")
    }

    fn schedule(first_on: Date, start_minute: i16, repeats: Repeats) -> Schedule {
        Schedule {
            first_on,
            start_minute,
            repeats,
        }
    }

    fn at(text: &str) -> Timestamp {
        text.parse().expect("a timestamp")
    }

    #[test]
    fn a_weekday_plan_that_starts_on_a_weekend_first_falls_on_monday() {
        // 2027-01-02 is a Saturday.
        let plan = schedule(date(2027, 1, 2), 540, Repeats::Weekdays);
        let days: Vec<Date> = slots_between(&plan, &TimeZone::UTC, date(2027, 1, 1), date(2027, 1, 12))
            .unwrap()
            .iter()
            .map(|slot| slot.on)
            .collect();

        assert_eq!(
            days,
            [
                date(2027, 1, 4),
                date(2027, 1, 5),
                date(2027, 1, 6),
                date(2027, 1, 7),
                date(2027, 1, 8),
                date(2027, 1, 11),
                date(2027, 1, 12)
            ]
        );
        assert_eq!(first_slot(&plan, &TimeZone::UTC).unwrap().on, date(2027, 1, 4));
    }

    #[test]
    fn a_weekly_plan_keeps_its_day_across_a_clock_change() {
        // New York turns clocks forward on 2027-03-14; a Monday 09:00 plan stays at 09:00 local on both sides.
        let plan = schedule(date(2027, 3, 8), 540, Repeats::Weekly);
        let slots = slots_between(&plan, &zone("America/New_York"), date(2027, 3, 1), date(2027, 3, 23)).unwrap();

        assert_eq!(
            slots.iter().map(|slot| (slot.on, slot.at)).collect::<Vec<_>>(),
            [
                (date(2027, 3, 8), at("2027-03-08T14:00:00Z")),
                (date(2027, 3, 15), at("2027-03-15T13:00:00Z")),
                (date(2027, 3, 22), at("2027-03-22T13:00:00Z")),
            ]
        );
    }

    #[test]
    fn a_skipped_time_starts_at_the_first_minute_after_the_skip_and_a_repeated_one_once() {
        let new_york = zone("America/New_York");

        // 02:30 on 2027-03-14 does not exist: the clock jumps from 02:00 to 03:00.
        assert_eq!(
            moment(date(2027, 3, 14), 150, &new_york).unwrap(),
            at("2027-03-14T07:00:00Z")
        );
        // 01:30 on 2027-11-07 happens twice; the first one counts.
        assert_eq!(
            moment(date(2027, 11, 7), 90, &new_york).unwrap(),
            at("2027-11-07T05:30:00Z")
        );

        let daily = schedule(date(2027, 11, 7), 90, Repeats::Daily);
        let slots = slots_between(&daily, &new_york, date(2027, 11, 7), date(2027, 11, 7)).unwrap();
        assert_eq!(slots.len(), 1);
    }

    #[test]
    fn the_next_slot_is_the_first_after_the_moment_and_a_single_run_has_none_after_it() {
        let daily = schedule(date(2027, 1, 4), 540, Repeats::Daily);

        let slot = next_slot_after(&daily, &TimeZone::UTC, at("2027-01-04T09:00:00Z"))
            .unwrap()
            .unwrap();
        assert_eq!((slot.on, slot.at), (date(2027, 1, 5), at("2027-01-05T09:00:00Z")));

        let once = schedule(date(2027, 1, 4), 540, Repeats::Never);
        assert_eq!(
            next_slot_after(&once, &TimeZone::UTC, at("2027-01-04T08:59:59Z"))
                .unwrap()
                .map(|slot| slot.on),
            Some(date(2027, 1, 4))
        );
        assert_eq!(
            next_slot_after(&once, &TimeZone::UTC, at("2027-01-04T09:00:00Z")).unwrap(),
            None
        );
    }

    #[test]
    fn a_zone_ahead_of_utc_finds_the_slot_of_its_own_day() {
        // 23:30 on the 4th in Auckland (UTC+13 in January) is 10:30 UTC on the 4th; asking at 11:00 UTC is already the 5th there.
        let daily = schedule(date(2027, 1, 4), 1410, Repeats::Daily);
        let auckland = zone("Pacific/Auckland");

        let slot = next_slot_after(&daily, &auckland, at("2027-01-04T11:00:00Z"))
            .unwrap()
            .unwrap();
        assert_eq!(slot.on, date(2027, 1, 5));
    }
}
