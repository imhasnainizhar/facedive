//! The drafted blocks and the person's answer to them (BH-MEM-19).

use laravel::prelude::*;

use crate::http::payloads::{SuggestionPayload, SuggestionsEnvelope};
use crate::memory::suggest::{self, SuggestionIds, SuggestionRange};
use crate::models::User;

pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(range): Query<SuggestionRange>,
) -> laravel::Result<Response> {
    let open = suggest::open_between(&user, range.from, range.to).await?;

    Ok(Json(SuggestionsEnvelope {
        suggestions: open.iter().map(SuggestionPayload::from).collect(),
    })
    .into_response())
}

pub async fn accept(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<SuggestionIds>,
) -> laravel::Result<Response> {
    Ok(Json(suggest::accept(&user, &input.ids).await?).into_response())
}

pub async fn dismiss(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<SuggestionIds>,
) -> laravel::Result<Response> {
    suggest::dismiss(&user, &input.ids).await?;

    Ok(StatusCode::OK.into_response())
}
