//! Whoever writes a person's memories holds that person first (`hold`), then the chats, the turns and the memories. One
//! order for all keeps the limit true and two writers from waiting for each other.

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::schedule::{self, Schedule};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{InvalidInput, invalid};

use super::habits;
use super::secrets::holds_a_secret;
use crate::http::payloads::{MemoryPayload, MemorySettingsPayload, RememberedPayload};
use crate::models::{Memory, MemoryKind, MemorySource, User};
use crate::planner::{self, OUTSIDE_CALENDAR};

const MOST_MEMORIES: u64 = 200;
const HOURS_KEPT_DAYS: i64 = 60;
const MAX_TEXT: usize = 300;

/// The body of POST /memories.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewMemory {
    #[validate(required)]
    pub key: Uuid,
    pub kind: MemoryKind,
    #[validate(required)]
    pub text: String,
    pub happened_on: Option<Date>,
}

/// The body of PATCH /memories/{id}.
#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInput {
    pub kind: MemoryKind,
    #[validate(required)]
    pub text: String,
    pub happened_on: Option<Date>,
}

/// The body of PATCH /settings/memory.
#[laravel::input]
#[validate(authenticated)]
pub struct MemorySwitches {
    pub learns: Option<bool>,
    pub uses: Option<bool>,
}

pub async fn settings(user: &User) -> laravel::Result<MemorySettingsPayload> {
    let memories = Memory::query()
        .filter(Memory::user_id.eq(user.id))
        .order_by(Memory::updated_at.desc())
        .get()
        .await?;

    Ok(MemorySettingsPayload {
        memories: memories.iter().map(MemoryPayload::from).collect(),
        habits: habits::or_none(user).await,
        learns: user.learns,
        uses: user.uses_memory,
    })
}

pub struct Added {
    pub memory: Memory,
    /// The key was used before: the memory it added, as it is now.
    pub repeated: bool,
}

pub async fn add(user: &User, input: &NewMemory) -> laravel::Result<Added> {
    let (text, happened_on) = checked(input.kind, &input.text, input.happened_on)?;

    db::transaction(async |_| {
        hold(user.id).await?;
        let prior = Memory::query()
            .filter(Memory::user_id.eq(user.id) & Memory::key.eq(input.key))
            .first()
            .await?;
        if let Some(memory) = prior {
            return Ok(Added { memory, repeated: true });
        }
        if !make_room(user.id, Writer::Person).await? {
            invalid!(text => format!("You have {MOST_MEMORIES} memories, the most there can be. Delete one first."));
        }

        let memory = create!(Memory {
            user: user,
            key: Some(input.key),
            kind: input.kind,
            text: &text,
            happened_on,
            source: MemorySource::Person,
        })
        .await?;

        Ok(Added {
            memory,
            repeated: false,
        })
    })
    .await
}

/// 404 for another person's memory, a deleted one and a malformed id.
pub async fn edit(user: &User, id: &str, input: &MemoryInput) -> laravel::Result<Memory> {
    let (text, happened_on) = checked(input.kind, &input.text, input.happened_on)?;

    db::transaction(async |_| {
        hold(user.id).await?;
        let mut memory = find_own(user, id).await?;

        forget_in_turns(user.id).await?;
        update!(memory {
            kind: input.kind,
            text: text.clone(),
            happened_on,
            source: MemorySource::Person,
        })
        .await?;

        Ok(memory)
    })
    .await
}

pub async fn delete(user: &User, id: &str) -> laravel::Result<()> {
    db::transaction(async |_| {
        hold(user.id).await?;
        let memory = find_own(user, id).await?;

        never_read_again(user.id).await?;
        forget_in_turns(user.id).await?;
        memory.delete().await
    })
    .await
}

/// The hours online go too: they are the only other thing kept about the person here.
pub async fn delete_all(user: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        hold(user.id).await?;
        never_read_again(user.id).await?;
        forget_in_turns(user.id).await?;
        Memory::query().filter(Memory::user_id.eq(user.id)).delete().await?;

        let user_id = user.id;
        db::query!("DELETE FROM online_hours WHERE user_id = {user_id}")
            .delete()
            .await?;

        Ok(())
    })
    .await
}

/// What was said while learning was off is not learned later either (BR-MEM-14).
pub async fn switch(user: &User, switches: &MemorySwitches) -> laravel::Result<()> {
    db::transaction(async |_| {
        let learned = hold(user.id).await?.learns;
        if switches.learns.is_some_and(|learns| learns != learned) {
            never_read_again(user.id).await?;
        }
        if switches.uses == Some(false) {
            forget_in_turns(user.id).await?;
        }

        let (user_id, learns, uses) = (user.id, switches.learns, switches.uses);
        db::query!(
            "UPDATE users SET learns = coalesce({learns}, learns), uses_memory = coalesce({uses}, uses_memory)
             WHERE id = {user_id}"
        )
        .update()
        .await?;

        Ok(())
    })
    .await
}

/// The "Remembered" lines for these ids, as this person's memories are now.
pub async fn remembered(user_id: Uuid, ids: &[Uuid]) -> laravel::Result<Vec<RememberedPayload>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let kept = Memory::query()
        .filter(Memory::user_id.eq(user_id) & Memory::id.is_in(ids.iter().copied()))
        .get()
        .await?;

    Ok(ids
        .iter()
        .map(|id| {
            let memory = kept.iter().find(|memory| memory.id == *id);

            RememberedPayload {
                id: *id,
                text: memory.map(|memory| memory.text.clone()).unwrap_or_default(),
                forgotten: memory.is_none(),
            }
        })
        .collect())
}

pub async fn note_online(user: &User) -> laravel::Result<()> {
    let now = planner::local_now(user);
    let (user_id, day, hour) = (user.id, now.date(), 1_i32 << now.hour());

    db::query!(
        "INSERT INTO online_hours (user_id, day, hours)
         SELECT id, {day}, {hour} FROM users WHERE id = {user_id} AND learns
         ON CONFLICT (user_id, day) DO UPDATE SET hours = online_hours.hours | excluded.hours"
    )
    .insert()
    .await?;

    Ok(())
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(forget_old_hours).daily();
}

pub async fn forget_old_hours() -> laravel::Result<()> {
    let oldest = laravel::now().minus(HOURS_KEPT_DAYS.days()).date();

    db::query!("DELETE FROM online_hours WHERE day < {oldest}")
        .delete()
        .await?;

    Ok(())
}

/// Lets one transaction at a time write this person's memories or send them, and gives the person as they are now. `NO
/// KEY`, because every new row that refers to the person would wait for this otherwise.
pub(crate) async fn hold(user_id: Uuid) -> laravel::Result<User> {
    db::query!("SELECT * FROM users WHERE id = {user_id} FOR NO KEY UPDATE")
        .select_one_as::<User>()
        .await?
        .or_abort(404)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Writer {
    Person,
    Learning,
}

/// Deletes the episode longest ago when the person has all the memories they can have (BR-MEM-10). `false` when none
/// can go: preferences stay, and learning does not take away what the person wrote (BR-MEM-09).
pub(super) async fn make_room(user_id: Uuid, writer: Writer) -> laravel::Result<bool> {
    let own = || Memory::query().filter(Memory::user_id.eq(user_id));
    if own().count().await? < MOST_MEMORIES {
        return Ok(true);
    }

    let mut episodes = own().filter(Memory::kind.eq(MemoryKind::Episode));
    if writer == Writer::Learning {
        episodes = episodes.filter(Memory::source.eq(MemorySource::Chat));
    }
    let Some(longest_ago) = episodes.order_by(Memory::happened_on.asc()).first().await? else {
        return Ok(false);
    };
    // It is on no list any more, so it must not travel in an older message either (BR-MEM-12).
    forget_in_turns(user_id).await?;
    longest_ago.delete().await?;

    Ok(true)
}

/// The learning request does not always see what is kept, and does not always heed it.
pub(super) async fn is_kept(user_id: Uuid, text: &str) -> laravel::Result<bool> {
    Ok(
        db::query!("SELECT EXISTS (SELECT 1 FROM memories WHERE user_id = {user_id} AND lower(text) = lower({text}))")
            .scalar()
            .await?
            .unwrap_or(false),
    )
}

/// Why a text cannot be a memory.
pub(super) enum Unfit {
    Empty,
    TooLong,
    Secret,
}

/// One line that may be kept, whoever wrote it (BR-MEM-05, 06). Without NUL, which PostgreSQL does not store.
pub(super) fn sentence(text: &str) -> Result<String, Unfit> {
    let text = text.replace('\0', "");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");

    if text.is_empty() {
        Err(Unfit::Empty)
    } else if text.chars().count() > MAX_TEXT {
        Err(Unfit::TooLong)
    } else if holds_a_secret(&text) {
        Err(Unfit::Secret)
    } else {
        Ok(text)
    }
}

fn checked(kind: MemoryKind, text: &str, happened_on: Option<Date>) -> laravel::Result<(String, Option<Date>)> {
    let text = match sentence(text) {
        Ok(text) => text,
        Err(Unfit::Empty) => invalid!(text => "Write what Facedive should remember."),
        Err(Unfit::TooLong) => invalid!(text => format!("Use at most {MAX_TEXT} characters.")),
        Err(Unfit::Secret) => {
            invalid!(text => "Facedive does not keep passwords, keys or long numbers, such as card numbers.")
        }
    };

    let happened_on = match (kind, happened_on) {
        (MemoryKind::Preference, _) => None,
        (MemoryKind::Episode, Some(day)) if planner::in_calendar(day) => Some(day),
        (MemoryKind::Episode, day) => {
            let mut errors = InvalidInput::new();
            errors.add(
                "happenedOn",
                if day.is_some() {
                    OUTSIDE_CALENDAR
                } else {
                    "Choose the day it happened."
                },
            );
            return Err(errors.into());
        }
    };

    Ok((text, happened_on))
}

async fn find_own(user: &User, id: &str) -> laravel::Result<Memory> {
    Memory::query()
        .filter(Memory::user_id.eq(user.id) & Memory::id.eq(planner::parse_id(id)?))
        .first()
        .await?
        .or_abort(404)
}

/// Takes what Facedive knew out of everything the person sent so far, so an older message does not carry it to a
/// provider again (BR-MEM-12).
pub(super) async fn forget_in_turns(user_id: Uuid) -> laravel::Result<()> {
    db::query!("UPDATE ai_turns SET known = '' WHERE user_id = {user_id} AND known <> ''")
        .update()
        .await?;

    Ok(())
}

/// Nothing deleted may be learned again from what the person said before (BR-MEM-12).
async fn never_read_again(user_id: Uuid) -> laravel::Result<()> {
    read_until(user_id, laravel::now().timestamp()).await
}

/// Marks what the person said up to `moment` as read, in all their chats. `updated_at` stays as it is: it orders the
/// list of chats.
pub(super) async fn read_until(user_id: Uuid, moment: Timestamp) -> laravel::Result<()> {
    db::query!("UPDATE ai_chats SET learned_until = greatest(learned_until, {moment}) WHERE user_id = {user_id}")
        .update()
        .await?;

    Ok(())
}
