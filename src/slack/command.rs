//! Adding tasks: the slash command and the message shortcut. Everything Slack sends is data.

use std::ops::RangeInclusive;

use laravel::db;
use laravel::http::client::reqwest::Url;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::uuid7;
use laravel::time::Weekday;
use laravel::time::civil::{Date, DateTime};
use serde::Deserialize;

use super::{escape, link};
use crate::config::integrations::Integrations;
use crate::models::{SlackReceipt, User};
use crate::outbound::client;
use crate::planner;
use crate::planner::tasks::{self, Creation, NewTask};

/// The `callback_id` of the shortcut in docs/setup/slack-app.yaml.
const SHORTCUT: &str = "add_to_facedive";
const TITLE_LENGTH: usize = 200;
const LAST_START: i16 = 23 * 60 + 55;
const USAGE: &str = "Write what to do, and a day and time if it has one: `/facedive buy milk tomorrow 15:00`";

/// Who asks, and Slack's id for this one request.
struct Sender<'a> {
    team_id: &'a str,
    user_id: &'a str,
    trigger_id: &'a str,
}

/// Answers `/facedive ...` with the text for the person who typed it.
pub async fn typed(body: &[u8]) -> laravel::Result<String> {
    let form = form(body);
    let field = |name: &str| {
        form.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let sender = Sender {
        team_id: field("team_id").or_abort(400)?,
        user_id: field("user_id").or_abort(400)?,
        trigger_id: field("trigger_id").or_abort(400)?,
    };
    let text = plain(field("text").unwrap_or_default());

    let Some(user) = person(&sender).await? else {
        return Ok(how_to_connect());
    };
    if user.limits_on() {
        return Ok(not_added("Slack is part of Pro.", &text));
    }

    let Parsed {
        title,
        due_on,
        start_minute,
    } = parse(&text, planner::local_now(&user).datetime())?;
    if title.is_empty() {
        return Ok(USAGE.to_owned());
    }
    if title.chars().count() > TITLE_LENGTH {
        return Ok(not_added("A task has at most 200 characters.", &text));
    }
    if start_minute.is_some_and(|start| start > LAST_START) {
        return Ok(not_added("A task starts at 23:55 at the latest.", &text));
    }

    add(&user, sender.trigger_id, title, due_on, start_minute).await
}

/// What "Add to Facedive" sends, as far as we read it (BR-SLK-05).
#[derive(Deserialize)]
struct Shortcut {
    trigger_id: String,
    response_url: String,
    message: Message,
    user: Named,
    channel: Named,
    team: Team,
}

#[derive(Deserialize)]
struct Message {
    ts: String,
    text: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    id: String,
}

#[derive(Deserialize)]
struct Team {
    id: String,
    domain: String,
}

/// An answer to a shortcut, which Slack takes at the address it gave and not in the response.
pub struct Reply {
    url: String,
    text: String,
}

/// Makes a task from the message a person pointed at. `None` for any other interaction.
pub async fn pointed_at(body: &[u8]) -> laravel::Result<Option<Reply>> {
    let form = form(body);
    let payload = form.iter().find(|(key, _)| key == "payload").or_abort(400)?;
    let payload: serde_json::Value = serde_json::from_str(&payload.1).map_err(|_| laravel::abort(400))?;
    if payload["type"] != "message_action" || payload["callback_id"] != SHORTCUT {
        return Ok(None);
    }
    let shortcut: Shortcut = serde_json::from_value(payload).map_err(|_| laravel::abort(400))?;

    Ok(Some(Reply {
        text: add_message(&shortcut).await?,
        url: shortcut.response_url,
    }))
}

async fn add_message(shortcut: &Shortcut) -> laravel::Result<String> {
    let sender = Sender {
        team_id: &shortcut.team.id,
        user_id: &shortcut.user.id,
        trigger_id: &shortcut.trigger_id,
    };
    let Some(user) = person(&sender).await? else {
        return Ok(how_to_connect());
    };

    let text = shortcut.message.text.as_deref().unwrap_or_default();
    let Some(first_line) = text.lines().map(plain).find(|line| !line.is_empty()) else {
        return Ok("This message has no text to make a task from.".to_owned());
    };
    if user.limits_on() {
        return Ok(not_added("Slack is part of Pro.", &first_line));
    }

    let link = message_link(shortcut);
    let title = format!("{} {link}", cut(&first_line, TITLE_LENGTH - 1 - link.chars().count()));

    add(&user, &shortcut.trigger_id, title, None, None).await
}

impl Reply {
    pub async fn send(self) -> laravel::Result<()> {
        let config = laravel::config();
        let stand_in = config.section::<Integrations>().slack_stand_in();
        let is_slack = self.url.starts_with("https://hooks.slack.com/")
            || stand_in.is_some_and(|stand_in| self.url.starts_with(stand_in));
        if !is_slack {
            return Ok(());
        }

        client()
            .post(&self.url)
            .redact_url()
            .json(private(&self.text))
            .timeout(10.seconds())
            .ensure_successful()
            .await?;

        Ok(())
    }
}

/// A message only the person who asked sees.
pub fn private(text: &str) -> serde_json::Value {
    serde_json::json!({ "response_type": "ephemeral", "text": text })
}

async fn person(sender: &Sender<'_>) -> laravel::Result<Option<User>> {
    link::person(sender.team_id, sender.user_id).await
}

fn how_to_connect() -> String {
    format!(
        "Connect Slack to your Facedive account first: {}",
        laravel::url::to("/settings/connections")
    )
}

/// Why nothing was added, with what the person wrote, so it is not lost (BH-TSK-10).
fn not_added(why: &str, text: &str) -> String {
    format!("{why} Not added: {}", escape(text))
}

/// The task and Slack's id for the request are stored together, so a request sent twice makes one task (BR-SLK-06).
async fn add(
    user: &User,
    trigger_id: &str,
    title: String,
    due_on: Option<Date>,
    start_minute: Option<i16>,
) -> laravel::Result<String> {
    let task = NewTask {
        key: uuid7(),
        title,
        due_on,
        start_minute,
        // The usual hour, or what is left of the day.
        duration_minutes: start_minute.map(|start| (24 * 60 - start).min(60)),
        tag: None,
    };

    let added = db::transaction(async |_| {
        if SlackReceipt::find(trigger_id).await?.is_some() {
            return Ok(true);
        }
        let task = match tasks::create(user, &task).await? {
            Creation::Created(task) | Creation::Repeated(task) => task,
            Creation::AtLimit => return Ok(false),
        };
        create!(SlackReceipt {
            key: trigger_id,
            task_id: task.id,
            created_at: laravel::now().timestamp(),
        })
        .await?;

        Ok(true)
    })
    .await;

    match added {
        Ok(false) => return Ok(not_added(&format!("{}.", tasks::limit_message()), &task.title)),
        // The same request arrived twice at once, and the other one made the task.
        Err(error) if !db::is_unique_violation(&error) => return Err(error),
        _ => {}
    }

    let day = due_on.map(|day| day.format(", %A %-d %B")).unwrap_or_default();
    let time = start_minute
        .map(|start| format!(" at {:02}:{:02}", start / 60, start % 60))
        .unwrap_or_default();

    Ok(format!("Added: {}{day}{time}", escape(&task.title)))
}

struct Parsed {
    title: String,
    due_on: Option<Date>,
    start_minute: Option<i16>,
}

/// `title [day] [[at] time]`: a day and a time count only at the end (BR-SLK-01).
fn parse(text: &str, now: DateTime) -> laravel::Result<Parsed> {
    let today = now.date();
    let (rest, start_minute) = match split_time(text) {
        Some((rest, minute)) => (rest, Some(minute)),
        None => (text, None),
    };
    let (before, last) = split_last(rest);
    let (title, day) = match day_of(last, today)? {
        Some(day) => (before, Some(day)),
        None => (rest, None),
    };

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

/// The fields of a form body. The address of the request is not signed, so nothing is read from there.
fn form(body: &[u8]) -> Vec<(String, String)> {
    let mut url = Url::parse("form:/").expect("a constant address");
    url.set_query(Some(&String::from_utf8_lossy(body)));

    url.query_pairs().into_owned().collect()
}

/// Slack's text as people read it: `<address|label>` is its label, the escaped signs are signs again, and every gap is
/// one space.
fn plain(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('<') {
        shown.push_str(before);
        let Some((marked, after)) = after.split_once('>') else {
            shown.push('<');
            rest = after;
            continue;
        };
        shown.push_str(marked.split_once('|').map_or(marked, |(_, label)| label));
        rest = after;
    }
    shown.push_str(rest);

    shown
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(char::is_control, "")
}

fn cut(text: &str, length: usize) -> String {
    if text.chars().count() <= length {
        return text.to_owned();
    }

    text.chars().take(length - 1).chain(['…']).collect()
}

/// Where the message opens in Slack.
fn message_link(shortcut: &Shortcut) -> String {
    let clean = |text: &str| -> String {
        text.chars()
            .filter(|char| char.is_ascii_alphanumeric() || *char == '-')
            .take(60)
            .collect()
    };

    format!(
        "https://{}.slack.com/archives/{}/p{}",
        clean(&shortcut.team.domain),
        clean(&shortcut.channel.id),
        clean(&shortcut.message.ts)
    )
}
