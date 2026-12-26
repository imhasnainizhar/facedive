use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::payloads::{DoneTasksPayload, TaskPayload};
use crate::models::User;
use crate::planner::{DoneCursor, DonePage};

/// `before` is the `moreDone` of the page before this one.
#[laravel::query]
pub struct DoneQuery {
    before: Option<String>,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(query): Query<DoneQuery>,
) -> laravel::Result<Json<DoneTasksPayload>> {
    let Some(before) = query.before.and_then(|before| before.parse::<DoneCursor>().ok()) else {
        invalid!(before => "Reload the page to see more finished tasks.");
    };

    let page = DonePage::load(&user, Some(before)).await?;

    Ok(Json(DoneTasksPayload {
        tasks: page.tasks.iter().map(TaskPayload::from).collect(),
        more_done: page.more.map(|more| more.to_string()),
    }))
}
