//! Habits, counted from the last 56 days of tasks and events when asked for and never stored (BR-MEM-08).

use crate::http::payloads::HabitPayload;
use crate::models::User;

/// None until the person has used Facedive for two weeks.
pub async fn of(_user: &User) -> laravel::Result<Vec<HabitPayload>> {
    todo!()
}
