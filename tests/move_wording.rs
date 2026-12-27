//! What a change says of a task that moved within its day.

mod common;

use app::agent::item::{Item, edit_detail};
use app::models::{Task, TaskStatus};
use common::person;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::date;

#[laravel::test]
async fn a_move_within_one_day_names_the_day_once(_app: Application) -> laravel::Result<()> {
    let ada = person("ada@example.com").await?;
    let dated = create!(Task {
        user: &ada,
        title: "Report",
        status: TaskStatus::Todo,
        due_on: Some(date(2026, 12, 30)),
    })
    .await?;
    let mut timed = dated.clone();
    (timed.start_minute, timed.duration_minutes) = (Some(900), Some(45));
    let mut later = timed.clone();
    later.start_minute = Some(960);
    let says = |was: &Task, now: &Task| edit_detail(&ada, &Item::Task(was.clone()), &Item::Task(now.clone()));

    assert_eq!(says(&dated, &timed), "Set for 15:00 to 15:45 on Wed 30 Dec");
    assert_eq!(
        says(&timed, &later),
        "Time on Wed 30 Dec changed from 15:00 to 15:45 into 16:00 to 16:45"
    );
    assert_eq!(says(&timed, &dated), "Time removed on Wed 30 Dec, was 15:00 to 15:45");

    Ok(())
}
