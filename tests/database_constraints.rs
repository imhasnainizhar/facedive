use app::models::{Task, TaskStatus, User};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::date;

async fn user(email: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email,
        password: "a-long-password",
        timezone: "UTC"
    })
    .await
}

#[laravel::test]
async fn the_database_refuses_two_users_whose_emails_differ_only_in_case(_app: Application) -> laravel::Result<()> {
    user("Ada@Example.com").await?;

    let second = user("ada@example.com")
        .await
        .expect_err("the same email in another case must be refused");

    assert!(db::is_unique_violation(&second), "{second}");

    Ok(())
}

#[laravel::test]
async fn the_database_refuses_a_task_with_a_start_time_but_no_date(_app: Application) -> laravel::Result<()> {
    let owner = user("owner@example.com").await?;

    // With a date the same task is accepted, so the refusal below is about the missing date.
    create!(Task {
        user: &owner,
        title: "Call the bank",
        status: TaskStatus::Todo,
        due_on: Some(date(2026, 12, 29)),
        start_minute: Some(600),
        duration_minutes: Some(30),
    })
    .await?;

    let undated = create!(Task {
        user: &owner,
        title: "Call the bank",
        status: TaskStatus::Todo,
        start_minute: Some(600),
        duration_minutes: Some(30),
    })
    .await
    .expect_err("a start time without a date must be refused");

    assert!(db::is_check_violation(&undated), "{undated}");

    Ok(())
}
