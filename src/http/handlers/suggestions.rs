//! The drafted blocks and the person's answer to them (BH-MEM-19).

use laravel::prelude::*;

use crate::memory::suggest::{SuggestionIds, SuggestionRange};
use crate::models::User;

pub async fn index(
    Authenticated(_user): Authenticated<User>,
    Query(_range): Query<SuggestionRange>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn accept(
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<SuggestionIds>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn dismiss(
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<SuggestionIds>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
