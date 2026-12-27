//! "Plan my week" (BH-MEM-16).

use laravel::prelude::*;

use crate::memory::suggest::DraftWeek;
use crate::models::User;

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<DraftWeek>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
