//! "Plan my week" (BH-MEM-16).

use laravel::prelude::*;

use crate::agent::{Sent, run};
use crate::http::payloads::{ChatPayload, StartedTurnPayload};
use crate::memory::suggest::{self, DraftWeek};
use crate::models::User;

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<DraftWeek>,
) -> laravel::Result<Response> {
    let Sent { chat, turn, .. } = suggest::draft_week(&user, input.week_start).await?;

    Ok((
        StatusCode::CREATED,
        Json(StartedTurnPayload {
            chat: ChatPayload::from(&chat),
            turn: run::shown(&turn).await?,
        }),
    )
        .into_response())
}
