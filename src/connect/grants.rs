//! Codes, tokens, refresh and ending a connection. Codes and tokens are random, 256 bits, and stored only as SHA-256
//! (docs/architecture/connector.md, "Decisions").

use laravel::auth::events::PasswordReset;
use laravel::event::{Event, listener};
use laravel::http::client::reqwest::Url;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::{db, str};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::connect::clients;
use crate::models::{ConnectCode, ConnectToken, Connection, TokenKind, User};

const CODE_SECONDS: i64 = 60;
const ACCESS_SECONDS: i64 = 60 * 60;
const IDLE_DAYS: i64 = 90;

/// A code or refresh token used again this soon is an app whose answer got lost, not a thief.
const REPEAT_SECONDS: i64 = 30;

/// Letters and digits that hold 256 random bits.
const SECRET_CHARS: usize = 43;

/// What the person allowed, to be bound into a code.
#[derive(Clone)]
pub struct CodeRequest {
    pub user_id: Uuid,
    pub client_id: String,
    pub redirect_uri: String,
    /// The S256 code challenge.
    pub challenge: String,
    /// Our `/mcp` address: the only place the token will work.
    pub resource: String,
    pub scope: String,
}

/// The exchange of a code for tokens, as the form of POST /oauth/token sends it. No `Debug`: a log must never hold a code.
#[derive(Clone)]
pub struct CodeExchange<'a> {
    pub client_id: &'a str,
    pub code: &'a str,
    pub redirect_uri: &'a str,
    pub code_verifier: &'a str,
    pub resource: Option<&'a str>,
}

/// The answer of POST /oauth/token. No `Debug`: a log must never hold a token.
#[derive(Serialize)]
pub struct Tokens {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub refresh_token: String,
    pub scope: String,
}

/// The `error` of an OAuth error answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthError {
    InvalidRequest,
    InvalidClient,
    InvalidGrant,
    UnsupportedGrantType,
    InvalidTarget,
}

/// Why a code or token was not accepted, or what went wrong on our side.
#[derive(Debug)]
pub enum GrantError {
    Refused(OAuthError),
    Failed(laravel::Error),
}

impl From<laravel::Error> for GrantError {
    fn from(error: laravel::Error) -> Self {
        GrantError::Failed(error)
    }
}

/// A live connection and its person: who a bearer token stands for.
#[derive(Debug, Clone)]
pub struct Caller {
    pub user: User,
    pub connection: Connection,
}

/// Our `/mcp` address: what a token is for, and what the person pastes into the app.
pub fn resource() -> String {
    format!("{}/mcp", issuer())
}

/// Our own address, as the sign-in names itself to apps.
pub fn issuer() -> String {
    laravel::config().app.url.trim_end_matches('/').to_owned()
}

/// Whether an app that names `asked` means `ours`. Upper case in the host and a last slash make no difference.
pub fn is_resource(asked: &str, ours: &str) -> bool {
    let plain = |address: &str| {
        Url::parse(address)
            .ok()
            .map(|url| url.as_str().trim_end_matches('/').to_owned())
    };

    plain(asked).is_some_and(|asked| Some(asked) == plain(ours))
}

/// Stores a code for what the person allowed and returns it in the clear, once. It lives 60 seconds and works once.
pub async fn issue_code(request: &CodeRequest) -> laravel::Result<String> {
    let code = str::random(SECRET_CHARS);

    create!(ConnectCode {
        code_hash: hash(&code),
        user_id: request.user_id,
        client_id: &request.client_id,
        redirect_uri: &request.redirect_uri,
        challenge: &request.challenge,
        resource: &request.resource,
        scope: &request.scope,
        expires_at: laravel::now().timestamp() + CODE_SECONDS.seconds(),
    })
    .await?;

    Ok(code)
}

/// Spends a code and makes the connection with its first tokens. A code used twice ends the connection it made, except
/// within 30 seconds, which is taken as a lost answer and only refused.
pub async fn exchange_code(exchange: &CodeExchange<'_>) -> Result<Tokens, GrantError> {
    let Some(client) = clients::stored(exchange.client_id).await? else {
        return Err(GrantError::Refused(OAuthError::InvalidClient));
    };

    // A refusal is a value in here, not an error: an error would undo the ending of a stolen connection.
    db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let Some(mut code) = ConnectCode::query()
            .filter(ConnectCode::code_hash.eq(hash(exchange.code)))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::InvalidGrant));
        };

        if let (Some(used_at), Some(connection_id)) = (code.used_at, code.connection_id) {
            end_if_stolen(connection_id, used_at).await?;
            return Ok(Err(OAuthError::InvalidGrant));
        }
        if code.expires_at <= now
            || code.client_id != exchange.client_id
            || code.redirect_uri != exchange.redirect_uri
            || code.challenge != s256(exchange.code_verifier)
        {
            return Ok(Err(OAuthError::InvalidGrant));
        }
        if exchange
            .resource
            .is_some_and(|asked| !is_resource(asked, &code.resource))
        {
            return Ok(Err(OAuthError::InvalidTarget));
        }

        let connection = create!(Connection {
            user_id: code.user_id,
            client_id: &code.client_id,
            name: &client.name,
            redirect_host: clients::host_of(&code.redirect_uri).unwrap_or_default(),
            scope: &code.scope,
        })
        .await?;
        update!(code {
            used_at: Some(now),
            connection_id: Some(connection.id)
        })
        .await?;

        let mut client = client.clone();
        update!(client {
            last_used_at: Some(now)
        })
        .await?;

        new_tokens(&connection).await.map(Ok)
    })
    .await?
    .map_err(GrantError::Refused)
}

/// Trades a refresh token for a new pair; the old refresh token stops working. A refresh token used twice ends the
/// connection, except within 30 seconds.
pub async fn refresh(client_id: &str, refresh_token: &str, resource: Option<&str>) -> Result<Tokens, GrantError> {
    if clients::stored(client_id).await?.is_none() {
        return Err(GrantError::Refused(OAuthError::InvalidClient));
    }

    db::transaction(async |_| {
        let now = laravel::now().timestamp();
        let Some(mut token) = ConnectToken::query()
            .filter(ConnectToken::token_hash.eq(hash(refresh_token)) & ConnectToken::kind.eq(TokenKind::Refresh))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::InvalidGrant));
        };

        if let Some(used_at) = token.used_at {
            end_if_stolen(token.connection_id, used_at).await?;
            return Ok(Err(OAuthError::InvalidGrant));
        }

        let live = Connection::query()
            .filter(Connection::id.eq(token.connection_id) & Connection::ended_at.is_null())
            .first()
            .await?;
        let Some(mut connection) = live.filter(|live| live.client_id == client_id && token.expires_at > now) else {
            return Ok(Err(OAuthError::InvalidGrant));
        };
        if resource.is_some_and(|asked| !is_resource(asked, &self::resource())) {
            return Ok(Err(OAuthError::InvalidTarget));
        }

        update!(token { used_at: Some(now) }).await?;
        update!(connection {
            last_used_at: Some(now)
        })
        .await?;

        new_tokens(&connection).await.map(Ok)
    })
    .await?
    .map_err(GrantError::Refused)
}

/// The caller an access token stands for, and the connection's last use noted. `None` when the token is unknown,
/// expired, or its connection has ended.
pub async fn authenticate(access_token: &str) -> laravel::Result<Option<Caller>> {
    let now = laravel::now().timestamp();
    let Some(token) = ConnectToken::query()
        .filter(ConnectToken::token_hash.eq(hash(access_token)) & ConnectToken::kind.eq(TokenKind::Access))
        .filter(ConnectToken::expires_at.gt(now))
        .first()
        .await?
    else {
        return Ok(None);
    };
    let Some(mut connection) = Connection::query()
        .filter(Connection::id.eq(token.connection_id) & Connection::ended_at.is_null())
        .first()
        .await?
    else {
        return Ok(None);
    };
    let Some(user) = User::find(connection.user_id).await? else {
        return Ok(None);
    };

    // To the minute is close enough for people, and spares a write on every request.
    if connection.last_used_at.is_none_or(|last| last + 1.minute() <= now) {
        update!(connection {
            last_used_at: Some(now)
        })
        .await?;
    }

    Ok(Some(Caller { user, connection }))
}

/// Ends one of the person's connections: its tokens stop working from the app's next request (BH-CON-09). 404 for
/// another person's.
pub async fn end(user: &User, connection_id: &str) -> laravel::Result<()> {
    let mut connection = Connection::find_live(user, connection_id).await?;

    update!(connection {
        ended_at: Some(laravel::now().timestamp())
    })
    .await
}

/// Ends every connection of the person, when their password changes or is reset (BR-CON-12).
pub async fn end_all(user: &User) -> laravel::Result<()> {
    // Codes first: one being exchanged right now holds its row, so its connection is there when the next line runs.
    ConnectCode::query()
        .filter(ConnectCode::user_id.eq(user.id) & ConnectCode::used_at.is_null())
        .delete()
        .await?;
    update!(Connection::query().filter(Connection::user_id.eq(user.id) & Connection::ended_at.is_null()) {
        ended_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(())
}

#[listener]
pub async fn end_all_after_reset(event: Event<PasswordReset<User>>) -> laravel::Result<()> {
    end_all(&event.user).await
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(async || end_idle().await.map(drop)).daily();
}

/// Ends the connections unused for 90 days (BR-CON-12), and drops expired codes and tokens and the apps nobody uses.
/// Returns how many connections it ended.
pub async fn end_idle() -> laravel::Result<u64> {
    let now = laravel::now().timestamp();
    let idle_since = laravel::now().minus(IDLE_DAYS.days()).timestamp();
    // A day longer than they work, so a second use is still noticed.
    let expired_before = laravel::now().minus(1.day()).timestamp();

    let ended = db::query!(
        "UPDATE connections SET ended_at = {now}
         WHERE ended_at IS NULL AND coalesce(last_used_at, created_at) < {idle_since}"
    )
    .update()
    .await?;

    ConnectCode::query()
        .filter(ConnectCode::expires_at.lt(expired_before))
        .delete()
        .await?;
    ConnectToken::query()
        .filter(ConnectToken::expires_at.lt(expired_before))
        .delete()
        .await?;
    // They are out of sight since the connection ended (BR-CON-23).
    db::query!(
        "DELETE FROM reported_schedules USING connections
         WHERE connections.id = reported_schedules.connection_id AND connections.ended_at IS NOT NULL"
    )
    .delete()
    .await?;
    // Anyone can register an app, so the ones that lead to nothing must not pile up.
    db::query!(
        "DELETE FROM connect_clients
         WHERE greatest(last_used_at, created_at) < {idle_since} AND NOT EXISTS (
             SELECT 1 FROM connections
             WHERE connections.client_id = connect_clients.client_id AND connections.ended_at IS NULL
         )"
    )
    .delete()
    .await?;

    Ok(ended)
}

async fn end_if_stolen(connection_id: Uuid, used_at: Timestamp) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    if now <= used_at + REPEAT_SECONDS.seconds() {
        return Ok(());
    }

    update!(Connection::query().filter(Connection::id.eq(connection_id) & Connection::ended_at.is_null()) {
        ended_at: Some(now),
    })
    .await?;

    Ok(())
}

async fn new_tokens(connection: &Connection) -> laravel::Result<Tokens> {
    let now = laravel::now();
    let access_token = str::random(SECRET_CHARS);
    let refresh_token = str::random(SECRET_CHARS);

    for (kind, token, expires_at) in [
        (
            TokenKind::Access,
            &access_token,
            now.timestamp() + ACCESS_SECONDS.seconds(),
        ),
        (
            TokenKind::Refresh,
            &refresh_token,
            now.plus(IDLE_DAYS.days()).timestamp(),
        ),
    ] {
        create!(ConnectToken {
            connection_id: connection.id,
            kind,
            token_hash: hash(token),
            expires_at,
        })
        .await?;
    }

    Ok(Tokens {
        access_token,
        token_type: "Bearer",
        expires_in: ACCESS_SECONDS,
        refresh_token,
        scope: connection.scope.clone(),
    })
}

fn hash(secret: &str) -> String {
    hex::encode(Sha256::digest(secret))
}

/// The S256 code challenge of a verifier: its SHA-256 in unpadded URL-safe Base64 (RFC 7636, section 4.2).
fn s256(verifier: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

    let digest = Sha256::digest(verifier);
    let mut encoded = String::with_capacity(43);
    for chunk in digest.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0_usize, |bits, (place, byte)| {
            bits | usize::from(*byte) << (16 - 8 * place)
        });
        for place in 0..=chunk.len() {
            encoded.push(char::from(ALPHABET[bits >> (18 - 6 * place) & 63]));
        }
    }

    encoded
}
