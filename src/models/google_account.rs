use laravel::crypt::Encrypted;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// Why a connection to Google or Slack stopped working (BR-EXT-03).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionTrouble {
    AccessLost,
    /// This installation cannot use Google's API; connecting again would not help. Google Calendar only.
    Unavailable,
}

/// A person's connection to their Google calendar. Both tokens are stored encrypted and never serialised (BR-EXT-02).
#[model]
pub struct GoogleAccount {
    #[key]
    pub user_id: Uuid,
    pub google_sub: String,
    pub email: String,
    #[serde(skip)]
    #[column("access")]
    pub access_token: Encrypted<String>,
    #[serde(skip)]
    #[column("refresh")]
    pub refresh_token: Encrypted<String>,
    pub expires_at: Timestamp,
    pub sync_token: Option<String>,
    pub full_sync_at: Option<Timestamp>,
    #[default]
    pub next_sync_at: Timestamp,
    pub synced_at: Option<Timestamp>,
    pub lease_until: Option<Timestamp>,
    pub trouble: Option<ConnectionTrouble>,
    #[default]
    pub connected_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
