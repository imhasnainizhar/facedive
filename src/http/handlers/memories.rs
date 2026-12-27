//! Memories and Settings > Memory (docs/architecture/memory.md, "Types and routes").

use laravel::prelude::*;

use crate::memory::store::{MemoryInput, MemorySwitches};
use crate::models::User;

pub async fn show(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn update_settings(
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<MemorySwitches>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn store(
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<MemoryInput>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn update(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
    Valid(_input): Valid<MemoryInput>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn destroy(
    Params(_id): Params<String>,
    Authenticated(_user): Authenticated<User>,
) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}

pub async fn destroy_all(Authenticated(_user): Authenticated<User>) -> laravel::Result<Response> {
    Err(laravel::abort(501))
}
