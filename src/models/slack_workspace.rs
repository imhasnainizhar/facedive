use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// A Slack workspace someone connected, with its bot token: encrypted and never serialised (BR-EXT-02).
#[model]
pub struct SlackWorkspace {
    pub id: Uuid,
    pub team_id: String,
    pub team_name: String,
    pub bot_user_id: String,
    #[serde(skip)]
    pub token: Encrypted<String>,
    pub created_at: Timestamp,
}
