use app::models::{Event, EventSource, Task, TaskStatus, User};
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, Connection, DatabaseManager};
use laravel::model::create;
use laravel::str::uuid7;
use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;

/// The shared test database runs a whole test on one connection, where no two edits can overlap. This test gets a
/// database of its own.
fn own_database() -> String {
    format!("facedive_edits_{}", std::process::id())
}

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!("{}/{database}", base.rsplit_once('/').expect("a database URL").0)
}

fn overlapping() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("INERTIA_SSR", "false"),
            ("FACEDIVE_MODE", "self-host"),
        ])
        .with_env("DATABASE_URL", database_url(&own_database()))
        .create()
}

/// Sends `request` while another edit of the same row, `sql`, is made but not yet committed.
async fn during(
    other_tab: &Connection,
    sql: String,
    request: impl Future<Output = TestResponse>,
) -> laravel::Result<TestResponse> {
    let mut edit = other_tab.begin().await?;
    edit.query(AssertSqlSafe(sql)).statement().await?;

    let commit_once_the_request_waits = async {
        for _ in 0..500 {
            let waiting: Option<i64> = other_tab
                .query(
                    "SELECT count(*) FROM pg_stat_activity
                     WHERE datname = current_database() AND wait_event_type = 'Lock'",
                )
                .scalar()
                .await?;
            if waiting > Some(0) {
                break;
            }
            task::sleep(10.milliseconds()).await;
        }

        edit.commit().await
    };

    let (response, committed) = task::join!(request, commit_once_the_request_waits);
    committed?;

    Ok(response)
}

#[laravel::test(app = overlapping)]
async fn an_edit_is_checked_against_the_one_that_got_there_first(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        let other_tab = databases.connect(ConnectionConfig::new(database_url(&own_database())))?;
        let user = User::factory().create().await?;
        let task = create!(Task {
            user: &user,
            title: "Report",
            status: TaskStatus::Todo,
            due_on: Some(date(2026, 12, 29)),
        })
        .await?;
        let event = create!(Event {
            user: &user,
            idempotency_key: uuid7(),
            title: "Review",
            starts_at: "2026-12-29T10:00:00Z".parse::<Timestamp>()?,
            ends_at: "2026-12-29T12:00:00Z".parse::<Timestamp>()?,
            source: EventSource::Own,
        })
        .await?;

        let start_time = during(
            &other_tab,
            format!("UPDATE tasks SET due_on = NULL WHERE id = '{}'", task.id),
            app.patch(format!("/tasks/{}", task.id))
                .acting_as(&user)
                .json(json!({ "startMinute": 600 }))
                .into_future(),
        )
        .await?;
        let later_start = during(
            &other_tab,
            format!(
                "UPDATE events SET ends_at = '2026-12-29T11:00:00Z' WHERE id = '{}'",
                event.id
            ),
            app.patch(format!("/events/{}", event.id))
                .acting_as(&user)
                .json(json!({ "startsAt": "2026-12-29T11:30:00Z" }))
                .into_future(),
        )
        .await?;

        Ok::<_, laravel::Error>((start_time, later_start))
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    let (start_time, later_start) = outcome?;
    start_time.assert_unprocessable().assert_invalid(&["startMinute"]);
    later_start.assert_unprocessable().assert_invalid(&["endsAt"]);

    Ok(())
}
