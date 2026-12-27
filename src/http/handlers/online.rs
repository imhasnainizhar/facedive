//! The browser saying that the page is visible and in use (BR-MEM-03).

use laravel::prelude::*;

use crate::memory::store;
use crate::models::User;

pub async fn store(Authenticated(user): Authenticated<User>) -> laravel::Result<StatusCode> {
    store::note_online(&user).await?;

    Ok(StatusCode::NO_CONTENT)
}
