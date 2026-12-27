use laravel::db;
use laravel::model::{BelongsTo, model, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::{AiChat, Provider, User};
use crate::planner::parse_id;

/// A runner writes `beat_at` every second. One that has been silent this long is gone.
const DEAD_AFTER_SECONDS: i64 = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TurnStatus {
    #[default]
    Running,
    Done,
    Stopped,
    Failed,
}

/// What went wrong, in the words of BH-AGT-35. The person reads `message()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NoticeCode {
    KeyRefused,
    NoCredit,
    RateLimited,
    Unavailable,
    Declined,
    TooLong,
    ModelGone,
    NoKey,
    StepLimit,
    LengthLimit,
    Interrupted,
    NoMoney,
    NeedsPro,
    Other,
}

impl NoticeCode {
    pub fn message(self) -> &'static str {
        match self {
            Self::KeyRefused => "The provider refused your key. Check it in Settings > AI models.",
            Self::NoCredit => "Your provider account is out of credit.",
            Self::RateLimited => "Too many requests. Try again in a moment.",
            Self::Unavailable => "The provider is not answering. Try again in a moment.",
            Self::Declined => "The model declined to answer.",
            Self::TooLong => "This chat is too long. Start a new one.",
            Self::ModelGone => "The provider no longer offers this model. Choose another one.",
            Self::NoKey => "The agent needs an AI key. Add one in Settings > AI models.",
            Self::StepLimit => "The agent stopped at its step limit.",
            Self::LengthLimit => "The answer reached its longest length and stopped there. Ask it to go on.",
            Self::Interrupted => "The answer was interrupted. Try again.",
            Self::NoMoney => "The AI usage and credit are used up, so the answer stops here.",
            Self::NeedsPro => "This needs Pro.",
            Self::Other => "Something went wrong. Try again.",
        }
    }
}

/// What a turn shows, in order. A change is kept by id: its current state is read when the turn is shown.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StoredPart {
    Text { text: String },
    Change { change_id: Uuid },
    Memory { memory_id: Uuid },
}

/// One message of the person and the answer to it. The database lets a person have one running turn at a time.
#[model]
pub struct AiTurn {
    pub id: Uuid,
    pub chat_id: Uuid,
    pub user_id: Uuid,
    pub idempotency_key: Uuid,
    pub message: String,
    /// Date, time, zone and what the person did since the last turn. Stored so replays are identical.
    #[default]
    pub context: String,
    /// The memories and habits sent with the message. Emptied when the person makes Facedive forget (BR-MEM-12).
    #[default]
    pub known: String,
    /// The days it drafts; both are set only for a "Plan my week" turn (BH-MEM-16).
    pub draft_first: Option<Date>,
    pub draft_last: Option<Date>,
    #[default]
    pub status: TurnStatus,
    pub activity: Option<String>,
    #[default]
    pub parts: db::Json<Vec<StoredPart>>,
    /// The framework's own message values of the finished steps, without reasoning parts for earlier turns.
    #[default]
    pub messages: serde_json::Value,
    pub notice_code: Option<NoticeCode>,
    pub provider: Provider,
    pub model: String,
    #[default]
    pub input_tokens: i64,
    #[default]
    pub output_tokens: i64,
    #[default]
    pub cache_read_tokens: i64,
    #[default]
    pub cache_write_tokens: i64,
    #[default]
    pub stop_requested: bool,
    #[default]
    pub beat_at: Timestamp,
    pub created_at: Timestamp,
    pub finished_at: Option<Timestamp>,

    #[belongs_to]
    pub chat: BelongsTo<AiChat>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl AiTurn {
    /// Another person's turn, a deleted one and a malformed id all answer the same 404 (BR-ACC-08).
    pub async fn find_own(user: &User, id: &str) -> laravel::Result<AiTurn> {
        AiTurn::query()
            .filter(AiTurn::user_id.eq(user.id) & AiTurn::id.eq(parse_id(id)?))
            .first()
            .await?
            .or_abort(404)
    }

    pub fn is_running(&self) -> bool {
        self.status == TurnStatus::Running
    }

    /// Closes the person's running turn if its runner is gone, so a crash never keeps them from sending (BR-AGT-20).
    pub async fn close_dead(user_id: Uuid) -> laravel::Result<()> {
        let now = laravel::now().timestamp();

        update!(AiTurn::query()
            .filter(AiTurn::user_id.eq(user_id) & AiTurn::status.eq(TurnStatus::Running))
            .filter(AiTurn::beat_at.lt(now - DEAD_AFTER_SECONDS.seconds()))
        {
            status: TurnStatus::Failed,
            notice_code: Some(NoticeCode::Interrupted),
            activity: None::<String>,
            finished_at: Some(now),
        })
        .await?;

        Ok(())
    }
}
