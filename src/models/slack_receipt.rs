use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// A request that has made its task, by Slack's trigger id (BR-SLK-06).
#[model]
pub struct SlackReceipt {
    #[key]
    pub key: String,
    pub task_id: Uuid,
    pub created_at: Timestamp,
}
