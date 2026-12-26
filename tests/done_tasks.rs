use app::models::{Task, TaskStatus, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;

/// `count` tasks titled 1, 2, 3... finished long ago, three in every minute.
async fn finished(user: &User, count: i64) -> laravel::Result<()> {
    let start: Timestamp = "2020-01-01T00:00:00Z".parse()?;

    for number in 1..=count {
        create!(Task {
            user: user,
            title: number.to_string(),
            status: TaskStatus::Done,
            done_at: Some(start + (number / 3).minutes()),
        })
        .await?;
    }

    Ok(())
}

fn numbers(tasks: &serde_json::Value) -> Vec<i64> {
    tasks
        .as_array()
        .expect("a list of tasks")
        .iter()
        .map(|task| task["title"].as_str().unwrap().parse().unwrap())
        .collect()
}

#[laravel::test]
async fn every_finished_task_is_reached_fifty_at_a_time_latest_first(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    finished(&user, 120).await?;
    finished(&stranger, 3).await?;
    let more = async |cursor: &str| {
        app.get(format!("/tasks/done?before={cursor}"))
            .acting_as(&user)
            .header("accept", "application/json")
            .await
    };

    let (mut first, mut cursor) = (Vec::new(), String::new());
    app.get("/calendar")
        .acting_as(&user)
        .await
        .assert_inertia()
        .satisfies("listTasks", |tasks: serde_json::Value| {
            first = numbers(&tasks);
            true
        })
        .satisfies("moreDone", |more: String| {
            cursor = more;
            true
        });
    let second = more(&cursor).await;
    second.assert_ok();
    let second = second.json();
    let last = more(second["moreDone"].as_str().expect("a cursor")).await.json();
    assert_eq!(last["moreDone"], serde_json::Value::Null);
    assert_eq!(last["tasks"][19]["doneAt"], "2020-01-01T00:00:00Z");

    // Both page ends fall between tasks finished at the same moment: none is skipped or shown twice.
    let pages = [first, numbers(&second["tasks"]), numbers(&last["tasks"])];
    assert_eq!(pages.each_ref().map(Vec::len), [50, 50, 20]);
    assert!(
        pages[1..].concat().is_sorted_by_key(|number| -(number / 3)),
        "{pages:?}"
    );
    assert!(pages[0].iter().min() >= pages[1].iter().max().map(|latest| latest - 2).as_ref());
    let mut all = pages.concat();
    all.sort_unstable();
    assert_eq!(all, (1..=120).collect::<Vec<_>>());

    for made_up in ["", "banana", "9999999999999999999.x"] {
        more(made_up).await.assert_unprocessable().assert_invalid(&["before"]);
    }

    Ok(())
}
