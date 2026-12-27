//! Adding an item once when an app sends the same call twice by accident (BR-CON-15).

use laravel::db;
use laravel::model::create;
use laravel::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::agent::actions::{self, AddEvent, AddTask, Source};
use crate::agent::item::{self, Item};
use crate::connect::grants::Caller;
use crate::models::ConnectCall;

/// How long the same call returns the item it made.
const REPEAT_MINUTES: i64 = 10;

#[derive(Clone)]
pub enum New {
    Task(AddTask),
    Event(AddEvent),
}

/// Adds an item once for the same call within `REPEAT_MINUTES`: the first call makes it and writes `connect_calls`; a
/// repeat finds the row and returns the item. Two calls at once both make an item, and the loser's transaction ends at
/// the primary key, which takes its item back and returns the winner's.
pub async fn added_once(caller: &Caller, tool: &str, arguments: &Value, new: New) -> laravel::Result<Value> {
    let fingerprint = fingerprint(tool, arguments);

    if let Some(first) = earlier(caller, &fingerprint).await? {
        return Ok(repeated(caller, &first));
    }

    let connection_id = caller.connection.id;
    let source = Source::Connection(connection_id);
    let made = db::transaction(async |_| {
        let added = match new.clone() {
            New::Task(input) => actions::add_task(&caller.user, source, input).await?,
            New::Event(input) => actions::add_event(&caller.user, source, input).await?,
        };
        create!(ConnectCall {
            connection_id,
            fingerprint: &fingerprint,
            item_kind: added.item.kind(),
            item_id: added.item.id(),
        })
        .await?;

        Ok(added)
    })
    .await;

    match made {
        Ok(added) => Ok(added.reply),
        Err(error) if db::is_unique_violation(&error) => match earlier(caller, &fingerprint).await? {
            Some(first) => Ok(repeated(caller, &first)),
            None => Err(error),
        },
        Err(error) => Err(error),
    }
}

/// The item the same call made within `REPEAT_MINUTES`. An older row is dropped, and so is one whose item is gone, so
/// neither blocks a new item.
async fn earlier(caller: &Caller, fingerprint: &str) -> laravel::Result<Option<Item>> {
    let same = || ConnectCall::connection_id.eq(caller.connection.id) & ConnectCall::fingerprint.eq(fingerprint);
    let cutoff = laravel::now().minus(REPEAT_MINUTES.minutes()).timestamp();

    ConnectCall::query()
        .filter(same() & ConnectCall::created_at.lt(cutoff))
        .delete()
        .await?;

    let Some(row) = ConnectCall::query().filter(same()).first().await? else {
        return Ok(None);
    };
    let item = Item::live(&caller.user, row.item_kind, row.item_id).await?;
    if item.is_none() {
        ConnectCall::query().filter(same()).delete().await?;
    }

    Ok(item)
}

fn repeated(caller: &Caller, first: &Item) -> Value {
    let mut reply = item::added(&caller.user, first);
    let added = reply["result"].as_str().unwrap_or_default().to_owned();
    reply["repeated"] = json!(true);
    reply["result"] = json!(format!(
        "Nothing new was added, because the same call was made a moment ago. It made this: {added} To add a second one, change the title."
    ));

    reply
}

/// The SHA-256 of the tool and its arguments with the keys in order, so the same call is always the same short key.
fn fingerprint(tool: &str, arguments: &Value) -> String {
    hex::encode(Sha256::digest(format!("{tool}\n{}", sorted(arguments))))
}

fn sorted(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();

            Value::Object(
                keys.into_iter()
                    .map(|key| (key.clone(), sorted(&map[key])))
                    .collect::<Map<_, _>>(),
            )
        }
        Value::Array(values) => Value::Array(values.iter().map(sorted).collect()),
        other => other.clone(),
    }
}
