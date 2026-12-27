//! The JSON shapes of memory and the drafted week (docs/architecture/memory.md, "Types and routes"), mirrored by
//! `resources/js/types.ts`.

use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::models::{Memory, MemoryKind, MemorySource, Suggestion, Tag};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryPayload {
    pub id: Uuid,
    pub kind: MemoryKind,
    pub text: String,
    pub happened_on: Option<Date>,
    pub source: MemorySource,
    pub updated_at: Timestamp,
}

impl From<&Memory> for MemoryPayload {
    fn from(memory: &Memory) -> Self {
        Self {
            id: memory.id,
            kind: memory.kind,
            text: memory.text.clone(),
            happened_on: memory.happened_on,
            source: memory.source,
            updated_at: memory.updated_at,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct HabitPayload {
    pub text: String,
    pub basis: String,
}

/// The "Remembered" line of a turn.
#[derive(Clone, Debug, Serialize)]
pub struct RememberedPayload {
    pub id: Uuid,
    pub text: String,
    pub forgotten: bool,
}

#[derive(Debug, Serialize)]
pub struct MemoryEnvelope {
    pub memory: MemoryPayload,
}

/// Props `memorySettings` of the Settings page, section `memory`.
#[derive(Debug, Serialize)]
pub struct MemorySettingsPayload {
    pub memories: Vec<MemoryPayload>,
    pub habits: Vec<HabitPayload>,
    pub learns: bool,
    pub uses: bool,
}

/// The settings, and whether there are hours online, which "Delete all" removes although no memory shows them.
#[derive(Debug, Serialize)]
pub struct MemoryPagePayload {
    #[serde(flatten)]
    pub settings: MemorySettingsPayload,
    pub online: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionPayload {
    pub id: Uuid,
    pub task_id: Option<Uuid>,
    pub title: String,
    pub due_on: Date,
    pub start_minute: i16,
    pub duration_minutes: i16,
    pub tag: Option<Tag>,
    pub why: String,
}

impl From<&Suggestion> for SuggestionPayload {
    fn from(suggestion: &Suggestion) -> Self {
        Self {
            id: suggestion.id,
            task_id: suggestion.task_id,
            title: suggestion.title.clone(),
            due_on: suggestion.due_on,
            start_minute: suggestion.start_minute,
            duration_minutes: suggestion.duration_minutes,
            tag: suggestion.tag,
            why: suggestion.why.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SuggestionsEnvelope {
    pub suggestions: Vec<SuggestionPayload>,
}
