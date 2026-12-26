use app::agent::changes::{self, CHANGED_SINCE};
use app::agent::tools::{self, ItemRef, PlannerAgent};
use app::models::{AiChange, AiChat, AiTurn, ChangeState, ItemKind, Provider, Task, TaskStatus, User};
use app::planner::tasks::{self, EditTask};
use laravel::model::{create, update};
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::validation::Sometimes;

async fn agent_for(email: &str) -> laravel::Result<(User, PlannerAgent)> {
    let user = create!(User {
        name: "Ada",
        email,
        password: "a-long-password",
        timezone: "UTC"
    })
    .await?;
    let chat = create!(AiChat {
        user: &user,
        title: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
        model_name: "Claude Sonnet 5.5",
    })
    .await?;
    let turn = create!(AiTurn {
        chat_id: chat.id,
        user_id: user.id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider: Provider::Anthropic,
        model: "claude-sonnet-5-5",
    })
    .await?;

    Ok((
        user.clone(),
        PlannerAgent {
            user_id: user.id,
            turn_id: turn.id,
        },
    ))
}

fn id_of(result: &serde_json::Value) -> String {
    result["id"].as_str().expect("the result names the id").to_owned()
}

async fn add(agent: &PlannerAgent, title: &str) -> laravel::Result<String> {
    Ok(id_of(
        &tools::add_task(
            agent,
            title.into(),
            Some("2026-12-29".into()),
            Some("09:00".into()),
            None,
            None,
        )
        .await?,
    ))
}

async fn rename(agent: &PlannerAgent, id: &str, title: &str) -> laravel::Result<()> {
    tools::edit_task(agent, id.into(), Some(title.into()), None, None, None, None, None, None).await?;

    Ok(())
}

/// The person's own edit, as the calendar makes it.
async fn person_edits(user: &User, id: &str, input: EditTask) -> laravel::Result<()> {
    tasks::edit(user, id, &input).await?;

    Ok(())
}

fn only_tag(tag: app::models::Tag) -> EditTask {
    EditTask {
        title: Sometimes::Missing,
        status: Sometimes::Missing,
        due_on: Sometimes::Missing,
        start_minute: Sometimes::Missing,
        duration_minutes: Sometimes::Missing,
        tag: Sometimes::Present(Some(tag)),
    }
}

fn only_title(title: &str) -> EditTask {
    EditTask {
        title: Sometimes::Present(title.into()),
        tag: Sometimes::Missing,
        ..only_tag(app::models::Tag::Work)
    }
}

async fn change_ids(agent: &PlannerAgent) -> laravel::Result<Vec<String>> {
    Ok(changes::for_turn(agent.turn_id)
        .await?
        .iter()
        .map(|change| change.id.to_string())
        .collect())
}

#[laravel::test]
async fn undo_after_a_later_edit_of_the_same_field_is_refused_and_changes_nothing(
    _app: Application,
) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    rename(&agent, &id, "Call the bank today").await?;
    let edit = change_ids(&agent).await?.remove(1);
    person_edits(&user, &id, only_title("Phone the bank")).await?;

    let refused = changes::undo(&user, &edit).await.expect_err("changed since");

    assert_eq!(
        (refused.status().as_u16(), refused.to_string()),
        (409, CHANGED_SINCE.to_owned())
    );
    assert_eq!(Task::find_live(&user, &id).await?.title, "Phone the bank");
    assert_eq!(
        AiChange::query()
            .filter(AiChange::state.eq(ChangeState::Undone))
            .count()
            .await?,
        0
    );

    Ok(())
}

#[laravel::test]
async fn undo_puts_back_exactly_the_fields_the_agent_touched(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    rename(&agent, &id, "Call the bank today").await?;
    let edit = change_ids(&agent).await?.remove(1);
    // The person changes a field the agent did not touch: the undo must neither refuse nor revert it.
    person_edits(&user, &id, only_tag(app::models::Tag::Health)).await?;

    let undone = changes::undo(&user, &edit).await?;

    assert_eq!(undone.state, ChangeState::Undone);
    let task = Task::find_live(&user, &id).await?;
    assert_eq!(
        (task.title.as_str(), task.tag),
        ("Call the bank", Some(app::models::Tag::Health))
    );

    // Twice is harmless.
    assert_eq!(changes::undo(&user, &edit).await?.state, ChangeState::Undone);

    Ok(())
}

#[laravel::test]
async fn undoing_an_add_deletes_the_item_only_while_it_is_unchanged(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let kept = add(&agent, "Kept").await?;
    let gone = add(&agent, "Gone").await?;
    let ids = change_ids(&agent).await?;
    person_edits(&user, &kept, only_tag(app::models::Tag::Work)).await?;

    assert_eq!(
        changes::undo(&user, &ids[0])
            .await
            .expect_err("edited since")
            .status()
            .as_u16(),
        409
    );
    let undone = changes::undo(&user, &ids[1]).await?;

    assert!(undone.item.is_none());
    assert!(Task::find_live(&user, &gone).await.is_err());
    assert!(Task::find_live(&user, &kept).await.is_ok());

    Ok(())
}

#[laravel::test]
async fn nothing_older_than_30_days_can_be_undone(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    let mut change = AiChange::query()
        .filter(AiChange::turn_id.eq(agent.turn_id))
        .first()
        .await?
        .expect("the add");
    update!(change {
        created_at: laravel::now().checked_sub(31.days())?.timestamp()
    })
    .await?;

    let refused = changes::undo(&user, &change.id.to_string()).await.expect_err("too old");

    assert_eq!(refused.status().as_u16(), 409);
    assert!(Task::find_live(&user, &id).await.is_ok());

    Ok(())
}

#[laravel::test]
async fn a_delete_needs_the_answer_and_answers_are_final(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let id = add(&agent, "Call the bank").await?;
    tools::ask_to_delete(
        &agent,
        vec![ItemRef {
            kind: ItemKind::Task,
            id: id.clone(),
        }],
    )
    .await?;
    let question = change_ids(&agent).await?.remove(1);

    assert!(Task::find_live(&user, &id).await.is_ok(), "asking deletes nothing");

    let deleted = changes::answer(&user, &question, true).await?;
    assert_eq!((deleted.state, deleted.item.is_none()), (ChangeState::Applied, true));
    assert!(Task::find_live(&user, &id).await.is_err());

    assert_eq!(
        changes::answer(&user, &question, true).await?.state,
        ChangeState::Applied
    );
    let opposite = changes::answer(&user, &question, false).await.expect_err("answered");
    assert_eq!(opposite.status().as_u16(), 409);

    let restored = changes::undo(&user, &question).await?;
    assert_eq!(restored.state, ChangeState::Undone);
    assert!(
        Task::find_live(&user, &id).await.is_ok(),
        "undo brings the deleted item back"
    );

    Ok(())
}

#[laravel::test]
async fn keeping_is_final_and_an_item_that_is_already_gone_counts_as_deleted(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let (first, second) = (add(&agent, "First").await?, add(&agent, "Second").await?);
    let refs = [first.clone(), second.clone()].map(|id| ItemRef {
        kind: ItemKind::Task,
        id,
    });
    tools::ask_to_delete(&agent, refs.to_vec()).await?;
    let ids = change_ids(&agent).await?;

    assert_eq!(changes::answer(&user, &ids[2], false).await?.state, ChangeState::Kept);
    assert_eq!(
        changes::answer(&user, &ids[2], true)
            .await
            .expect_err("answered")
            .status()
            .as_u16(),
        409
    );
    assert!(Task::find_live(&user, &first).await.is_ok());

    tasks::delete(&user, &second).await?;
    assert_eq!(changes::answer(&user, &ids[3], true).await?.state, ChangeState::Applied);

    Ok(())
}

#[laravel::test]
async fn another_persons_changes_read_as_not_found(_app: Application) -> laravel::Result<()> {
    let (_, agent) = agent_for("ada@example.com").await?;
    let (stranger, _) = agent_for("bob@example.com").await?;
    add(&agent, "Call the bank").await?;
    let change = change_ids(&agent).await?.remove(0);

    assert_eq!(
        changes::undo(&stranger, &change)
            .await
            .expect_err("not theirs")
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        changes::answer(&stranger, &change, true)
            .await
            .expect_err("not theirs")
            .status()
            .as_u16(),
        404
    );
    assert_eq!(
        changes::undo_all(&stranger, &agent.turn_id.to_string())
            .await
            .expect_err("not theirs")
            .status()
            .as_u16(),
        404
    );

    Ok(())
}

#[laravel::test]
async fn undo_all_goes_newest_first_and_counts_what_was_left(_app: Application) -> laravel::Result<()> {
    let (user, agent) = agent_for("ada@example.com").await?;
    let renamed = add(&agent, "Call the bank").await?;
    rename(&agent, &renamed, "Call the bank today").await?;
    let changed_by_person = add(&agent, "Pay rent").await?;
    person_edits(&user, &changed_by_person, only_title("Pay the rent")).await?;

    let all = changes::undo_all(&user, &agent.turn_id.to_string()).await?;

    // Oldest first would find the renamed task changed again and leave both of its changes.
    assert_eq!((all.changes.len(), all.left), (2, 1));
    assert!(
        Task::find_live(&user, &renamed).await.is_err(),
        "its edit was undone first, then its add"
    );
    assert_eq!(Task::find_live(&user, &changed_by_person).await?.title, "Pay the rent");
    assert_eq!(
        Task::find_live(&user, &changed_by_person).await?.status,
        TaskStatus::Todo
    );

    let again = changes::undo_all(&user, &agent.turn_id.to_string()).await?;
    assert_eq!((again.changes.len(), again.left), (0, 1), "already undone is not left");

    Ok(())
}
