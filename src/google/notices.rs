//! What a person must be told about a sync that ran behind their back (BR-GOO-06). Kept until the calendar asks.

use laravel::cache;
use laravel::prelude::*;
use laravel::str::Uuid;

const MOST: usize = 20;

#[derive(Clone, Copy, Debug)]
pub enum Notice {
    ChangedOnBothSides,
    DeletedThere,
    Refused,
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
        }
    }
}

fn key(user_id: Uuid) -> String {
    format!("google:told:{user_id}")
}

pub async fn leave(user_id: Uuid, sentence: String) -> laravel::Result<()> {
    let mut waiting: Vec<String> = cache::get(&key(user_id)).await?.unwrap_or_default();
    if waiting.len() < MOST {
        waiting.push(sentence);
    }
    cache::put(&key(user_id), waiting, 30.days()).await?;

    Ok(())
}

/// The sentences that wait for this person, each given once.
pub async fn take(user_id: Uuid) -> laravel::Result<Vec<String>> {
    Ok(cache::pull(&key(user_id)).await?.unwrap_or_default())
}
