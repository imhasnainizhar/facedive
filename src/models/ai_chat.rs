use laravel::db;
use laravel::model::{BelongsTo, Model, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{AiTurn, Provider, User};
use crate::planner::parse_id;

/// The longest title the database takes.
const TITLE_LENGTH: usize = 80;

/// A conversation. Its model is the one chosen for it and holds for this chat only (BR-AGT-25).
#[model]
pub struct AiChat {
    pub id: Uuid,
    pub user_id: Uuid,
    pub title: String,
    pub provider: Provider,
    pub model: String,
    pub model_name: String,
    /// Turns up to this moment are never read for memories again, whether or not they were.
    pub learned_until: Option<Timestamp>,
    /// How often reading what comes after that has failed.
    #[default]
    pub learning_tries: i16,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl AiChat {
    /// Another person's chat, a deleted one and a malformed id all answer the same 404 (BR-ACC-08).
    pub async fn find_own(user: &User, id: &str) -> laravel::Result<AiChat> {
        AiChat::query()
            .filter(AiChat::user_id.eq(user.id) & AiChat::id.eq(parse_id(id)?))
            .first()
            .await?
            .or_abort(404)
    }

    /// The chat's turns, oldest first, with `messages` left empty: only the next replay reads them, and they are the
    /// biggest part of a long chat.
    pub async fn turns(&self) -> laravel::Result<Vec<AiTurn>> {
        let columns: Vec<&str> = AiTurn::META
            .columns
            .iter()
            .map(|column| column.name)
            .filter(|name| *name != "messages")
            .collect();

        db::table(AiTurn::META.table)
            .select(columns)
            .add_select([db::raw!("'[]'::jsonb").alias("messages")])
            .filter(AiTurn::chat_id.eq(self.id))
            .order_by(AiTurn::created_at.asc())
            .order_by(AiTurn::id.asc())
            .get::<AiTurn>()
            .await
    }

    /// The start of the first message, on one line.
    pub fn title_from(message: &str) -> String {
        let line = message.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.chars().count() <= TITLE_LENGTH {
            return line;
        }

        let start: String = line.chars().take(TITLE_LENGTH - 1).collect();
        format!("{}…", start.trim_end())
    }
}
