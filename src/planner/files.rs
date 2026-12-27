//! Drive files attached to a task (BR-DRV-01): the only code that attaches and detaches one.

use std::collections::HashMap;

use laravel::db;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::validation::{Validate, invalid};

use crate::models::{Task, TaskFile, User};
use crate::planner::parse_id;

/// The most files one task holds.
pub const MAX_PER_TASK: usize = 10;

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewTaskFile {
    #[validate(required, max_length(200))]
    pub drive_id: String,
    #[validate(required, max_length(300))]
    pub name: String,
    #[validate(required, max_length(200))]
    pub mime: String,
    #[validate(required, max_length(2000))]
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
pub async fn attach(user: &User, task_id: &str, input: &NewTaskFile) -> laravel::Result<Attached> {
    if user.limits_on() {
        return Err(laravel::abort_with(403, "Drive files are part of Pro."));
    }
    input.validate().await?;
    // The database refuses a control character with an error of its own.
    if [&input.drive_id, &input.mime].iter().any(|text| has_control(text)) || has_control(&input.name) {
        invalid!(name => "This file cannot be attached.");
    }
    if !on_google(&input.link) {
        invalid!(link => "This is not a link to a file in Google Drive.");
    }

    db::transaction(async |_| {
        // Holding the task keeps two requests from both taking the last place.
        let task = Task::lock_live(user, task_id).await?;
        let held = TaskFile::query().filter(TaskFile::task_id.eq(task.id)).get().await?;
        let count = held.len();

        if let Some(file) = held.into_iter().find(|file| file.drive_id == input.drive_id) {
            return Ok(Attached::Repeated(file));
        }
        if count >= MAX_PER_TASK {
            return Ok(Attached::TooMany);
        }

        let file = create!(TaskFile {
            task_id: task.id,
            drive_id: &input.drive_id,
            name: &input.name,
            mime: &input.mime,
            link: &input.link,
        })
        .await?;

        Ok(Attached::Created(file))
    })
    .await
}

/// 404 for a task that is not the person's, or a file that is not on it.
pub async fn detach(user: &User, task_id: &str, file_id: &str) -> laravel::Result<()> {
    let task = Task::find_live(user, task_id).await?;
    let removed = TaskFile::query()
        .filter(TaskFile::task_id.eq(task.id) & TaskFile::id.eq(parse_id(file_id)?))
        .delete()
        .await?;

    if removed == 0 {
        return Err(laravel::abort(404));
    }

    Ok(())
}

/// The files of these tasks, by task, oldest first. The caller has already checked whose the tasks are.
pub async fn of(tasks: &[Uuid]) -> laravel::Result<HashMap<Uuid, Vec<TaskFile>>> {
    let files: Vec<TaskFile> = TaskFile::query()
        .filter(TaskFile::task_id.is_in(tasks.to_vec()))
        .order_by(TaskFile::created_at.asc())
        .order_by(TaskFile::id.asc())
        .get()
        .await?;

    let mut by_task: HashMap<Uuid, Vec<TaskFile>> = HashMap::new();
    for file in files {
        by_task.entry(file.task_id).or_default().push(file);
    }

    Ok(by_task)
}

fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// An https address on google.com, read the way the table's constraint reads it.
fn on_google(link: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or_default();

    (host == "google.com" || host.ends_with(".google.com"))
        && host
            .split('.')
            .all(|label| !label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        && !link.chars().any(|c| c.is_control() || c.is_whitespace())
}
