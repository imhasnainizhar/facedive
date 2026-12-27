//! POST /mcp and the methods it refuses (docs/architecture/connector.md, "Addresses"). Called by apps with a bearer
//! token, so it sits in `routes/connect.rs`, without a session or a CSRF check.

use laravel::http::header;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde_json::{Value, json};

use crate::connect::clients::DOCUMENT_HOSTS;
use crate::connect::protocol::{self, Message, Reply};
use crate::connect::{self, SCOPE, grants};
use crate::models::Feature;

/// Per connection (BR-CON-17).
const REQUESTS_PER_MINUTE: u32 = 120;

const NEEDS_PRO: &str = "Connected apps are part of Facedive Pro, and this person is not on Pro. Nothing was read or \
                         changed. Ask them to upgrade in Facedive, in Settings > Plan.";

pub async fn post(request: Request) -> laravel::Result<Response> {
    if let Some(origin) = request.header("origin")
        && !known_origin(origin)
    {
        let refusal = protocol::error(
            None,
            protocol::INVALID_REQUEST,
            "Forbidden: this page may not call this server.",
            None,
        );

        return Ok(answer(StatusCode::FORBIDDEN, refusal));
    }

    let Some(token) = request.bearer_token() else {
        return Ok(sign_in_first());
    };
    let Some(caller) = grants::authenticate(token).await? else {
        return Ok(sign_in_first());
    };

    let key = format!("mcp:{}", caller.connection.id);
    if let Err(too_many) = rate_limit::attempt(&key, Limit::per_minute(REQUESTS_PER_MINUTE)).await? {
        let wait = too_many.retry_after().as_secs().max(1);
        let refusal = protocol::error(
            None,
            protocol::INVALID_REQUEST,
            &format!("Too many requests: wait {wait} seconds and send it again."),
            None,
        );

        return Ok(answer(StatusCode::TOO_MANY_REQUESTS, refusal).with_header("retry-after", wait.to_string()));
    }

    let message = match protocol::parse(request.content().map(|body| body.as_ref()).unwrap_or_default()) {
        Ok(message) => message,
        Err(refusal) => return Ok(answer(StatusCode::BAD_REQUEST, refusal)),
    };
    let modern = message.declared_version().is_some();

    if let Some(problem) = header_mismatch(&request, &message) {
        let refusal = protocol::error(message.id.as_ref(), protocol::HEADER_MISMATCH, &problem, None);

        return Ok(answer(StatusCode::BAD_REQUEST, refusal));
    }

    // The connection stays, so coming back to Pro needs no new sign-in.
    if !caller.user.can(Feature::Apps) {
        return Ok(match &message.id {
            Some(id) => answer(
                StatusCode::OK,
                protocol::error(Some(id), protocol::NEEDS_PRO, NEEDS_PRO, None),
            ),
            None => StatusCode::ACCEPTED.into_response(),
        });
    }

    Ok(match protocol::handle(&caller, message).await? {
        Reply::Accepted => StatusCode::ACCEPTED.into_response(),
        Reply::Json(reply) => answer(status_of(&reply, modern), reply),
    })
}

pub async fn refuse() -> laravel::Result<Response> {
    Ok((StatusCode::METHOD_NOT_ALLOWED, [(header::ALLOW, "POST")]).into_response())
}

fn answer(status: StatusCode, body: Value) -> Response {
    (status, Json(body)).into_response()
}

fn sign_in_first() -> Response {
    let challenge = format!(
        "Bearer resource_metadata=\"{}\", scope=\"{SCOPE}\"",
        connect::url("/.well-known/oauth-protected-resource/mcp")
    );

    answer(StatusCode::UNAUTHORIZED, json!({ "error": "unauthorized" })).with_header("www-authenticate", challenge)
}

/// Our own address and the two sites of the apps. A page of another site could otherwise call us through the browser of
/// someone who is on our network (DNS rebinding); the request's own host proves nothing, because it is the one the
/// attacker chose.
fn known_origin(origin: &str) -> bool {
    let origin = origin.trim_end_matches('/').to_ascii_lowercase();

    origin == connect::url("").to_ascii_lowercase()
        || origin
            .strip_prefix("https://")
            .is_some_and(|host| DOCUMENT_HOSTS.contains(&host))
}

/// What a modern request repeats in its headers must say what its body says (a gateway may route on one and we run the
/// other). The older era has no such headers. A notification is not checked: the specification defines nothing for it.
fn header_mismatch(request: &Request, message: &Message) -> Option<String> {
    message.id.as_ref()?;

    let version = request.header("mcp-protocol-version");
    match (message.declared_version(), version) {
        (Some(declared), Some(header)) if declared == header => {}
        (Some(declared), _) => {
            return Some(format!(
                "Header mismatch: the MCP-Protocol-Version header must be {declared}, the version in the request's _meta."
            ));
        }
        (None, Some(header)) if header == protocol::MODERN => {
            return Some(format!(
                "Header mismatch: {header} requests must carry {} in their _meta.",
                protocol::VERSION_KEY
            ));
        }
        (None, _) => return None,
    }

    if request.header("mcp-method") != Some(message.method.as_str()) {
        return Some(format!(
            "Header mismatch: the Mcp-Method header must be {}, the method of the request.",
            message.method
        ));
    }
    if message.method == "tools/call" && request.header("mcp-name") != message.name() {
        return Some("Header mismatch: the Mcp-Name header must be the name of the tool in the request.".to_owned());
    }

    None
}

fn status_of(reply: &Value, modern: bool) -> StatusCode {
    match reply["error"]["code"].as_i64() {
        Some(
            protocol::PARSE_ERROR
            | protocol::INVALID_REQUEST
            | protocol::HEADER_MISMATCH
            | protocol::UNSUPPORTED_VERSION,
        ) => StatusCode::BAD_REQUEST,
        Some(protocol::METHOD_NOT_FOUND) if modern => StatusCode::NOT_FOUND,
        _ => StatusCode::OK,
    }
}
