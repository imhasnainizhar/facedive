//! The agent's JSON shapes (docs/architecture/agent.md, "Types"), mirrored by `resources/js/types.ts`.

use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use super::{EventPayload, RememberedPayload, TaskPayload};
use crate::models::{
    AiChange, AiChat, AiTurn, ChangeAction, ChangeState, Event, ItemKind, NoticeCode, Provider, StoredPart, TurnStatus,
    User,
};

#[derive(Clone, Debug, Serialize)]
pub struct ModelPayload {
    pub provider: Provider,
    pub id: String,
    pub name: String,
}

impl ModelPayload {
    pub fn default_of(user: &User) -> Option<Self> {
        Some(Self {
            provider: user.ai_provider?,
            id: user.ai_model.clone()?,
            name: user.ai_model_name.clone()?,
        })
    }
}

impl From<&AiChat> for ModelPayload {
    fn from(chat: &AiChat) -> Self {
        Self {
            provider: chat.provider,
            id: chat.model.clone(),
            name: chat.model_name.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatPayload {
    pub id: Uuid,
    pub title: String,
    pub model: ModelPayload,
    pub updated_at: Timestamp,
}

impl From<&AiChat> for ChatPayload {
    fn from(chat: &AiChat) -> Self {
        Self {
            id: chat.id,
            title: chat.title.clone(),
            model: ModelPayload::from(chat),
            updated_at: chat.updated_at,
        }
    }
}

/// The item as it is now, so the panel can show it without asking again.
#[derive(Clone, Debug, Serialize)]
#[serde(untagged)]
pub enum ItemPayload {
    Task(TaskPayload),
    Event(EventPayload),
}

impl From<&Event> for ItemPayload {
    fn from(event: &Event) -> Self {
        Self::Event(EventPayload::from(event))
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePayload {
    pub id: Uuid,
    pub action: ChangeAction,
    pub item_kind: ItemKind,
    /// Always present, so the browser knows which item vanished when `item` is `None`.
    pub item_id: Uuid,
    pub title: String,
    pub detail: String,
    pub state: ChangeState,
    pub undoable: bool,
    pub item: Option<ItemPayload>,
}

impl ChangePayload {
    pub fn new(change: &AiChange, item: Option<ItemPayload>) -> Self {
        Self {
            id: change.id,
            action: change.action,
            item_kind: change.item_kind,
            item_id: change.item_id,
            title: change.title.clone(),
            detail: change.detail.clone(),
            state: change.state,
            undoable: change.state == ChangeState::Applied && !change.undo_expired(),
            item,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PartPayload {
    Text { text: String },
    Change { change: ChangePayload },
    Memory { memory: RememberedPayload },
}

#[derive(Debug, Serialize)]
pub struct NoticePayload {
    pub code: NoticeCode,
    pub message: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnPayload {
    pub id: Uuid,
    pub chat_id: Uuid,
    pub message: String,
    pub status: TurnStatus,
    pub activity: Option<String>,
    pub parts: Vec<PartPayload>,
    pub notice: Option<NoticePayload>,
    /// The first day of the draft, for POST /week-draft when it is tried again; `None` for any other turn.
    pub draft_week: Option<Date>,
    pub created_at: Timestamp,
}

impl TurnPayload {
    /// `changes` and `memories` are the turn's as they are now; a part that names one that is missing is left out.
    pub fn new(turn: &AiTurn, changes: &[ChangePayload], memories: &[RememberedPayload]) -> Self {
        let parts = turn
            .parts
            .iter()
            .filter_map(|part| match part {
                StoredPart::Text { text } => Some(PartPayload::Text { text: text.clone() }),
                StoredPart::Change { change_id } => changes
                    .iter()
                    .find(|change| change.id == *change_id)
                    .map(|change| PartPayload::Change { change: change.clone() }),
                StoredPart::Memory { memory_id } => memories
                    .iter()
                    .find(|memory| memory.id == *memory_id)
                    .map(|memory| PartPayload::Memory { memory: memory.clone() }),
            })
            .collect();

        Self {
            id: turn.id,
            chat_id: turn.chat_id,
            message: turn.message.clone(),
            status: turn.status,
            activity: turn.activity.clone(),
            parts,
            notice: turn.notice_code.map(|code| NoticePayload {
                code,
                message: code.message(),
            }),
            draft_week: turn.draft_first,
            created_at: turn.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatePayload {
    pub id: Provider,
    pub connected: bool,
    pub last_four: Option<String>,
}

/// The shared prop `agent`: `ready` means at least one key or the local server, and without `learns` the browser does
/// not report the hours online.
#[derive(Debug, Serialize)]
pub struct AgentStatePayload {
    pub ready: bool,
    pub model: Option<ModelPayload>,
    pub learns: bool,
}

#[derive(Debug, Serialize)]
pub struct StartedTurnPayload {
    pub chat: ChatPayload,
    pub turn: TurnPayload,
}

#[derive(Debug, Serialize)]
pub struct TurnEnvelope {
    pub turn: TurnPayload,
}

#[derive(Debug, Serialize)]
pub struct ChangeEnvelope {
    pub change: ChangePayload,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoAllPayload {
    pub changes: Vec<ChangePayload>,
    /// How many could not be undone, because the item was changed again since or the change is too old.
    pub left: u32,
    /// The titles of the items those changes are on, each item once.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left_titles: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ChatsPayload {
    pub chats: Vec<ChatPayload>,
}

#[derive(Debug, Serialize)]
pub struct ChatWithTurnsPayload {
    pub chat: ChatPayload,
    pub turns: Vec<TurnPayload>,
}

#[derive(Debug, Serialize)]
pub struct FailedProviderPayload {
    pub provider: Provider,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct ModelsPayload {
    pub models: Vec<ModelPayload>,
    pub failed: Vec<FailedProviderPayload>,
}

/// The answer to saving or removing a key: the provider's state and the default model after it.
#[derive(Debug, Serialize)]
pub struct KeyChangedPayload {
    pub provider: ProviderStatePayload,
    pub model: Option<ModelPayload>,
}

#[derive(Debug, Serialize)]
pub struct DefaultModelPayload {
    pub model: ModelPayload,
}

/// Props `ai` of the Settings page, section `ai`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsPayload {
    pub providers: Vec<ProviderStatePayload>,
    pub local_server: bool,
}
