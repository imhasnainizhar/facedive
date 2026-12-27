//! What a person planned (docs/architecture/runs.md, "Routes").

use laravel::prelude::*;
use serde::{Deserialize, Serialize};

use super::runs::detail_of;
use crate::http::payloads::{KeyUsedPayload, RunPlanEnvelope};
use crate::models::{RunPlan, User};
use crate::runs::plans::{self, Creation, EditRunPlan, NewRunPlan, RunKey};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<NewRunPlan>,
) -> laravel::Result<Response> {
    Ok(match plans::create(&user, &input).await? {
        Creation::Created(plan) => shown(&plan, StatusCode::CREATED),
        Creation::Repeated(plan) => shown(&plan, StatusCode::OK),
        Creation::Differs(plan) => (StatusCode::CONFLICT, Json(KeyUsedPayload::from(&plan))).into_response(),
    })
}

#[laravel::query]
pub struct PlanQuery {
    by: Option<PlanBy>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum PlanBy {
    /// The id in the path is the key of the save that made the plan: a form whose answer was lost asks what became of it.
    Key,
}

pub async fn show(
    Params(id): Params<String>,
    Query(query): Query<PlanQuery>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Response> {
    let plan = match query.by {
        Some(PlanBy::Key) => plans::made_with(&user, &id).await?,
        None => RunPlan::find_live(&user, &id).await?,
    };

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
    let (run, status) = plans::start_now(&user, &id, input.key).await?.into_parts();

    Ok((status, Json(detail_of(&run).await?)).into_response())
}

fn shown(plan: &RunPlan, status: StatusCode) -> Response {
    (status, Json(RunPlanEnvelope::from(plan))).into_response()
}
