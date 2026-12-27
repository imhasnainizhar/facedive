//! What a person planned (docs/architecture/runs.md, "Routes"). Apart from `runs.rs` so two people can work at once.

use laravel::prelude::*;

use crate::http::payloads::{RunDetailPayload, RunEnvelope, RunPlanEnvelope, RunPlanPayload};
use crate::models::{Run, RunPlan, User};
use crate::runs::plans::{self, Creation, EditRunPlan, NewRunPlan, RunKey, Started};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewRunPlan>,
) -> laravel::Result<Response> {
    Ok(match plans::create(&user, &input).await? {
        Creation::Created(plan) => shown(&plan, StatusCode::CREATED),
        Creation::Repeated(plan) => shown(&plan, StatusCode::OK),
    })
}

pub async fn show(Params(id): Params<String>, Authenticated(user): Authenticated<User>) -> laravel::Result<Response> {
    let plan = RunPlan::find_live(&user, &id).await?;

    Ok(shown(&plan, StatusCode::OK))
}

pub async fn update(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<EditRunPlan>,
) -> laravel::Result<Response> {
    let plan = plans::edit(&user, &id, &input).await?;

    Ok(shown(&plan, StatusCode::OK))
}

pub async fn destroy(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    plans::cancel(&user, &id).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn restore(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let plan = plans::restore(&user, &id).await?;

    Ok(shown(&plan, StatusCode::OK))
}

pub async fn cancel_day(
    Params((id, day)): Params<(String, String)>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    plans::cancel_day(&user, &id, &day).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn restore_day(
    Params((id, day)): Params<(String, String)>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let plan = plans::restore_day(&user, &id, &day).await?;

    Ok(shown(&plan, StatusCode::OK))
}

pub async fn start(
    Params(id): Params<String>,
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<RunKey>,
) -> laravel::Result<Response> {
    Ok(match plans::start_now(&user, &id, input.key).await? {
        Started::Started(run) => opened(&run, StatusCode::CREATED),
        Started::Repeated(run) => opened(&run, StatusCode::OK),
    })
}

fn shown(plan: &RunPlan, status: StatusCode) -> Response {
    (
        status,
        Json(RunPlanEnvelope {
            plan: RunPlanPayload::from(plan),
        }),
    )
        .into_response()
}

fn opened(run: &Run, status: StatusCode) -> Response {
    (
        status,
        Json(RunEnvelope {
            run: RunDetailPayload::from(run),
        }),
    )
        .into_response()
}
