//! The connector's sign-in: discovery, registration, consent and tokens (docs/architecture/connector.md, "Addresses").
//! Registration and tokens are called by apps, so they sit in `routes/connect.rs`, without a session or a CSRF check.

use laravel::crypt;
use laravel::http::client::reqwest::Url;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::facedive::BRAND;
use crate::connect::clients::{self, Registration};
use crate::connect::grants::{self, CodeExchange, CodeRequest, GrantError, OAuthError};
use crate::connect::{self, SCOPE};
use crate::models::{ClientKind, ConnectClient, Feature, User};

/// For one network, whatever it sends. The hour is well below `ALL_REGISTRATIONS_AN_HOUR`, so that one network cannot
/// use that up.
const REGISTRATIONS_A_MINUTE: u32 = 10;
const REGISTRATIONS_AN_HOUR: u32 = 20;

/// For the whole installation, because a stranger can have many networks. Only valid registrations count.
const ALL_REGISTRATIONS_AN_HOUR: u32 = 100;

/// The length of a SHA-256 in unpadded Base64.
const CHALLENGE_CHARS: usize = 43;

#[laravel::input]
pub struct Decision {
    request: String,
    allow: bool,
}

/// What the consent page carries from the question to the answer, encrypted: whose question it was, and what was asked.
#[derive(Serialize, Deserialize)]
struct Asked {
    user_id: Uuid,
    query: String,
}

pub async fn protected_resource() -> Json<Value> {
    Json(json!({
        "resource": grants::resource(),
        "resource_name": BRAND,
        "authorization_servers": [grants::issuer()],
        "scopes_supported": [SCOPE],
        "bearer_methods_supported": ["header"],
    }))
}

pub async fn authorization_server() -> Json<Value> {
    Json(json!({
        "issuer": grants::issuer(),
        "authorization_endpoint": connect::url("/oauth/authorize"),
        "token_endpoint": connect::url("/oauth/token"),
        "registration_endpoint": connect::url("/oauth/register"),
        "scopes_supported": [SCOPE],
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_methods_supported": ["none"],
        "code_challenge_methods_supported": ["S256"],
        "client_id_metadata_document_supported": true,
        "authorization_response_iss_parameter_supported": true,
    }))
}

pub async fn register(request: Request) -> laravel::Result<Response> {
    let network = request.ip_network();
    let a_minute = Limit::per_minute(REGISTRATIONS_A_MINUTE);
    rate_limit::attempt(&format!("connect-register:{network}"), a_minute).await??;
    let an_hour = Limit::per_hour(REGISTRATIONS_AN_HOUR);
    rate_limit::attempt(&format!("connect-register-hour:{network}"), an_hour).await??;

    let body = request
        .content()
        .map(|body| serde_json::from_slice::<Registration>(body));
    let Some(Ok(registration)) = body else {
        return Ok(oauth_error(
            400,
            "invalid_client_metadata",
            Some("Send the client's metadata as JSON."),
        ));
    };

    let registration = match registration.check() {
        Ok(registration) => registration,
        Err(why) => return Ok(oauth_error(400, "invalid_redirect_uri", Some(why))),
    };
    rate_limit::attempt("connect-register", Limit::per_hour(ALL_REGISTRATIONS_AN_HOUR)).await??;

    let client = clients::register(registration).await?;

    Ok(Json(json!({
        "client_id": client.client_id,
        "client_id_issued_at": client.created_at.as_second(),
        "client_name": client.name,
        "redirect_uris": client.redirect_uris,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
        "scope": SCOPE,
    }))
    .with_status(StatusCode::CREATED)
    .with_header("cache-control", "no-store"))
}

pub async fn show_authorize(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let query = request.uri().query().unwrap_or_default();

    // Signing in changes the CSRF token, and the page's plain form reads it from the document's head, which only a
    // full load renews.
    if request.header("x-inertia").is_some() {
        return Ok(inertia::location(format!("{}?{query}", request.path()))?.into_response());
    }
    if !user.can(Feature::Apps) {
        return Fault::NeedsPro.answer();
    }

    let question = match Question::read(query).await {
        Ok(question) => question,
        Err(fault) => return fault.answer(),
    };

    let asked = crypt::encrypt(Asked {
        user_id: user.id,
        query: query.to_owned(),
    })?;

    Ok(inertia::render(
        "oauth/Authorize",
        props! {
            app => json!({
                "name": question.client.name,
                "host": clients::host_of(&question.redirect_uri),
                "verified": clients::is_verified(&question.client, &question.redirect_uri),
            }),
            scopes => [SCOPE],
            request => asked,
        },
    )
    .into_response())
}

pub async fn decide(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    if !user.can(Feature::Apps) {
        return Fault::NeedsPro.answer();
    }

    let decision: Decision = request.parse()?;
    let asked = crypt::decrypt::<Asked>(&decision.request)
        .ok()
        .filter(|asked| asked.user_id == user.id);
    let Some(asked) = asked else {
        return Fault::Shown("This request is no longer valid. Go back to the app and connect again.").answer();
    };

    // Read again, not trusted: the app may have taken the return address off its list since.
    let question = match Question::read(&asked.query).await {
        Ok(question) => question,
        Err(fault) => return fault.answer(),
    };
    if !decision.allow {
        return question.refused("access_denied", "The person pressed Cancel.").answer();
    }

    let code = grants::issue_code(
        &user,
        &CodeRequest {
            client_id: question.client.client_id,
            redirect_uri: question.redirect_uri.clone(),
            challenge: question.challenge,
            resource: grants::resource(),
            scope: SCOPE.to_owned(),
        },
    )
    .await?;
    let Some(code) = code else {
        return Fault::Shown("Your password has changed. Sign in with the new one and connect again from the app.")
            .answer();
    };

    back_to_app(&question.redirect_uri, &[("code", &code)], question.state.as_deref())
}

pub async fn token(request: Request) -> laravel::Result<Response> {
    let body = request
        .content()
        .map(|body| String::from_utf8_lossy(body))
        .unwrap_or_default();

    match grant(&Parameters::read(&body)).await {
        Ok(tokens) => Ok(Json(tokens).with_header("cache-control", "no-store")),
        Err(GrantError::Refused(refusal)) => {
            let (status, error) = match refusal {
                OAuthError::InvalidRequest => (400, "invalid_request"),
                OAuthError::InvalidClient => (401, "invalid_client"),
                OAuthError::InvalidGrant => (400, "invalid_grant"),
                OAuthError::UnsupportedGrantType => (400, "unsupported_grant_type"),
                OAuthError::InvalidTarget => (400, "invalid_target"),
            };

            Ok(oauth_error(status, error, None))
        }
        Err(GrantError::Failed(error)) => Err(error),
    }
}

async fn grant(form: &Parameters) -> Result<grants::Tokens, GrantError> {
    let optional = |name| {
        form.one(name)
            .map_err(|Repeated| GrantError::Refused(OAuthError::InvalidRequest))
    };
    let required = |name| optional(name)?.ok_or(GrantError::Refused(OAuthError::InvalidRequest));

    match required("grant_type")? {
        "authorization_code" => {
            grants::exchange_code(&CodeExchange {
                client_id: required("client_id")?,
                code: required("code")?,
                redirect_uri: required("redirect_uri")?,
                code_verifier: required("code_verifier")?,
                resource: optional("resource")?,
            })
            .await
        }
        "refresh_token" => {
            grants::refresh(
                required("client_id")?,
                required("refresh_token")?,
                optional("resource")?,
            )
            .await
        }
        _ => Err(GrantError::Refused(OAuthError::UnsupportedGrantType)),
    }
}

/// What an app asks the person, checked: the client is known and the return address is one of its own.
struct Question {
    client: ConnectClient,
    redirect_uri: String,
    challenge: String,
    state: Option<String>,
}

impl Question {
    async fn read(query: &str) -> Result<Question, Fault> {
        let asked = Parameters::read(query);

        let client = match asked.one("client_id") {
            Ok(Some(client_id)) => clients::find(client_id).await?,
            _ => None,
        };
        let Some(client) = client else {
            return Err(Fault::Shown(
                "We don't know the app that sent you here. Connect it again from the app.",
            ));
        };
        let redirect_uri = match asked.one("redirect_uri") {
            Ok(Some(uri)) if clients::accepts_redirect(&client, uri) => uri.to_owned(),
            _ => {
                return Err(Fault::Shown(
                    "The app that sent you here asked us to answer to an address it never gave us. Nothing was shared.",
                ));
            }
        };

        let question = Question {
            client,
            redirect_uri,
            challenge: asked
                .one("code_challenge")
                .ok()
                .flatten()
                .unwrap_or_default()
                .to_owned(),
            state: asked.one("state").ok().flatten().map(str::to_owned),
        };

        let names = [
            "response_type",
            "code_challenge",
            "code_challenge_method",
            "resource",
            "scope",
            "state",
        ];
        if names.iter().any(|name| asked.one(name).is_err()) {
            return Err(question.fault("invalid_request", "A parameter was sent twice."));
        }
        if asked.one("response_type") != Ok(Some("code")) {
            return Err(question.fault("unsupported_response_type", "Only response_type=code works."));
        }
        if asked.one("code_challenge_method") != Ok(Some("S256")) || !is_challenge(&question.challenge) {
            return Err(question.fault("invalid_request", "Send an S256 code_challenge."));
        }
        if let Ok(Some(resource)) = asked.one("resource")
            && !grants::is_resource(resource, &grants::resource())
        {
            return Err(question.fault("invalid_target", "That resource is not ours."));
        }

        Ok(question)
    }

    /// What was wrong with the question. The app hears it only when we know the app: anyone can register one with any
    /// return address, and a link of ours must not lead there before the person pressed anything.
    fn fault(self, error: &'static str, description: &'static str) -> Fault {
        match self.client.kind {
            ClientKind::Document => self.refused(error, description),
            ClientKind::Registered => Fault::Shown(
                "The app that sent you here asked in a way we can't answer. Nothing was shared. Connect it again from \
                 the app.",
            ),
        }
    }

    fn refused(self, error: &'static str, description: &'static str) -> Fault {
        Fault::Returned {
            redirect_uri: self.redirect_uri,
            state: self.state,
            error,
            description,
        }
    }
}

/// Why no code was given, and who hears it.
enum Fault {
    /// The person, on a page of ours: there is no address we may send them to.
    Shown(&'static str),
    /// The person again: connecting an app is part of Pro (BR-CON-01).
    NeedsPro,
    /// The app, at its own return address.
    Returned {
        redirect_uri: String,
        state: Option<String>,
        error: &'static str,
        description: &'static str,
    },
    Failed(laravel::Error),
}

impl From<laravel::Error> for Fault {
    fn from(error: laravel::Error) -> Self {
        Fault::Failed(error)
    }
}

impl Fault {
    fn answer(self) -> laravel::Result<Response> {
        match self {
            Fault::Shown(message) => Ok(inertia::render("oauth/Problem", props! { message })
                .with_status(StatusCode::BAD_REQUEST)
                .into_response()),
            Fault::NeedsPro => Ok(inertia::render(
                "oauth/Problem",
                props! { message => "Connecting an app is part of Pro. Nothing was shared.", code => "pro_only" },
            )
            .with_status(StatusCode::FORBIDDEN)
            .into_response()),
            Fault::Returned {
                redirect_uri,
                state,
                error,
                description,
            } => back_to_app(
                &redirect_uri,
                &[("error", error), ("error_description", description)],
                state.as_deref(),
            ),
            Fault::Failed(error) => Err(error),
        }
    }
}

/// The pairs of a query or a form body, exactly as sent: the framework's own input trims values and lets the last of
/// two equal names win.
struct Parameters(Vec<(String, String)>);

#[derive(Debug, PartialEq, Eq)]
struct Repeated;

impl Parameters {
    fn read(encoded: &str) -> Self {
        let pairs = Url::parse("form:/").map(|mut url| {
            url.set_query(Some(encoded));
            url.query_pairs().into_owned().collect()
        });

        Self(pairs.unwrap_or_default())
    }

    /// The one value of `name`; an empty one counts as not sent (RFC 6749, section 3.1).
    fn one(&self, name: &str) -> Result<Option<&str>, Repeated> {
        let mut values = self
            .0
            .iter()
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.as_str());
        let value = values.next();
        if values.next().is_some() {
            return Err(Repeated);
        }

        Ok(value.filter(|value| !value.is_empty()))
    }
}

fn is_challenge(text: &str) -> bool {
    text.len() == CHALLENGE_CHARS
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Sends the browser to the app. An Inertia visit cannot follow a redirect to another site, so it is told to go there.
fn back_to_app(redirect_uri: &str, answer: &[(&str, &str)], state: Option<&str>) -> laravel::Result<Response> {
    let mut address = clients::return_address(redirect_uri).or_abort(400)?;
    address
        .query_pairs_mut()
        .extend_pairs(answer)
        .extend_pairs(state.map(|state| ("state", state)))
        .append_pair("iss", &grants::issuer());

    let response = inertia::location(address)?.into_response();

    Ok(if response.status() == StatusCode::FOUND {
        response.with_status(StatusCode::SEE_OTHER)
    } else {
        response
    })
}

fn oauth_error(status: u16, error: &str, description: Option<&str>) -> Response {
    let mut body = json!({ "error": error });
    if let Some(description) = description {
        body["error_description"] = description.into();
    }

    Json(body).with_status(status).with_header("cache-control", "no-store")
}
