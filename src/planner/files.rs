//! Drive files attached to a task (BR-DRV-01): the only code that attaches and detaches one.

use std::collections::HashMap;

use laravel::str::Uuid;

use crate::models::{TaskFile, User};

/// The most files one task holds.
pub const MAX_PER_TASK: usize = 10;

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewTaskFile {
    #[validate(required)]
    pub drive_id: String,
    #[validate(required, max_length(300))]
    pub name: String,
    #[validate(required)]
    pub mime: String,
    #[validate(required)]
    pub link: String,
}

pub enum Attached {
    Created(TaskFile),
    /// The task already has this Drive file.
    Repeated(TaskFile),
    /// The task already holds `MAX_PER_TASK` others.
    TooMany,
}

/// 404 for a task that is not the person's.
pub async fn attach(_user: &User, _task_id: &str, _input: &NewTaskFile) -> laravel::Result<Attached> {
    todo!()
}

/// 404 for a task that is not the person's, or a file that is not on it.
pub async fn detach(_user: &User, _task_id: &str, _file_id: &str) -> laravel::Result<()> {
    todo!()
}

/// The files of these tasks, by task, oldest first. The caller has already checked whose the tasks are.
pub async fn of(_tasks: &[Uuid]) -> laravel::Result<HashMap<Uuid, Vec<TaskFile>>> {
    todo!()
}
