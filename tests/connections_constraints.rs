use app::models::User;
use laravel::db;
use laravel::model::create;
use laravel::str::uuid7;
use laravel::testing::prelude::*;

/// The statement is refused, and by the constraint named: a refusal for any other reason fails the test.
fn refused<T: std::fmt::Debug>(constraint: &str, result: laravel::Result<T>) {
    let error = result.expect_err(constraint);
    assert!(error.to_string().contains(constraint), "{constraint}: {error}");
}

#[laravel::test]
async fn the_database_refuses_what_the_slack_and_google_tables_forbid(_app: Application) -> laravel::Result<()> {
    // Five hours ahead of UTC all year, so midnight there is 19:00 the day before in UTC.
    let user = create!(User {
        name: "Ada",
        email: "ada@example.com",
        password: "a-long-password",
        timezone: "Asia/Karachi"
    })
    .await?
    .id;
    let [event, task, workspace, file, key, other] = std::array::from_fn(|_| uuid7());

    // What is allowed goes in, so each refusal below is about the one thing it changes.
    db::query!(
        "INSERT INTO google_accounts (user_id, google_sub, email, access, refresh, expires_at, trouble)
         VALUES ({user}, 'sub', 'ada@gmail.com', 'a', 'r', now(), 'access_lost')"
    )
    .statement()
    .await?;
    db::query!(
        "INSERT INTO events (id, user_id, idempotency_key, title, starts_at, ends_at, google_id, all_day, push)
         VALUES ({event}, {user}, {key}, 'Trip', '2026-12-28T19:00Z', '2026-12-29T19:00Z', 'g1', true, 'create')"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO tasks (id, user_id, title, status) VALUES ({task}, {user}, 'Read', 'todo')")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO slack_workspaces (id, team_id, team_name, bot_user_id, token)
         VALUES ({workspace}, 'T1', 'Team', 'B1', 't')"
    )
    .statement()
    .await?;
    db::query!("INSERT INTO slack_links (user_id, workspace_id, slack_user_id) VALUES ({user}, {workspace}, 'U1')")
        .statement()
        .await?;
    db::query!("INSERT INTO slack_receipts (key, task_id) VALUES ('trigger', {task})")
        .statement()
        .await?;
    db::query!(
        "INSERT INTO task_files (id, task_id, drive_id, name, mime, link)
         VALUES ({file}, {task}, 'd1', 'Plan', 'text/plain', 'https://docs.google.com/document/d/d1')"
    )
    .statement()
    .await?;

    refused(
        "google_accounts_trouble_valid",
        db::query!("UPDATE google_accounts SET trouble = 'tired'")
            .statement()
            .await,
    );
    refused(
        "google_accounts_pkey",
        db::query!("INSERT INTO google_accounts SELECT * FROM google_accounts")
            .statement()
            .await,
    );

    refused(
        "events_user_google_unique",
        db::query!(
            "INSERT INTO events (id, user_id, idempotency_key, title, starts_at, ends_at, google_id)
         VALUES ({other}, {user}, {other}, 'Twin', now(), now() + interval '1 hour', 'g1')"
        )
        .statement()
        .await,
    );
    refused(
        "events_push_valid",
        db::query!("UPDATE events SET push = 'move'").statement().await,
    );
    // Midnight in UTC is not midnight for this person, at the start or at the end.
    refused(
        "events_all_day_at_midnight",
        db::query!("UPDATE events SET starts_at = '2026-12-29T00:00Z'")
            .statement()
            .await,
    );
    refused(
        "events_all_day_at_midnight",
        db::query!("UPDATE events SET ends_at = '2026-12-30T00:00Z'")
            .statement()
            .await,
    );
    // A person who has moved can still have an old all-day event marked deleted.
    db::query!("UPDATE users SET timezone = 'UTC'").statement().await?;
    db::query!("UPDATE events SET deleted_at = now()").statement().await?;

    refused(
        "slack_workspaces_team_unique",
        db::query!(
            "INSERT INTO slack_workspaces (id, team_id, team_name, bot_user_id, token)
         VALUES ({other}, 'T1', 'Copy', 'B2', 't')"
        )
        .statement()
        .await,
    );
    let second = create!(User {
        name: "Bo",
        email: "bo@example.com",
        password: "a-long-password",
        timezone: "UTC"
    })
    .await?
    .id;
    refused(
        "slack_links_workspace_user_unique",
        db::query!(
            "INSERT INTO slack_links (user_id, workspace_id, slack_user_id) VALUES ({second}, {workspace}, 'U1')"
        )
        .statement()
        .await,
    );
    refused(
        "slack_links_pkey",
        db::query!("INSERT INTO slack_links (user_id, workspace_id, slack_user_id) VALUES ({user}, {workspace}, 'U2')")
            .statement()
            .await,
    );
    refused(
        "slack_links_plan_both_or_neither",
        db::query!("UPDATE slack_links SET plan_minute = 480").statement().await,
    );
    refused(
        "slack_links_plan_both_or_neither",
        db::query!("UPDATE slack_links SET plan_next_at = now()")
            .statement()
            .await,
    );
    refused(
        "slack_links_plan_minute_in_day",
        db::query!("UPDATE slack_links SET plan_minute = 1440, plan_next_at = now()")
            .statement()
            .await,
    );
    refused(
        "slack_receipts_pkey",
        db::query!("INSERT INTO slack_receipts (key, task_id) VALUES ('trigger', {task})")
            .statement()
            .await,
    );

    refused(
        "task_files_task_drive_unique",
        db::query!(
            "INSERT INTO task_files (id, task_id, drive_id, name, mime, link)
         VALUES ({other}, {task}, 'd1', 'Again', 'text/plain', 'https://drive.google.com/file/d/d1')"
        )
        .statement()
        .await,
    );
    refused(
        "task_files_name_length",
        db::query!("UPDATE task_files SET name = ''").statement().await,
    );
    refused(
        "task_files_name_length",
        db::query!("UPDATE task_files SET name = repeat('a', 301)")
            .statement()
            .await,
    );
    for link in [
        "http://drive.google.com/x",
        "https://google.com.evil.example/x",
        "https://evilgoogle.com/x",
        "https://evil.example/https://drive.google.com/x",
        "https://drive.google.com@evil.example/x",
    ] {
        refused(
            "task_files_link_on_google",
            db::query!("UPDATE task_files SET link = {link}").statement().await,
        );
    }

    // Removing the task takes its files with it.
    db::query!("DELETE FROM tasks").statement().await?;
    let files = db::query!("SELECT count(*) FROM task_files").scalar::<i64>().await?;
    assert_eq!(files, Some(0));

    Ok(())
}
