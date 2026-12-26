use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// One row per task ever created. It is never updated or deleted with the task, so the monthly count cannot shrink
/// (TSK-09). `task_id` has no foreign key on purpose.
#[model]
pub struct TaskCreation {
    pub id: Uuid,
    pub user_id: Uuid,
    pub idempotency_key: Uuid,
    pub task_id: Uuid,
    /// `YYYY-MM` in the person's time zone at creation.
    pub created_on_local_month: String,
    pub created_at: Timestamp,
}
