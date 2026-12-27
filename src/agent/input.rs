//! Reading the dates and times a model writes.

use laravel::time::civil::Date;

use crate::agent::refusal::refuse;

pub fn day(text: &str) -> laravel::Result<Date> {
    text.trim().parse().map_err(|_| {
        refuse(format!(
            "\"{text}\" is not a date: write it as YYYY-MM-DD, like 2026-12-29."
        ))
    })
}

pub fn minute_of_day(text: &str) -> laravel::Result<i16> {
    let not_a_time = || refuse(format!("\"{text}\" is not a time: write it as HH:MM, like 09:30."));
    let (hours, minutes) = text.trim().split_once(':').ok_or_else(not_a_time)?;
    let (hours, minutes): (i16, i16) = (
        hours.parse().map_err(|_| not_a_time())?,
        minutes.parse().map_err(|_| not_a_time())?,
    );

    if !(0..24).contains(&hours) || !(0..60).contains(&minutes) {
        return Err(not_a_time());
    }

    Ok(hours * 60 + minutes)
}
