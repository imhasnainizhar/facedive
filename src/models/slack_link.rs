use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{ConnectionTrouble, SlackWorkspace, User};

/// Which Slack person is which Facedive account (BR-SLK-04), and when that person's plan is due.
#[model]
pub struct SlackLink {
    #[key]
    pub user_id: Uuid,
    pub workspace_id: Uuid,
    pub slack_user_id: String,
    /// Minutes after local midnight; set exactly when `plan_next_at` is (BR-SLK-03).
    pub plan_minute: Option<i16>,
    pub plan_next_at: Option<Timestamp>,
    pub trouble: Option<ConnectionTrouble>,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub workspace: BelongsTo<SlackWorkspace>,
}
