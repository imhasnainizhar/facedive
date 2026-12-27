//! The calls to Google Calendar and their shapes (its discovery document, calendar v3).

use laravel::http::client::PendingRequest;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{Reply, Trouble, address, call};
use crate::models::{Event, ReadOnlyWhy, on_google};
use crate::outbound::client;
use crate::planner::TITLE_MAX;

const HOST: &str = "https://www.googleapis.com";
const EVENTS: &str = "/calendar/v3/calendars/primary/events";
const MAX_PAGES: usize = 50;
/// A listing asks only for what we use.
const FIELDS: &str = "nextPageToken,nextSyncToken,items(id,status,etag,htmlLink,summary,start,end,\
                      attendees(self,responseStatus),attendeesOmitted,organizer(self,email),recurringEventId,recurrence,\
                      eventType,locked,extendedProperties/private)";
/// The private property in which we leave a print of what we last wrote, so that our own writes can be told from
/// changes made in Google even when the answer to a write was lost.
const PRINT: &str = "facedive";

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GoogleEvent {
    pub id: String,
    status: String,
    pub etag: String,
    html_link: Option<String>,
    summary: Option<String>,
    start: Moment,
    end: Moment,
    attendees: Vec<Attendee>,
    attendees_omitted: bool,
    organizer: Option<Organizer>,
    pub recurring_event_id: Option<String>,
    recurrence: Vec<String>,
    event_type: Option<String>,
    locked: bool,
    extended_properties: Properties,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Moment {
    date: Option<Date>,
    date_time: Option<Timestamp>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Attendee {
    #[serde(rename = "self")]
    is_self: bool,
    response_status: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Organizer {
    #[serde(rename = "self")]
    is_self: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Properties {
    private: Map<String, Value>,
}

#[derive(Clone, Debug)]
pub struct Shown {
    pub title: String,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub all_day: bool,
    pub link: Option<String>,
    pub editable: bool,
    pub read_only_why: Option<ReadOnlyWhy>,
}

impl GoogleEvent {
    pub fn is_cancelled(&self) -> bool {
        self.status == "cancelled"
    }

    /// `None` for what is not shown: deleted, declined, a series (its days come by themselves) or without readable times.
    pub fn shown(&self, zone: &TimeZone) -> Option<Shown> {
        let declined = self
            .attendees
            .iter()
            .any(|guest| guest.is_self && guest.response_status == "declined");
        if self.is_cancelled() || declined || !self.recurrence.is_empty() {
            return None;
        }

        let starts_at = self.start.instant(zone)?;
        let ends_at = self.end.instant(zone)?;
        let title: String = self
            .summary
            .iter()
            .flat_map(|summary| summary.trim().chars())
            .filter(|letter| *letter != '\0')
            .take(TITLE_MAX)
            .collect();

        Some(Shown {
            title: if title.is_empty() {
                "(No title)".to_owned()
            } else {
                title
            },
            starts_at,
            // Google has events without a length; ours have one.
            ends_at: ends_at.max(starts_at + 1.minutes()),
            all_day: self.start.date.is_some(),
            link: self.html_link.clone().filter(|link| on_google(link)),
            editable: self.is_persons_own(),
            read_only_why: self.read_only_why(),
        })
    }

    /// BR-GOO-04 and 08: the person's own, not a day of a series, nobody else invited, unlocked and an ordinary event.
    fn is_persons_own(&self) -> bool {
        self.organizer.as_ref().is_some_and(|organizer| organizer.is_self)
            && self.recurring_event_id.is_none()
            && !self.has_guests()
            && !self.locked
            && self.event_type.as_deref().is_none_or(|kind| kind == "default")
    }

    fn has_guests(&self) -> bool {
        self.attendees_omitted || self.attendees.iter().any(|guest| !guest.is_self)
    }

    /// The clause the person reads; a read-only event may have none.
    fn read_only_why(&self) -> Option<ReadOnlyWhy> {
        if self.event_type.as_deref() == Some("birthday") {
            Some(ReadOnlyWhy::Birthday)
        } else if self.recurring_event_id.is_some() {
            Some(ReadOnlyWhy::Repeats)
        } else if self.organizer.as_ref().is_some_and(|organizer| !organizer.is_self) {
            Some(ReadOnlyWhy::NotYours)
        } else {
            self.has_guests().then_some(ReadOnlyWhy::Guests)
        }
    }

    pub fn last_print(&self) -> Option<&str> {
        self.extended_properties.private.get(PRINT)?.as_str()
    }
}

impl Moment {
    fn instant(&self, zone: &TimeZone) -> Option<Timestamp> {
        match self.date {
            // Where the clocks skip midnight, the day's first moment.
            Some(day) => Some(day.to_zoned_datetime(zone.clone()).ok()?.timestamp()),
            None => self.date_time,
        }
    }
}

pub fn print(title: &str, starts_at: Timestamp, ends_at: Timestamp) -> String {
    let digest = Sha256::digest(format!("{}|{}|{title}", starts_at.as_second(), ends_at.as_second()));

    digest[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn print_of(event: &Event) -> String {
    print(&event.title, event.starts_at, event.ends_at)
}

/// The fields of ours that Google's copy does not show yet; all of them when there is no copy. A title that was cut or
/// made up for showing is equal to itself here, so it never goes back.
pub fn differences(event: &Event, there: Option<&Shown>, zone: &TimeZone) -> Map<String, Value> {
    let moment = |at: Timestamp| {
        if event.all_day {
            json!({ "date": at.to_zoned_datetime(zone.clone()).date() })
        } else {
            json!({ "dateTime": at })
        }
    };
    let mut fields = Map::new();

    if there.is_none_or(|there| there.title != event.title) {
        fields.insert("summary".into(), json!(event.title));
    }
    if there.is_none_or(|there| (there.starts_at, there.ends_at) != (event.starts_at, event.ends_at)) {
        fields.insert("start".into(), moment(event.starts_at));
        fields.insert("end".into(), moment(event.ends_at));
    }
    if !fields.is_empty() {
        fields.insert(
            "extendedProperties".into(),
            json!({ "private": { PRINT: print_of(event) } }),
        );
    }

    fields
}

#[derive(Debug)]
pub enum Written {
    Done(Box<GoogleEvent>),
    /// 409: the id is in use, also when its event was deleted.
    Taken,
    Moved,
    Gone,
}

pub struct Changes {
    pub items: Vec<GoogleEvent>,
    pub sync_token: Option<String>,
}

pub struct Calendar {
    pub access: String,
}

impl Calendar {
    fn headed(&self, request: PendingRequest) -> PendingRequest {
        request.token(&self.access)
    }

    fn event(id: &str) -> String {
        address(HOST, &format!("{EVENTS}/{}", crate::outbound::encode(id)))
    }

    pub async fn read_window(&self, (from, to): (Timestamp, Timestamp)) -> Result<Changes, Trouble> {
        let window = json!({ "timeMin": from, "timeMax": to });

        self.read(&window).await?.ok_or(Trouble::Later)
    }

    /// What changed since a sync token, or `None` when Google no longer knows the token.
    pub async fn read_since(&self, sync_token: &str) -> Result<Option<Changes>, Trouble> {
        self.read(&json!({ "syncToken": sync_token })).await
    }

    async fn read(&self, asked: &Value) -> Result<Option<Changes>, Trouble> {
        let mut items = Vec::new();
        let mut page_token = None::<String>;

        for _ in 0..MAX_PAGES {
            let request = client()
                .get(address(HOST, EVENTS))
                .query(json!({ "singleEvents": true, "maxResults": 2500, "fields": FIELDS }))
                .query(asked)
                .query(json!({ "pageToken": page_token }));
            let mut reply = call(self.headed(request)).await?;

            match reply.status {
                200 => {}
                410 => return Ok(None),
                status => return Err(Trouble::Refused(status)),
            }

            let Value::Array(page) = reply.body["items"].take() else {
                return Err(Trouble::Later);
            };
            items.extend(page.into_iter().filter_map(readable));

            page_token = reply.body["nextPageToken"].as_str().map(str::to_owned);
            if page_token.is_none() {
                return Ok(Some(Changes {
                    items,
                    sync_token: reply.body["nextSyncToken"].as_str().map(str::to_owned),
                }));
            }
        }

        tracing::error!("a Google calendar has more pages than we read");
        Err(Trouble::Later)
    }

    /// `None` when Google does not know the id. A deleted event may still come, marked as cancelled.
    pub async fn get(&self, id: &str) -> Result<Option<GoogleEvent>, Trouble> {
        let reply = call(self.headed(client().get(Self::event(id)))).await?;

        match reply.status {
            200 => readable(reply.body).map(Some).ok_or(Trouble::Later),
            404 | 410 => Ok(None),
            status => Err(Trouble::Refused(status)),
        }
    }

    pub async fn insert(&self, id: &str, mut fields: Map<String, Value>) -> Result<Written, Trouble> {
        fields.insert("id".into(), json!(id));

        self.write(client().post(address(HOST, EVENTS)).json(fields)).await
    }

    pub async fn patch(&self, there: &GoogleEvent, fields: Map<String, Value>) -> Result<Written, Trouble> {
        self.write(
            client()
                .patch(Self::event(&there.id))
                .header("if-match", &there.etag)
                .json(fields),
        )
        .await
    }

    pub async fn delete(&self, there: &GoogleEvent) -> Result<Written, Trouble> {
        self.write(client().delete(Self::event(&there.id)).header("if-match", &there.etag))
            .await
    }

    /// No guest ever hears of a write of ours (BR-GOO-08).
    async fn write(&self, request: PendingRequest) -> Result<Written, Trouble> {
        let Reply { status, body } = call(self.headed(request.query([("sendUpdates", "none")]))).await?;

        match status {
            204 => Ok(Written::Gone),
            200..=299 => readable(body)
                .map(|event| Written::Done(Box::new(event)))
                .ok_or(Trouble::Later),
            409 => Ok(Written::Taken),
            412 => Ok(Written::Moved),
            404 | 410 => Ok(Written::Gone),
            status => Err(Trouble::Refused(status)),
        }
    }
}

/// One event that cannot be read must not stop the rest.
fn readable(item: Value) -> Option<GoogleEvent> {
    match serde_json::from_value::<GoogleEvent>(item) {
        Ok(event) if !event.id.is_empty() => Some(event),
        Ok(_) => None,
        Err(error) => {
            tracing::warn!(%error, "an event from Google could not be read");
            None
        }
    }
}
