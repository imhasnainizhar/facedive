//! The AI agent: a chat that plans a person's time by changing their tasks and events. The modules and what each owns
//! are in docs/architecture/agent.md; this file holds what a chat does with them: send a message, list, delete.

pub mod actions;
pub mod changes;
pub mod input;
pub mod item;
pub mod meter;
pub mod notice;
pub mod prompt;
pub mod providers;
pub mod refusal;
pub mod run;
pub mod tools;

use laravel::db;
use laravel::model::{create, update};
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::http::payloads::{AgentStatePayload, ModelPayload};
use crate::memory;
use crate::memory::suggest::Draft;
use crate::models::{AiChat, AiTurn, Feature, NoticeCode, Provider, User};

const MAX_CHATS_LISTED: u64 = 50;

#[laravel::input]
#[validate(authenticated)]
pub struct ModelChoice {
    pub provider: Provider,
    #[validate(required, max_length(120))]
    pub id: String,
}

#[laravel::input]
#[validate(authenticated)]
#[serde(rename_all = "camelCase")]
pub struct NewTurn {
    #[validate(required)]
    pub key: Uuid,
    pub chat_id: Option<Uuid>,
    #[validate(required, max_length(4000))]
    pub message: String,
    pub model: Option<ModelChoice>,
}

/// The shared prop `agent`: `None` for a person who may not use it, a Basic one on the platform (BR-AGT-34).
pub async fn shared(user: &User) -> laravel::Result<Option<AgentStatePayload>> {
    if !user.can(Feature::Agent) {
        return Ok(None);
    }

    Ok(Some(AgentStatePayload {
        ready: !providers::connected(user).await?.is_empty(),
        model: providers::default_model(user),
        learns: user.learns,
    }))
}

pub struct Sent {
    pub chat: AiChat,
    pub turn: AiTurn,
    /// The key was used before: the turn it started, as it is now (BR-AGT-22).
    pub repeated: bool,
}

/// Stores the message and starts the answer. 404 for an unknown chat; 409 `busy`, `no_key` or `no_model`; on the platform
/// 403 `pro_only` and 402 `no_money`.
pub async fn send(user: &User, input: &NewTurn) -> laravel::Result<Sent> {
    send_as(user, input, None).await
}

/// `draft` makes the turn one that only suggests times for those days (BH-MEM-16).
pub(crate) async fn send_as(user: &User, input: &NewTurn, draft: Option<Draft>) -> laravel::Result<Sent> {
    AiTurn::close_dead(user.id).await?;
    if let Some(sent) = repeat_of(user, input.key).await? {
        return Ok(sent);
    }

    // PostgreSQL stores no NUL character.
    let message = input.message.replace('\0', "");
    if message.trim().is_empty() {
        invalid!(message => "Write a message.");
    }

    let chat = match input.chat_id {
        Some(id) => Some(AiChat::find_own(user, &id.to_string()).await?),
        None => None,
    };
    if !user.can(Feature::Agent) {
        return Err(refusal::pro_only());
    }
    let model = model_for(user, chat.as_ref(), input.model.as_ref()).await?;
    let provider = providers::provider_for(user, model.provider).await?;
    if !meter::can_pay(user.id).await? {
        return Err(refusal::no_money());
    }
    let context = prompt::context(user, chat.as_ref()).await?;

    let sent = match store(user, chat, (input.key, &message, draft), &model, &context).await {
        // Another request got there first. The same key is the same message; any other means an answer is being
        // written, because the database holds a person to one running turn (BR-AGT-20).
        Err(error) if db::is_unique_violation(&error) => {
            return repeat_of(user, input.key).await?.ok_or_else(busy);
        }
        stored => stored?,
    };
    run::start(sent.turn.clone(), provider).await?;

    Ok(sent)
}

pub async fn latest_chats(user: &User) -> laravel::Result<Vec<AiChat>> {
    AiChat::query()
        .filter(AiChat::user_id.eq(user.id))
        .order_by(AiChat::updated_at.desc())
        .limit(MAX_CHATS_LISTED)
        .get()
        .await
}

/// Stops the chat's running turn first, so nothing goes on changing items for a chat that is gone. The items it made
/// stay (BH-AGT-23).
pub async fn delete_chat(chat: AiChat) -> laravel::Result<()> {
    for turn in chat.turns().await?.iter().filter(|turn| turn.is_running()) {
        run::stop(turn).await?;
    }

    db::transaction(async |_| {
        // Memories learned from the chat lose their turn, so this writes them too.
        memory::store::hold(chat.user_id).await?;

        chat.delete().await
    })
    .await
}

async fn store(
    user: &User,
    chat: Option<AiChat>,
    (key, message, draft): (Uuid, &str, Option<Draft>),
    model: &ModelPayload,
    context: &str,
) -> laravel::Result<Sent> {
    db::transaction(async |_| {
        // Read while nobody can delete a memory, so none is sent that is deleted at the same moment (BR-MEM-12).
        let known = memory::known(&memory::store::hold(user.id).await?).await?;
        let now = laravel::now().timestamp();
        let chat = match chat.clone() {
            Some(mut chat) => {
                update!(chat {
                    provider: model.provider,
                    model: &model.id,
                    model_name: &model.name,
                    updated_at: now,
                })
                .await?;
                chat
            }
            None => {
                create!(AiChat {
                    user: user,
                    title: AiChat::title_from(message),
                    provider: model.provider,
                    model: &model.id,
                    model_name: &model.name,
                })
                .await?
            }
        };
        let turn = create!(AiTurn {
            chat_id: chat.id,
            user_id: user.id,
            idempotency_key: key,
            message,
            context,
            known,
            draft_first: draft.map(|draft| draft.first),
            draft_last: draft.map(|draft| draft.last),
            activity: Some(notice::THINKING.to_owned()),
            provider: model.provider,
            model: &model.id,
            beat_at: now,
        })
        .await?;
        if draft.is_some() {
            memory::learn::count_as_read(&turn).await?;
        }

        Ok(Sent {
            chat,
            turn,
            repeated: false,
        })
    })
    .await
}

async fn repeat_of(user: &User, key: Uuid) -> laravel::Result<Option<Sent>> {
    let Some(turn) = AiTurn::query()
        .filter(AiTurn::user_id.eq(user.id) & AiTurn::idempotency_key.eq(key))
        .first()
        .await?
    else {
        return Ok(None);
    };

    Ok(Some(Sent {
        chat: AiChat::find_or_fail(turn.chat_id).await?,
        turn,
        repeated: true,
    }))
}

/// The model picked with this message, else the chat's own, else the person's default (BR-AGT-25). On the platform a chat
/// whose model is no longer offered goes on with the default.
async fn model_for(user: &User, chat: Option<&AiChat>, picked: Option<&ModelChoice>) -> laravel::Result<ModelPayload> {
    let known = providers::model_in(user, chat);

    let Some(picked) = picked else {
        return match known {
            Some(model) => Ok(model),
            None if shared(user).await?.is_some_and(|state| state.ready) => Err(refusal::conflict(
                "no_model",
                "Choose a model for the agent in Settings > AI models.",
            )),
            None => Err(refusal::conflict("no_key", NoticeCode::NoKey.message())),
        };
    };
    if let Some(known) = known.filter(|known| known.provider == picked.provider && known.id == picked.id) {
        return Ok(known);
    }

    if !providers::offers(picked.provider, &picked.id) {
        return Err(refusal::conflict("no_model", "Choose one of the models on the list."));
    }

    // A model that is not listed was typed by name, and is shown as typed (BH-AGT-26).
    let listed = providers::models(user).await?.models;
    Ok(listed
        .into_iter()
        .find(|model| model.provider == picked.provider && model.id == picked.id)
        .unwrap_or_else(|| ModelPayload {
            provider: picked.provider,
            id: picked.id.clone(),
            name: picked.id.clone(),
        }))
}

fn busy() -> laravel::Error {
    refusal::conflict(
        "busy",
        "The agent is still answering. Wait until it is finished, or stop it.",
    )
}
