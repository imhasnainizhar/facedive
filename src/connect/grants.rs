//! Codes, tokens, refresh and ending a connection. Codes and tokens are random, 256 bits, and stored only as SHA-256
//! (docs/architecture/connector.md, "Decisions").

use serde::Serialize;

use crate::connect::{not_built, unbuilt};
use crate::models::{Connection, User};

/// What the person allowed, to be bound into a code.
#[derive(Debug, Clone)]
pub struct CodeRequest {
    pub user_id: laravel::str::Uuid,
    pub client_id: String,
    pub redirect_uri: String,
    /// The S256 code challenge.
    pub challenge: String,
    /// Our `/mcp` address: the only place the token will work.
    pub resource: String,
    pub scope: String,
}

/// The exchange of a code for tokens, as the form of POST /oauth/token sends it.
#[derive(Debug, Clone)]
pub struct CodeExchange<'a> {
    pub client_id: &'a str,
    pub code: &'a str,
    pub redirect_uri: &'a str,
    pub code_verifier: &'a str,
    pub resource: Option<&'a str>,
}

/// The answer of POST /oauth/token.
#[derive(Debug, Serialize)]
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

/// Stores a code for what the person allowed and returns it in the clear, once. It lives 60 seconds and works once.
pub async fn issue_code(_request: &CodeRequest) -> laravel::Result<String> {
    not_built()
}

/// Spends a code and makes the connection with its first tokens. A code used twice ends the connection it made, except
/// within 30 seconds, which is taken as a lost answer and only refused.
pub async fn exchange_code(_exchange: &CodeExchange<'_>) -> Result<Tokens, GrantError> {
    Err(GrantError::Failed(unbuilt()))
}

/// Trades a refresh token for a new pair; the old refresh token stops working. A refresh token used twice ends the
/// connection, except within 30 seconds.
pub async fn refresh(_client_id: &str, _refresh_token: &str, _resource: Option<&str>) -> Result<Tokens, GrantError> {
    Err(GrantError::Failed(unbuilt()))
}

/// The caller an access token stands for, and the connection's last use noted. `None` when the token is unknown,
/// expired, or its connection has ended.
pub async fn authenticate(_access_token: &str) -> laravel::Result<Option<Caller>> {
    not_built()
}

/// Ends one of the person's connections: its tokens stop working from the app's next request (BH-CON-09). 404 for
/// another person's.
pub async fn end(_user: &User, _connection_id: &str) -> laravel::Result<()> {
    not_built()
}

/// Ends every connection of the person, when their password changes or is reset (BR-CON-12).
pub async fn end_all(_user: &User) -> laravel::Result<()> {
    not_built()
}

/// Ends the connections unused for 90 days (BR-CON-12) and drops expired codes. Returns how many it ended.
pub async fn end_idle() -> laravel::Result<u64> {
    not_built()
}
