use laravel::db;
use laravel::http::client::reqwest::Url;
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::uuid7;
use laravel::time::civil::Date;
use serde::Deserialize;

use super::parse::{Parsed, parse};
use super::{PART_OF_PRO, escape, link};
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

pub async fn typed(body: &[u8]) -> laravel::Result<String> {
    let form = form(body);
    let field = |name: &str| {
        form.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let team_id = field("team_id").or_abort(400)?;
    let user_id = field("user_id").or_abort(400)?;
    let trigger_id = field("trigger_id").or_abort(400)?;
    let text = plain(field("text").unwrap_or_default());

    let Some(user) = link::person(team_id, user_id).await? else {
        return Ok(how_to_connect());
    };
    if user.limits_on() {
        return Ok(not_added(PART_OF_PRO, &text));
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

    add(&user, trigger_id, title, due_on, start_minute).await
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
    let Some(user) = link::person(&shortcut.team.id, &shortcut.user.id).await? else {
        return Ok(how_to_connect());
    };

    let text = shortcut.message.text.as_deref().unwrap_or_default();
    let Some(first_line) = text.lines().map(plain).find(|line| !line.is_empty()) else {
        return Ok("This message has no text to make a task from.".to_owned());
    };
    if user.limits_on() {
        return Ok(not_added(PART_OF_PRO, &first_line));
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

pub fn private(text: &str) -> serde_json::Value {
    serde_json::json!({ "response_type": "ephemeral", "text": text })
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
        Err(error) if !db::is_unique_violation(&error) => return Err(error),
        // Stored, or the same request arrived twice at once and the other one made the task.
        _ => {}
    }

    let day = due_on.map(|day| day.format(", %A %-d %B")).unwrap_or_default();
    let time = start_minute
        .map(|start| format!(" at {:02}:{:02}", start / 60, start % 60))
        .unwrap_or_default();

    Ok(format!("Added: {}{day}{time}", escape(&task.title)))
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
