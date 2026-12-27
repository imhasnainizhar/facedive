//! Drive files attached to a task.

use laravel::prelude::*;
use serde_json::json;

use crate::http::payloads::{TaskFileEnvelope, TaskFilePayload};
use crate::models::{TaskFile, User};
use crate::planner::files::{self, Attached, MAX_PER_TASK, NewTaskFile};

pub async fn store(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewTaskFile>,
) -> laravel::Result<Response> {
    Ok(match files::attach(&user, &id, &input).await? {
        Attached::Created(file) => shown(&file, StatusCode::CREATED),
        Attached::Repeated(file) => shown(&file, StatusCode::OK),
        Attached::TooMany => (
            StatusCode::CONFLICT,
            Json(json!({ "code": "too_many", "message": format!("A task holds at most {MAX_PER_TASK} files.") })),
        )
            .into_response(),
    })
}

pub async fn destroy(
    Params((id, file)): Params<(String, String)>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    files::detach(&user, &id, &file).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

fn shown(file: &TaskFile, status: StatusCode) -> Response {
    let file = TaskFilePayload::from(file);

    (status, Json(TaskFileEnvelope { file })).into_response()
}
