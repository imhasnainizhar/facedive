//! What a person must be told about a sync that ran behind their back (BR-GOO-06). Kept in the cache until the calendar
//! asks, at most 20 sentences for 30 days.

use laravel::cache;
use laravel::prelude::*;
use laravel::str::Uuid;

const MOST: usize = 20;

pub const UNREACHABLE: &str = "Google Calendar cannot be reached right now. Facedive keeps trying.";

#[derive(Clone, Copy, Debug)]
pub enum Notice {
    ChangedOnBothSides,
    DeletedThere,
    Refused,
    /// Google refuses to make a copy of an event of ours.
    NotAdded,
}

impl Notice {
    pub fn about(self, title: &str) -> String {
        match self {
            Notice::ChangedOnBothSides => {
                format!("\"{title}\" was changed both here and in Google Calendar. Google's version was kept.")
            }
            Notice::DeletedThere => {
                format!(
                    "\"{title}\" was changed here after Google Calendar had deleted it or made it repeat. Google's version was kept."
                )
            }
            Notice::Refused => {
                format!("Google did not accept your change to \"{title}\". Google's version was kept.")
            }
            Notice::NotAdded => {
                format!("Google did not accept \"{title}\", so it is not in Google Calendar.")
            }
        }
    }
}

fn key(user_id: Uuid) -> String {
    format!("google:told:{user_id}")
}

/// Held around reading and writing the list, or a sentence could be shown twice.
fn guard(user_id: Uuid) -> laravel::Result<cache::Lock> {
    cache::lock(&format!("{}:lock", key(user_id)), 10.seconds())
}

pub async fn leave(user_id: Uuid, sentence: String) -> laravel::Result<()> {
    guard(user_id)?
        .block(5.seconds())
        .get(async || {
            let mut waiting: Vec<String> = cache::get(&key(user_id)).await?.unwrap_or_default();
            if waiting.len() < MOST {
                waiting.push(sentence);
            }
            cache::put(&key(user_id), waiting, 30.days()).await
        })
        .await
}

/// The sentences that wait for this person, each given once.
pub async fn take(user_id: Uuid) -> laravel::Result<Vec<String>> {
    guard(user_id)?
        .block(5.seconds())
        .get(async || Ok(cache::pull(&key(user_id)).await?.unwrap_or_default()))
        .await
}
