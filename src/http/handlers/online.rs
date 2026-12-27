//! The browser saying that the page is visible and in use (BR-MEM-03).

use laravel::prelude::*;

use crate::models::User;

pub async fn store(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
