use std::collections::HashSet;

use app::connect;
use app::models::{AiChange, ChangeAction, ChangeState, Connection, ItemKind, User};
use laravel::model::create;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::json;

mod common;

use common::person;

async fn connection_of(owner: &User, name: &str) -> laravel::Result<Connection> {
    create!(Connection {
        user: owner,
        client_id: format!("https://app.example/{name}"),
        name,
        redirect_host: "app.example",
        scope: "planner",
    })
    .await
}

async fn change_of(
    owner: &User,
    connection: &Connection,
    position: i32,
    state: ChangeState,
    at: laravel::time::Timestamp,
) -> laravel::Result<AiChange> {
    create!(AiChange {
        user_id: owner.id,
        turn_id: None::<laravel::str::Uuid>,
        connection_id: Some(connection.id),
        position,
        action: if state == ChangeState::Asked {
            ChangeAction::Delete
        } else {
            ChangeAction::Add
        },
        item_kind: ItemKind::Task,
        item_id: uuid7(),
        title: format!("Task {position}"),
        detail: "",
        before: None::<serde_json::Value>,
        after: Some(json!({ "title": format!("Task {position}") })),
        state,
        created_at: at,
    })
    .await
}

#[laravel::test]
async fn a_person_sees_and_ends_only_their_own_connections(app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let stranger = person("stranger@example.com").await?;
    let mine = connection_of(&owner, "Claude").await?;
    let theirs = connection_of(&stranger, "Notes helper").await?;

    let page = app.get("/settings/apps").acting_as(&owner).await;
    page.assert_ok().assert_see("Claude");
    assert!(!page.text().contains("Notes helper"), "{}", page.text());

    // Another person's connection answers as one that does not exist, and stays connected.
    app.delete(format!("/settings/apps/{}", theirs.id))
        .acting_as(&owner)
        .await
        .assert_not_found();
    assert!(Connection::find_live(&stranger, &theirs.id.to_string()).await.is_ok());

    app.delete(format!("/settings/apps/{}", mine.id))
        .acting_as(&owner)
        .await
        .assert_no_content();
    assert!(Connection::find_live(&owner, &mine.id.to_string()).await.is_err());

    let after = app.get("/settings/apps").acting_as(&owner).await;
    assert!(!after.text().contains("Claude"), "{}", after.text());

    Ok(())
}

#[laravel::test]
async fn paging_the_changes_of_apps_loses_none_and_repeats_none(_app: Application) -> laravel::Result<()> {
    let owner = person("owner@example.com").await?;
    let stranger = person("stranger@example.com").await?;
    let claude = connection_of(&owner, "Claude").await?;
    let foreign = connection_of(&stranger, "Notes helper").await?;

    // Many changes made in the same instant: only the id can keep them in order across a page's end.
    let same_instant = laravel::now().timestamp() - 1.hour();
    let mut expected = HashSet::new();
    for position in 1..=47 {
        let at = if position % 3 == 0 {
            same_instant
        } else {
            same_instant + (position as i64).seconds()
        };
        expected.insert(change_of(&owner, &claude, position, ChangeState::Applied, at).await?.id);
    }
    let waiting = change_of(&owner, &claude, 48, ChangeState::Asked, same_instant).await?;
    change_of(&stranger, &foreign, 1, ChangeState::Applied, same_instant).await?;

    let first = connect::settings(&owner, None).await?;
    assert_eq!(first.asked.len(), 1);
    assert_eq!(first.asked[0].change.id, waiting.id);
    assert_eq!(first.asked[0].app, "Claude");
    assert!(first.changes.len() < 47, "a page must be shorter than the whole list");

    let mut seen = Vec::new();
    let mut page = first;
    loop {
        seen.extend(page.changes.iter().map(|made| made.change.id));
        let Some(more) = page.more.clone() else { break };
        page = connect::settings(&owner, Some(&more)).await?;
        assert_eq!(page.asked.len(), 1, "the questions are listed on every page");
    }

    assert_eq!(seen.len(), expected.len(), "a change was repeated or lost");
    assert_eq!(seen.iter().copied().collect::<HashSet<_>>(), expected);

    let refused = connect::settings(&owner, Some("not-a-cursor")).await.map(drop);
    assert!(refused.is_err());

    Ok(())
}
