use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// A schedule an app says it has on its own side (BR-RUN-08). Its words are the app's: shown as text, never acted on.
#[model]
pub struct ReportedSchedule {
    pub id: Uuid,
    pub connection_id: Uuid,
    pub name: String,
    /// When it runs, in the app's words, like "every weekday at 9".
    pub runs_when: String,
    pub next_at: Option<Timestamp>,
    pub seen_at: Timestamp,
}
