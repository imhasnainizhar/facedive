use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::Task;

/// A Drive file attached to a task: its name, kind and link only (BR-DRV-01).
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
