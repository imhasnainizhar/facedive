//! The day and the time at the end of what a person wrote.

use std::ops::RangeInclusive;

use laravel::prelude::*;
use laravel::time::Weekday;
use laravel::time::civil::{Date, DateTime};

pub(super) struct Parsed {
    pub title: String,
    pub due_on: Option<Date>,
    pub start_minute: Option<i16>,
}

/// `title [day] [[at] time]`, or with the time before the day: both count only at the end (BR-SLK-01).
pub(super) fn parse(text: &str, now: DateTime) -> laravel::Result<Parsed> {
    let today = now.date();
    let (rest, mut start_minute) = match split_time(text) {
        Some((rest, minute)) => (rest, Some(minute)),
        None => (text, None),
    };
    let (before, last) = split_last(rest);
    let (mut title, day) = match day_of(last, today)? {
        Some(day) => (before, Some(day)),
        None => (rest, None),
    };
    // "at 3pm tomorrow"
    if day.is_some()
        && start_minute.is_none()
        && let Some((before, minute)) = split_time(title)
    {
        (title, start_minute) = (before, Some(minute));
    }

    // A time alone is the next one to come. The minute it is now has not passed.
    let due_on = match (day, start_minute) {
        (None, Some(start)) if start < i16::from(now.hour()) * 60 + i16::from(now.minute()) => {
            Some(today.checked_add(1.days())?)
        }
        (None, Some(_)) => Some(today),
        (day, _) => day,
    };

    Ok(Parsed {
        title: title.to_owned(),
        due_on,
        start_minute,
    })
}

fn split_last(text: &str) -> (&str, &str) {
    text.rsplit_once(' ').unwrap_or(("", text))
}

/// The time at the end, and the text before it without the "at" that belongs to the time.
fn split_time(text: &str) -> Option<(&str, i16)> {
    let (mut rest, last) = split_last(text);
    let minute = match minute_of(last) {
        Some(minute) => minute,
        // "3 pm" is two words.
        None => {
            let (before, hour) = split_last(rest);
            rest = before;
            twelve_hour(hour, last)?
        }
    };
    let (before, at) = split_last(rest);

    Some((if at.eq_ignore_ascii_case("at") { before } else { rest }, minute))
}

/// `9:30`, `15:00`, `3pm` or `3:30pm`. `3:1`, `25:00`, `13pm` and `15:00pm` are words like any other.
fn minute_of(word: &str) -> Option<i16> {
    if let Some(at) = word.len().checked_sub(2).filter(|at| word.is_char_boundary(*at))
        && let Some(minute) = twelve_hour(&word[..at], &word[at..])
    {
        return Some(minute);
    }
    let (hour, minute) = word.split_once(':')?;

    Some(number(hour, 1..=2, 0..=23)? * 60 + number(minute, 2..=2, 0..=59)?)
}

/// `3` or `3:30` on the twelve-hour clock, where 12 comes before 1.
fn twelve_hour(time: &str, half: &str) -> Option<i16> {
    let noon = match half.to_ascii_lowercase().as_str() {
        "am" => 0,
        "pm" => 12,
        _ => return None,
    };
    let (hour, minute) = time.split_once(':').unwrap_or((time, "00"));

    Some((number(hour, 1..=2, 1..=12)? % 12 + noon) * 60 + number(minute, 2..=2, 0..=59)?)
}

fn number(text: &str, length: RangeInclusive<usize>, range: RangeInclusive<i16>) -> Option<i16> {
    let digits = length.contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());

    text.parse().ok().filter(|number| digits && range.contains(number))
}

/// A weekday is the next one after today, so "friday" said on a Friday is a week away.
fn day_of(word: &str, today: Date) -> laravel::Result<Option<Date>> {
    let weekday = match word.to_lowercase().as_str() {
        "today" => return Ok(Some(today)),
        "tomorrow" => return Ok(Some(today.checked_add(1.days())?)),
        "monday" | "mon" => Weekday::Monday,
        "tuesday" | "tues" | "tue" => Weekday::Tuesday,
        "wednesday" | "weds" | "wed" => Weekday::Wednesday,
        "thursday" | "thurs" | "thur" | "thu" => Weekday::Thursday,
        "friday" | "fri" => Weekday::Friday,
        "saturday" | "sat" => Weekday::Saturday,
        "sunday" | "sun" => Weekday::Sunday,
        _ => return Ok(None),
    };

    Ok(Some(today.nth_weekday(1, weekday)?))
}
