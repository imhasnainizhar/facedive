//! A person's memories, their two switches, and the hours they were online.

use laravel::str::Uuid;
use laravel::time::civil::Date;

use crate::http::payloads::{MemorySettingsPayload, RememberedPayload};
use crate::models::{Memory, MemoryKind, User};

/// The body of POST /memories and PATCH /memories/{id}.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInput {
    pub kind: MemoryKind,
    #[validate(required, max_length(300))]
    pub text: String,
    pub happened_on: Option<Date>,
}

/// The body of PATCH /settings/memory.
#[laravel::input]
#[validate(authenticated)]
pub struct MemorySwitches {
    pub learns: Option<bool>,
    pub uses: Option<bool>,
}

pub async fn settings(_user: &User) -> laravel::Result<MemorySettingsPayload> {
    todo!()
}

pub async fn add(_user: &User, _input: &MemoryInput) -> laravel::Result<Memory> {
    todo!()
}

/// 404 for another person's memory, a deleted one and a malformed id.
pub async fn edit(_user: &User, _id: &str, _input: &MemoryInput) -> laravel::Result<Memory> {
    todo!()
}

pub async fn delete(_user: &User, _id: &str) -> laravel::Result<()> {
    todo!()
}

pub async fn delete_all(_user: &User) -> laravel::Result<()> {
    todo!()
}

pub async fn switch(_user: User, _switches: &MemorySwitches) -> laravel::Result<()> {
    todo!()
}

/// The "Remembered" lines for these ids, as this person's memories are now.
pub async fn remembered(_user_id: Uuid, _ids: &[Uuid]) -> laravel::Result<Vec<RememberedPayload>> {
    todo!()
}

/// Marks the person's current hour, unless learning is off (BR-MEM-14).
pub async fn note_online(_user: &User) -> laravel::Result<()> {
    todo!()
}
