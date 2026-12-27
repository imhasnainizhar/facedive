use laravel::prelude::*;

use crate::http::payloads::{TaskCreatedPayload, TaskEnvelope, TaskLimitPayload, TaskPayload};
use crate::models::{Task, User};
use crate::planner::tasks::{Creation, EditTask, NewTask};
use crate::planner::{self, tasks};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewTask>,
) -> laravel::Result<Response> {
    match tasks::create(&user, &input).await? {
        Creation::Created(task) => created(&user, task, StatusCode::CREATED).await,
        Creation::Repeated(task) => created(&user, task, StatusCode::OK).await,
        Creation::AtLimit => Ok((
            StatusCode::CONFLICT,
            Json(TaskLimitPayload {
                code: "task_limit",
                message: tasks::limit_message(),
            }),
        )
            .into_response()),
    }
}

pub async fn update(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<EditTask>,
) -> laravel::Result<Response> {
    let edited = tasks::edit(&user, &id, &input).await?;

    shown(&edited.after).await
}

pub async fn destroy(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    tasks::delete(&user, &id).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn restore(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let task = tasks::restore(&user, &id).await?;

    shown(&task).await
}

async fn shown(task: &Task) -> laravel::Result<Response> {
    Ok(Json(TaskEnvelope {
        task: TaskPayload::of(task).await?,
    })
    .into_response())
}

async fn created(user: &User, task: Task, status: StatusCode) -> laravel::Result<Response> {
    let limit = planner::limit_for(user).await?;

    Ok((
        status,
        Json(TaskCreatedPayload {
            task: TaskPayload::of(&task).await?,
            limit,
        }),
    )
        .into_response())
}
