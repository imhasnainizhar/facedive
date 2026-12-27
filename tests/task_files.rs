use app::agent::tools::{self, PlannerAgent, TaskState};
use app::models::{Plan, Task, TaskFile, TaskStatus, User};
use laravel::model::{create, update};
use laravel::str::{Uuid, uuid7};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

fn platform() -> Application {
    app::testing::configure().with_env("FACEDIVE_MODE", "platform").create()
}

async fn person() -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email: format!("{}@example.com", uuid7()),
        password: "a-long-password",
        timezone: "UTC",
    })
    .await
}

async fn task(user: &User) -> laravel::Result<Task> {
    create!(Task {
        user: user,
        title: "Plan the offsite",
        status: TaskStatus::Todo,
    })
    .await
}

fn file(drive_id: &str) -> serde_json::Value {
    json!({
        "driveId": drive_id,
        "name": format!("{drive_id}.pdf"),
        "mime": "application/pdf",
        "link": format!("https://drive.google.com/file/d/{drive_id}/view?usp=drive_web"),
    })
}

async fn attach(app: &Application, user: &User, task: &Task, body: serde_json::Value) -> TestResponse {
    app.post(format!("/tasks/{}/files", task.id))
        .acting_as(user)
        .json(body)
        .await
}

async fn held(task: &Task) -> laravel::Result<u64> {
    TaskFile::query().filter(TaskFile::task_id.eq(task.id)).count().await
}

#[laravel::test]
async fn the_11th_file_is_refused_and_one_already_there_is_not_added_twice(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let task = task(&user).await?;

    let first = attach(&app, &user, &task, file("f1")).await;
    first.assert_created();
    for number in 2..=10 {
        attach(&app, &user, &task, file(&format!("f{number}")))
            .await
            .assert_created();
    }

    attach(&app, &user, &task, file("f11"))
        .await
        .assert_status(409)
        .assert_json(json!({ "code": "too_many" }));
    // On a full task too, the same file answers with the one that is there.
    let again = attach(&app, &user, &task, file("f1")).await;
    again.assert_ok();
    assert_eq!(again.json()["file"]["id"], first.json()["file"]["id"]);
    assert_eq!(held(&task).await?, 10);

    Ok(())
}

#[laravel::test]
async fn no_file_is_added_to_or_removed_from_a_task_that_is_not_the_persons(app: Application) -> laravel::Result<()> {
    let owner = person().await?;
    let other = person().await?;
    let mut theirs = task(&owner).await?;
    let attached = attach(&app, &owner, &theirs, file("mine")).await;
    let path = format!(
        "/tasks/{}/files/{}",
        theirs.id,
        attached.json()["file"]["id"].as_str().expect("the file's id")
    );

    attach(&app, &other, &theirs, file("intruder")).await.assert_status(404);
    app.delete(&path).acting_as(&other).await.assert_status(404);
    // A file of theirs is not reachable through a task of one's own either.
    let own = task(&other).await?;
    let file_id = path.rsplit('/').next().expect("the file's id");
    app.delete(format!("/tasks/{}/files/{file_id}", own.id))
        .acting_as(&other)
        .await
        .assert_status(404);
    assert_eq!(held(&theirs).await?, 1);

    update!(theirs {
        deleted_at: Some(laravel::now().timestamp())
    })
    .await?;
    attach(&app, &owner, &theirs, file("late")).await.assert_status(404);
    app.delete(&path).acting_as(&owner).await.assert_status(404);
    assert_eq!(held(&theirs).await?, 1);

    Ok(())
}

#[laravel::test]
async fn only_an_https_link_on_google_com_is_kept(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let task = task(&user).await?;

    for link in [
        "javascript:alert(1)",
        "http://drive.google.com/file/d/a/view",
        "https://google.com.evil.example/a",
        "https://evilgoogle.com/a",
        "https://evil.example/google.com/a",
        "https://google.com@evil.example/a",
        "https://evil.example\\@drive.google.com/a",
    ] {
        let mut body = file("a");
        body["link"] = json!(link);
        let refused = attach(&app, &user, &task, body).await;
        assert!(refused.json()["errors"]["link"][0].is_string(), "{link}");
        refused.assert_status(422);
    }
    assert_eq!(held(&task).await?, 0);

    Ok(())
}

#[laravel::test]
async fn a_tasks_files_come_with_it_and_the_agent_reads_their_names_only(app: Application) -> laravel::Result<()> {
    let user = person().await?;
    let task = task(&user).await?;
    let file_id = attach(&app, &user, &task, file("budget")).await.json()["file"]["id"].clone();

    // An edit that sent an empty list would take the files off the screen.
    app.patch(format!("/tasks/{}", task.id))
        .acting_as(&user)
        .json(json!({ "title": "Plan the offsite in May" }))
        .await
        .assert_json(json!({ "task": { "files": [{ "id": file_id, "name": "budget.pdf" }] } }));

    let agent = PlannerAgent {
        user_id: user.id,
        turn_id: Uuid::nil(),
    };
    let found = tools::find_tasks(&agent, None, TaskState::Open).await?;
    let line = found["tasks"][0].as_str().expect("a line");
    assert!(line.ends_with(r#"| files: "budget.pdf""#), "{line}");
    assert!(!line.contains("google.com"), "{line}");

    Ok(())
}

#[laravel::test(app = platform)]
async fn attaching_is_part_of_pro_on_the_platform(app: Application) -> laravel::Result<()> {
    let mut user = person().await?;
    let task = task(&user).await?;

    attach(&app, &user, &task, file("a")).await.assert_status(403);
    update!(user { plan: Plan::Pro }).await?;
    attach(&app, &user, &task, file("a")).await.assert_created();

    Ok(())
}
