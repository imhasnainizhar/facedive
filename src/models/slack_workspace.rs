use laravel::crypt;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// A Slack workspace someone connected, with its bot token: encrypted and never serialised (BR-EXT-02). The column is
/// not `Encrypted`, so a row whose token no key opens any more still loads.
#[model]
pub struct SlackWorkspace {
    pub id: Uuid,
    pub team_id: String,
    pub team_name: String,
    pub bot_user_id: String,
    #[serde(skip)]
    pub token: String,
    pub created_at: Timestamp,
}

impl SlackWorkspace {
    /// `None` when the token cannot be read with the keys of this installation: its access is lost.
    pub fn bot_token(&self) -> Option<String> {
        crypt::decrypt_string(&self.token).ok()
    }
}
