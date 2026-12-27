use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::Task;

/// A Drive file attached to a task, never its content (BR-DRV-01).
#[model]
pub struct TaskFile {
    pub id: Uuid,
    pub task_id: Uuid,
    pub drive_id: String,
    pub name: String,
    pub mime: String,
    pub link: String,
    pub created_at: Timestamp,

    #[belongs_to]
    pub task: BelongsTo<Task>,
}

/// An https address on google.com, read the way the table's constraint reads it.
pub fn on_google(link: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or_default();

    (host == "google.com" || host.ends_with(".google.com"))
        && host
            .split('.')
            .all(|label| !label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        && !link.chars().any(|c| c.is_control() || c.is_whitespace())
}
