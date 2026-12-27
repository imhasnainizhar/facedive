use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use laravel::http::client::reqwest::Url;
use laravel::http::client::{self, FakeHandler, HttpFake, Request};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use serde_json::{Value, json};

/// {"aud": "client-1", "sub": "google-ada", "email": "ada@example.com"}
pub const ID_TOKEN: &str =
    "e30.eyJhdWQiOiAiY2xpZW50LTEiLCAic3ViIjogImdvb2dsZS1hZGEiLCAiZW1haWwiOiAiYWRhQGV4YW1wbGUuY29tIn0.x";
pub const EVENTS: &str = "https://www.googleapis.com/auth/calendar.events";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    AnswerLost,
    LostOnTheWay,
}

pub struct World {
    /// By id, with the version of the last change.
    events: BTreeMap<String, (u64, Value)>,
    version: u64,
    /// Sync tokens from before this version are answered with 410.
    pub forgotten: u64,
    pub fates: VecDeque<Fate>,
    /// The access token Google accepts now.
    pub access: String,
    pub withdrawn: bool,
    /// The reason every calendar call is refused with a 403.
    pub forbidden: Option<&'static str>,
    pub no_inserts: bool,
    /// Nothing answers.
    pub silent: bool,
    /// Calendar calls answered with 401.
    pub refused: usize,
    /// The scopes the person agrees to.
    pub scope: String,
    pub revoked: Vec<String>,
    pub writes: usize,
    pub full_reads: usize,
}

#[derive(Clone)]
pub struct Google(Arc<Mutex<World>>);

impl Google {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(World {
            events: BTreeMap::new(),
            version: 1,
            forgotten: 0,
            fates: VecDeque::new(),
            access: "access-0".to_owned(),
            withdrawn: false,
            forbidden: None,
            no_inserts: false,
            silent: false,
            refused: 0,
            scope: format!("openid email {EVENTS}"),
            revoked: Vec::new(),
            writes: 0,
            full_reads: 0,
        })))
    }

    pub fn now(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn answer(&self) -> HttpFake {
        let (calendar, accounts) = (self.clone(), self.clone());

        client::fake()
            .with("www.googleapis.com/*", move |request: &Request| {
                calendar.now().calendar(request)
            })
            .with("oauth2.googleapis.com/*", move |request: &Request| {
                accounts.now().account(request)
            })
            .prevent_stray_requests()
    }

    /// The person makes or changes an event in Google itself.
    pub fn put(&self, id: &str, fields: Value) {
        self.now().merge(id, &fields);
    }

    pub fn cancel(&self, id: &str) {
        self.put(id, json!({ "status": "cancelled" }));
    }

    pub fn live(&self) -> Vec<Value> {
        self.now()
            .events
            .values()
            .map(|(_, event)| event.clone())
            .filter(|event| event["status"] != "cancelled")
            .collect()
    }

    pub fn titles(&self) -> Vec<String> {
        let mut titles: Vec<String> = self
            .live()
            .iter()
            .map(|event| event["summary"].as_str().unwrap_or_default().to_owned())
            .collect();
        titles.sort();

        titles
    }
}

impl World {
    fn merge(&mut self, id: &str, fields: &Value) -> Value {
        self.version += 1;
        let (version, event) = self.events.entry(id.to_owned()).or_insert_with(|| {
            let organizer = json!({ "self": true, "email": "ada@example.com" });
            (0, json!({ "id": id, "status": "confirmed", "organizer": organizer }))
        });

        for (name, value) in fields.as_object().expect("fields") {
            event[name] = value.clone();
        }
        event["etag"] = json!(format!("\"{}\"", self.version));
        event["htmlLink"] = json!(format!("https://www.google.com/calendar/event?eid={id}"));
        *version = self.version;

        event.clone()
    }

    fn calendar(&mut self, request: &Request) -> FakeHandler {
        if self.withdrawn || request.header("authorization") != Some(&format!("Bearer {}", self.access)) {
            self.refused += 1;
            return client::response().status(401).into();
        }
        if self.silent {
            return client::failed_connection();
        }
        let forbidden = self
            .forbidden
            .or((self.no_inserts && request.method() == "POST").then_some("forbidden"));
        if let Some(reason) = forbidden {
            let body = json!({ "error": { "errors": [{ "reason": reason }] } });
            return client::response().status(403).json(body).into();
        }

        let url = Url::parse(request.url()).expect("a URL");
        let asked = |name: &str| {
            url.query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        let id = url
            .path()
            .strip_prefix("/calendar/v3/calendars/primary/events")
            .expect("the main calendar");
        let id = id.trim_start_matches('/').to_owned();

        match (request.method().as_str(), id.is_empty()) {
            ("GET", true) => self.list(&asked),
            ("GET", false) => match self.events.get(&id) {
                Some((_, event)) => client::response().json(event).into(),
                None => client::response().status(404).into(),
            },
            _ => {
                assert_eq!(
                    asked("sendUpdates").as_deref(),
                    Some("none"),
                    "a guest would get a message"
                );
                self.writes += 1;
                let fate = self.fates.pop_front();
                if fate == Some(Fate::LostOnTheWay) {
                    return client::failed_connection();
                }
                let answer = self.write(request, &id);
                if fate == Some(Fate::AnswerLost) {
                    return client::failed_connection();
                }

                answer
            }
        }
    }

    fn list(&mut self, asked: &dyn Fn(&str) -> Option<String>) -> FakeHandler {
        assert_eq!(asked("singleEvents").as_deref(), Some("true"));

        let since = asked("syncToken").map(|token| token.parse::<u64>().expect("our token"));
        let window = asked("timeMin").zip(asked("timeMax"));
        assert!(
            since.is_none() || window.is_none(),
            "Google refuses a token with a window"
        );
        if since.is_some_and(|since| since < self.forgotten) {
            return client::response().status(410).into();
        }

        self.full_reads += usize::from(since.is_none());
        let items: Vec<Value> = self
            .events
            .values()
            .filter(|(version, event)| match (since, &window) {
                (Some(since), _) => *version > since,
                (None, Some((from, to))) => {
                    event["status"] != "cancelled"
                        && moment(&event["end"]) > from.parse().expect("a moment")
                        && moment(&event["start"]) < to.parse().expect("a moment")
                }
                (None, None) => false,
            })
            // A series comes as its days.
            .filter(|(_, event)| event["recurrence"].is_null())
            .map(|(_, event)| match event["status"].as_str() {
                Some("cancelled") => json!({ "id": event["id"], "status": "cancelled" }),
                _ => event.clone(),
            })
            .collect();

        client::response()
            .json(json!({ "items": items, "nextSyncToken": self.version.to_string() }))
            .into()
    }

    fn write(&mut self, request: &Request, id: &str) -> FakeHandler {
        let known = self.events.get(id).map(|(_, event)| event.clone());

        if request.method() == "POST" {
            let fields: Value = request.json().expect("JSON");
            let id = fields["id"].as_str().expect("an id of ours").to_owned();
            assert!(id.len() >= 5 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'v')));
            if self.events.contains_key(&id) {
                return client::response().status(409).into();
            }

            return client::response().json(self.merge(&id, &fields)).into();
        }

        let Some(known) = known else {
            return client::response().status(404).into();
        };
        if request.header("if-match") != known["etag"].as_str() {
            return client::response().status(412).into();
        }
        if request.method() == "PATCH" {
            let fields: Value = request.json().expect("JSON");
            return client::response().json(self.merge(id, &fields)).into();
        }
        if known["status"] == "cancelled" {
            return client::response().status(410).into();
        }
        self.merge(id, &json!({ "status": "cancelled" }));

        client::response().status(204).into()
    }

    fn account(&mut self, request: &Request) -> FakeHandler {
        if request.url().contains("/revoke") {
            let token = Url::parse(request.url())
                .expect("a URL")
                .query_pairs()
                .find_map(|(name, value)| (name == "token").then(|| value.into_owned()));
            self.revoked.extend(token);

            return client::response().status(200).into();
        }

        let form = request.data();
        assert_eq!(
            (&form["client_id"], &form["client_secret"]),
            (&json!("client-1"), &json!("secret-1"))
        );
        if self.withdrawn {
            return client::response()
                .status(400)
                .json(json!({ "error": "invalid_grant" }))
                .into();
        }

        self.version += 1;
        self.access = format!("access-{}", self.version);
        let mut answer = json!({ "access_token": self.access, "expires_in": 3600, "scope": self.scope });
        if form["grant_type"] == "authorization_code" {
            assert_eq!(form["code"], "code-1");
            assert!(
                form["code_verifier"]
                    .as_str()
                    .is_some_and(|verifier| verifier.len() >= 43)
            );
            answer["refresh_token"] = json!("refresh-1");
            answer["id_token"] = json!(ID_TOKEN);
        } else {
            assert_eq!(form["refresh_token"], "refresh-1");
        }

        client::response().json(answer).into()
    }
}

fn moment(at: &Value) -> Timestamp {
    match at["date"].as_str() {
        Some(day) => day
            .parse::<Date>()
            .and_then(|day| day.to_zoned_datetime(TimeZone::UTC))
            .expect("a day")
            .timestamp(),
        None => at["dateTime"]
            .as_str()
            .and_then(|text| text.parse().ok())
            .expect("a moment"),
    }
}
