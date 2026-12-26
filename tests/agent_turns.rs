use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

mod common;

use common::chat_of;

use app::agent::run;
use app::agent::tools::PlannerAgent;
use app::models::{AiChat, AiKey, AiTurn, NoticeCode, Provider, Task, TurnStatus, User};
use laravel::ai::{
    Agent, ContentPart, Message, ProviderError, ProviderTarget, RateLimited, Role, StepEvent, StepRequest,
    StepResponse, StepStream, TextProvider, ToolCall,
};
use laravel::config::database::ConnectionConfig;
use laravel::db::{AssertSqlSafe, DatabaseManager};
use laravel::model::{create, update};
use laravel::str::{Uuid, uuid7};
use laravel::stream::{self, StreamExt};
use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

/// What a scripted provider sends in one step. A step that neither hangs nor fails is finished properly.
#[derive(Clone)]
enum Say {
    Words(&'static str),
    Thought(&'static str),
    AddTask(&'static str),
    /// A call the token limit cut in the middle: its arguments stay a piece of text.
    CutCall,
    /// The answer reached the token limit.
    Length,
    Hang,
    Fail(laravel::ai::ProviderError),
    Limit(&'static str),
}

/// A provider that streams a script, one entry a step. The framework's own fake can neither hang nor fail.
struct Script(Mutex<VecDeque<Vec<Say>>>);

fn script(steps: Vec<Vec<Say>>) -> ProviderTarget {
    ProviderTarget::custom_named("anthropic", Script(Mutex::new(steps.into())))
}

/// A script that fails the test when a second request arrives, or when a request carries a call whose arguments are no
/// object: Anthropic answers 400 to that.
struct Once(Script, Arc<AtomicUsize>);

impl TextProvider for Once {
    async fn stream_step(&self, request: &StepRequest) -> laravel::Result<StepStream> {
        assert_eq!(self.1.fetch_add(1, Ordering::SeqCst), 0, "a second request was sent");
        assert_sendable_calls(&request.messages);

        self.0.stream_step(request).await
    }
}

fn assert_sendable_calls(asked: &[Message]) {
    for part in asked.iter().flat_map(|message| &message.content) {
        if let ContentPart::ToolCall(call) = part {
            assert!(call.arguments.is_object(), "{call:?}");
        }
    }
}

impl TextProvider for Script {
    async fn stream_step(&self, request: &StepRequest) -> laravel::Result<StepStream> {
        let step = self.0.lock().unwrap().pop_front().expect("a step the script has");
        let mut answer = StepResponse::text("", "anthropic", request.model.clone());
        let mut events = Vec::new();

        for say in step {
            match say {
                Say::Words(words) => {
                    answer.text.push_str(words);
                    events.push(Ok(StepEvent::TextDelta {
                        id: "text".into(),
                        delta: words.into(),
                    }));
                }
                Say::Thought(thought) => {
                    answer.reasoning.push_str(thought);
                    events.push(Ok(StepEvent::ReasoningDelta {
                        id: "thought".into(),
                        delta: thought.into(),
                    }));
                }
                Say::AddTask(title) => {
                    let call = ToolCall {
                        id: uuid7().to_string(),
                        name: "add_task".into(),
                        arguments: json!({ "title": title }),
                        result_id: None,
                    };
                    answer.tool_calls.push(call.clone());
                    events.push(Ok(StepEvent::ToolCall(call)));
                }
                Say::CutCall => {
                    let call = ToolCall {
                        id: uuid7().to_string(),
                        name: "add_task".into(),
                        arguments: json!("{\"title\": \"Rep"),
                        result_id: None,
                    };
                    answer.tool_calls.push(call.clone());
                    events.push(Ok(StepEvent::ToolCall(call)));
                }
                Say::Length => answer.finish_reason = laravel::ai::FinishReason::Length,
                Say::Hang => return Ok(stream::iter(events).chain(stream::once(std::future::pending())).boxed()),
                Say::Fail(error) => {
                    events.push(Err(error.into()));
                    return Ok(stream::iter(events).boxed());
                }
                Say::Limit(message) => return Err(RateLimited::new("openai", message, None).into()),
            }
        }
        if !answer.tool_calls.is_empty() && answer.finish_reason != laravel::ai::FinishReason::Length {
            answer.finish_reason = laravel::ai::FinishReason::ToolCalls;
        }
        events.push(Ok(StepEvent::Finish(answer)));

        Ok(stream::iter(events).boxed())
    }
}

async fn person(email: &str) -> laravel::Result<User> {
    let user = create!(User {
        name: "Ada",
        email,
        password: "a-long-password",
        timezone: "Europe/Paris",
        ai_provider: Some(Provider::Anthropic),
        ai_model: Some("claude-sonnet-5-5".to_owned()),
        ai_model_name: Some("Claude Sonnet 5.5".to_owned()),
    })
    .await?;
    create!(AiKey {
        user: &user,
        provider: Provider::Anthropic,
        secret: "sk-ant-test-1234",
        last_four: "1234",
    })
    .await?;

    Ok(user)
}

async fn running_turn(chat: &AiChat, provider: Provider) -> laravel::Result<AiTurn> {
    create!(AiTurn {
        chat_id: chat.id,
        user_id: chat.user_id,
        idempotency_key: uuid7(),
        message: "Plan my week",
        provider,
        model: "claude-sonnet-5-5",
        beat_at: laravel::now().timestamp(),
    })
    .await
}

/// Starts a turn on a scripted provider, as `POST /agent/turns` does with a real one.
async fn started(chat: &AiChat, steps: Vec<Vec<Say>>) -> laravel::Result<AiTurn> {
    let turn = running_turn(chat, Provider::Anthropic).await?;
    run::start(turn.clone(), script(steps)).await?;

    Ok(turn)
}

/// Follows the turn until `seen` holds for the turn as the browser reads it.
async fn until(turn: &AiTurn, seen: impl Fn(&Value) -> bool) -> laravel::Result<Value> {
    let mut watched = run::watch(turn);

    task::timeout(5.seconds(), async {
        while let Some(turn) = watched.next().await? {
            let turn = serde_json::to_value(turn)?;
            if seen(&turn) {
                return Ok(turn);
            }
        }
        panic!("the turn ended without it");
    })
    .await?
}

async fn ended(turn: &AiTurn) -> laravel::Result<Value> {
    until(turn, |turn| turn["status"] != "running").await
}

async fn send(app: &Application, user: &User, body: Value) -> TestResponse {
    app.post("/agent/turns").acting_as(user).json(body).await
}

/// The turn a message started.
async fn turn_of(sent: &TestResponse) -> laravel::Result<AiTurn> {
    let id = sent.assert_created().json()["turn"]["id"].clone();

    AiTurn::find_or_fail(serde_json::from_value::<Uuid>(id)?).await
}

/// The parts as "text: ..." and "change: <title>", in order.
fn parts(turn: &Value) -> Vec<String> {
    turn["parts"]
        .as_array()
        .expect("parts")
        .iter()
        .map(|part| match part["kind"].as_str() {
            Some("text") => format!("text: {}", part["text"].as_str().unwrap()),
            _ => format!("change: {}", part["change"]["title"].as_str().unwrap()),
        })
        .collect()
}

/// What every provider asks of the chat before a new message: a result for each tool call, no reasoning, and an answer
/// between two messages of the person.
fn assert_acceptable(asked: &[Message]) {
    let (new, history) = asked.split_last().expect("the new message");
    assert_eq!(new.role, Role::User);
    let mut after = Role::Assistant;
    for message in history {
        assert!(
            !message
                .content
                .iter()
                .any(|part| matches!(part, ContentPart::Reasoning { .. })),
            "reasoning in {message:?}"
        );
        if message.role == Role::User {
            assert_eq!(after, Role::Assistant, "two messages of the person in a row");
        }
        after = message.role;
    }
    assert_eq!(after, Role::Assistant);

    let ids = |wanted: fn(&ContentPart) -> Option<&String>| -> Vec<String> {
        history
            .iter()
            .flat_map(|message| message.content.iter().filter_map(wanted).cloned())
            .collect()
    };
    let calls = ids(|part| match part {
        ContentPart::ToolCall(call) => Some(&call.id),
        _ => None,
    });
    let results = ids(|part| match part {
        ContentPart::ToolResult(result) => Some(&result.id),
        _ => None,
    });
    assert_eq!(calls, results);
}

#[laravel::test]
async fn a_message_is_answered_with_nobody_watching_and_the_same_key_answers_once(
    app: Application,
) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let fake = PlannerAgent::fake().reply("Your week is free.");
    let message = json!({ "key": uuid7(), "message": "  How is\n my week?  " });

    let first = send(&app, &user, message.clone()).await;
    first.assert_created().assert_json_path("turn.status", "running");
    first.assert_json_path("chat.title", "How is my week?");
    let turn = turn_of(&first).await?;
    ended(&turn).await?;

    let again = send(&app, &user, message).await;
    again.assert_ok().assert_json_path("turn.id", turn.id.to_string());
    again.assert_json_path("turn.status", "done");
    assert_eq!(parts(&again.json()["turn"]), ["text: Your week is free."]);
    assert_eq!(fake.recorded().len(), 1);

    // A page that comes back finds the finished answer, once, and the stream closes.
    let events = app
        .get(format!("/agent/turns/{}/events", turn.id))
        .acting_as(&user)
        .await;
    let events = events.assert_ok().text();
    assert_eq!(events.matches("event: turn").count(), 1, "{events}");
    assert!(events.contains("Your week is free."), "{events}");

    Ok(())
}

#[laravel::test]
async fn a_stopped_answer_keeps_its_finished_work_in_order_and_the_next_message_can_be_sent(
    app: Application,
) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let turn = started(
        &chat,
        vec![
            vec![Say::Thought("Hm."), Say::Words("I add it."), Say::AddTask("Report")],
            vec![Say::Words("Now "), Say::Words("the"), Say::Hang],
        ],
    )
    .await?;
    until(&turn, |turn| parts(turn).len() == 3).await?;

    let stopped = app
        .post(format!("/agent/turns/{}/stop", turn.id))
        .acting_as(&user)
        .await;

    stopped.assert_ok().assert_json_path("turn.status", "stopped");
    let whole = ["text: I add it.", "change: Report", "text: Now the"];
    assert_eq!(parts(&stopped.json()["turn"]), whole);
    assert_eq!(Task::query().filter(Task::user_id.eq(user.id)).count().await?, 1);

    let fake = PlannerAgent::fake().reply("Fine.");
    let next = send(
        &app,
        &user,
        json!({ "key": uuid7(), "chatId": chat.id, "message": "Go on" }),
    )
    .await;
    ended(&turn_of(&next).await?).await?;

    let asked = &fake.recorded()[0];
    assert_acceptable(&asked.messages);
    assert_eq!(asked.messages[asked.messages.len() - 2].text(), "Now the");
    assert!(
        asked.text.contains("already added the task \"Report\""),
        "{}",
        asked.text
    );
    assert!(asked.text.contains("Europe/Paris"), "{}", asked.text);

    Ok(())
}

#[laravel::test]
async fn a_stop_written_by_another_process_reaches_the_runner(_app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let turn = started(&chat_of(&user).await?, vec![vec![Say::Hang]]).await?;

    update!(AiTurn::query().filter(AiTurn::id.eq(turn.id)) { stop_requested: true }).await?;

    assert_eq!(ended(&turn).await?["status"], "stopped");

    Ok(())
}

#[laravel::test]
async fn a_failed_answer_says_why_without_the_providers_words_and_leaves_a_history_that_works(
    app: Application,
) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let refused = ProviderError::new("anthropic", Some(401), "invalid x-api-key sk-ant-test-1234", false);
    let turn = started(
        &chat,
        vec![
            vec![Say::AddTask("Report")],
            vec![Say::Thought("Hm."), Say::Fail(refused)],
        ],
    )
    .await?;

    let failed = ended(&turn).await?;

    assert_eq!(failed["notice"]["message"], NoticeCode::KeyRefused.message());
    assert_eq!(parts(&failed), ["change: Report"]);
    let page = app.get(format!("/agent/chats/{}", chat.id)).acting_as(&user).await;
    page.assert_ok().assert_json_path("turns.0.status", "failed");
    assert!(!page.text().contains("sk-ant"), "{}", page.text());

    let fake = PlannerAgent::fake().reply("Fine.");
    send(
        &app,
        &user,
        json!({ "key": uuid7(), "chatId": chat.id, "message": "Again" }),
    )
    .await
    .assert_created();
    until(&turn, |_| true).await?;
    task::timeout(5.seconds(), async {
        while fake.recorded().is_empty() {
            task::sleep(10.milliseconds()).await;
        }
    })
    .await?;
    assert_acceptable(&fake.recorded()[0].messages);

    Ok(())
}

#[laravel::test]
async fn the_agent_hears_what_the_person_did_with_its_changes(app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let turn = started(&chat, vec![vec![Say::AddTask("Report")], vec![Say::Words("Done.")]]).await?;
    ended(&turn).await?;

    app.post(format!("/agent/turns/{}/undo", turn.id))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json_path("changes.0.state", "undone");
    let fake = PlannerAgent::fake().reply("Fine.");
    let next = send(
        &app,
        &user,
        json!({ "key": uuid7(), "chatId": chat.id, "message": "And now?" }),
    )
    .await;
    ended(&turn_of(&next).await?).await?;

    let asked = &fake.recorded()[0].text;
    assert!(asked.contains("undid your adding of the task \"Report\""), "{asked}");

    Ok(())
}

#[laravel::test]
async fn an_answer_that_never_finishes_stops_after_25_steps_and_says_so(app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let turn = started(&chat, vec![vec![Say::AddTask("Report")]; 30]).await?;

    let stopped = ended(&turn).await?;

    assert_eq!(stopped["status"], "stopped");
    assert_eq!(stopped["notice"]["code"], "step_limit");

    // The tool call of the last step was never run, so it has no result to replay.
    let fake = PlannerAgent::fake().reply("Fine.");
    let next = send(
        &app,
        &user,
        json!({ "key": uuid7(), "chatId": chat.id, "message": "Go on" }),
    )
    .await;
    ended(&turn_of(&next).await?).await?;
    assert_acceptable(&fake.recorded()[0].messages);

    Ok(())
}

#[laravel::test]
async fn errors_that_share_a_status_are_told_apart(_app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let bad_request = |message: &str| Say::Fail(ProviderError::new("any", Some(400), message, false));

    for (provider, said, notice) in [
        (
            Provider::Anthropic,
            bad_request("prompt is too long: 210000 tokens > 200000 maximum"),
            "too_long",
        ),
        (
            Provider::Openai,
            bad_request("Your input exceeds the context window of this model."),
            "too_long",
        ),
        (
            Provider::Google,
            bad_request("API key not valid. Please pass a valid API key."),
            "key_refused",
        ),
        (
            Provider::Openai,
            Say::Limit("You exceeded your current quota, please check your plan"),
            "no_credit",
        ),
        (Provider::Openai, Say::Limit("Rate limit reached"), "rate_limited"),
        (Provider::Anthropic, bad_request("messages: something else"), "other"),
    ] {
        let turn = running_turn(&chat, provider).await?;
        run::start(turn.clone(), script(vec![vec![said]])).await?;

        assert_eq!(ended(&turn).await?["notice"]["code"], notice);
    }

    Ok(())
}

#[laravel::test]
async fn a_runner_that_breaks_still_ends_its_turn(_app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    // The provider's task panics, because the script has no step.
    let panicked = started(&chat, vec![]).await?;
    assert_eq!(ended(&panicked).await?["status"], "failed");

    // The runner itself fails on a history it cannot read.
    update!(AiTurn::query().filter(AiTurn::id.eq(panicked.id)) { messages: json!("broken") }).await?;
    let broken = started(&chat, vec![vec![Say::Words("Hi")]]).await?;

    let shown = ended(&broken).await?;
    assert_eq!(shown["status"], "failed");
    assert_eq!(shown["notice"]["code"], "other");

    Ok(())
}

#[laravel::test]
async fn a_running_turn_holds_the_person_only_while_its_runner_lives(app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let left_over = running_turn(&chat_of(&user).await?, Provider::Anthropic).await?;
    let _fake = PlannerAgent::fake().reply("Hello.");

    let busy = send(&app, &user, json!({ "key": uuid7(), "message": "Hi" })).await;
    busy.assert_status(409).assert_json_path("code", "busy");
    assert_eq!(
        AiChat::query().count().await?,
        1,
        "a refused message leaves no empty chat"
    );

    app.travel(61.seconds());
    send(&app, &user, json!({ "key": uuid7(), "message": "Hi" }))
        .await
        .assert_created();

    let closed = AiTurn::find_or_fail(left_over.id).await?;
    assert_eq!(closed.status, TurnStatus::Failed);
    assert_eq!(closed.notice_code, Some(NoticeCode::Interrupted));

    Ok(())
}

/// The shared test database runs a whole test on one connection, where no two requests can overlap. This test gets a
/// database of its own.
fn own_database() -> String {
    format!("facedive_turns_{}", std::process::id())
}

fn database_url(database: &str) -> String {
    let base = std::env::var("FACEDIVE_TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://facedive@127.0.0.1:5432/facedive_test".to_owned());

    format!("{}/{database}", base.rsplit_once('/').expect("a database URL").0)
}

fn overlapping() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_ENV", "testing"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("QUEUE_CONNECTION", "sync"),
            ("INERTIA_SSR", "false"),
            ("FACEDIVE_MODE", "self-host"),
        ])
        .with_env("DATABASE_URL", database_url(&own_database()))
        .create()
}

#[laravel::test(app = overlapping)]
async fn of_two_messages_sent_at_once_one_is_answered(app: Application) -> laravel::Result<()> {
    let databases = app.resolve::<DatabaseManager>().await;
    let admin = databases.connect(ConnectionConfig::new(database_url("postgres")))?;
    admin
        .query(AssertSqlSafe(format!("CREATE DATABASE {}", own_database())))
        .statement()
        .await?;
    app.command("migrate").await.assert_successful();

    let outcome = async {
        let other_tab = databases.connect(ConnectionConfig::new(database_url(&own_database())))?;
        let user = person("ada@example.com").await?;
        let chat = chat_of(&user).await?;
        let _fake = PlannerAgent::fake().reply("Hello.");
        let (theirs, key) = (uuid7(), uuid7());

        let mut answers = Vec::new();
        // The other tab's turn is stored but not yet committed when the request arrives, so only the index sees it.
        for sent in [key, uuid7()] {
            let mut first = other_tab.begin().await?;
            first
                .query(AssertSqlSafe(format!(
                    "INSERT INTO ai_turns (id, chat_id, user_id, idempotency_key, message, provider, model, beat_at)
                     VALUES ('{theirs}', '{}', '{}', '{key}', 'Hi', 'anthropic', 'claude-sonnet-5-5', now())",
                    chat.id, user.id
                )))
                .statement()
                .await?;

            let commit_once_the_request_waits = async {
                for _ in 0..500 {
                    let waiting: Option<i64> = other_tab
                        .query(
                            "SELECT count(*) FROM pg_stat_activity
                             WHERE datname = current_database() AND wait_event_type = 'Lock'",
                        )
                        .scalar()
                        .await?;
                    if waiting > Some(0) {
                        break;
                    }
                    task::sleep(10.milliseconds()).await;
                }
                first.commit().await
            };
            let (answer, committed) = task::join!(
                send(&app, &user, json!({ "key": sent, "message": "Hi" })),
                commit_once_the_request_waits
            );
            committed?;
            answers.push(answer);
            AiTurn::query().delete().await?;
        }

        Ok::<_, laravel::Error>((theirs, answers))
    }
    .await;

    admin
        .query(AssertSqlSafe(format!("DROP DATABASE {} WITH (FORCE)", own_database())))
        .statement()
        .await?;

    let (theirs, answers) = outcome?;
    answers[0].assert_ok().assert_json_path("turn.id", theirs.to_string());
    answers[1].assert_status(409).assert_json_path("code", "busy");

    Ok(())
}

/// A provider whose connection is cut after some words, as a stream that breaks or goes silent is.
struct Cut;

impl TextProvider for Cut {
    async fn stream_step(&self, _request: &StepRequest) -> laravel::Result<StepStream> {
        let _http = laravel::http::client::fake().with("*", laravel::http::client::failed_connection());
        let cut = laravel::http::client::get("https://provider.example/stream")
            .await
            .unwrap_err();
        let words = Ok(StepEvent::TextDelta {
            id: "text".into(),
            delta: "Starting an answer ".into(),
        });

        Ok(stream::iter([words, Err(cut.into())]).boxed())
    }
}

#[laravel::test]
async fn a_connection_cut_in_the_middle_of_an_answer_says_the_provider_is_not_answering_and_keeps_the_words(
    _app: Application,
) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let turn = running_turn(&chat, Provider::Anthropic).await?;
    run::start(turn.clone(), ProviderTarget::custom_named("anthropic", Cut)).await?;

    let failed = ended(&turn).await?;

    assert_eq!(failed["notice"]["code"], "unavailable");
    assert_eq!(parts(&failed), ["text: Starting an answer "]);

    Ok(())
}

/// What replaying the chat must not hand a provider: text of white space only, and a call whose arguments are not an
/// object. Anthropic answers 400 to both, for every later message of the chat.
fn assert_sendable(asked: &[Message]) {
    for message in asked {
        for part in &message.content {
            match part {
                ContentPart::Text { text } => assert!(!text.trim().is_empty(), "white space only in {message:?}"),
                ContentPart::ToolCall(call) => assert!(call.arguments.is_object(), "{call:?}"),
                _ => {}
            }
        }
    }
    assert_acceptable(asked);
}

/// Sends a second message in `chat` and returns what the provider was asked.
async fn replayed(app: &Application, user: &User, chat: &AiChat, first: &AiTurn) -> laravel::Result<Vec<Message>> {
    let fake = PlannerAgent::fake().reply("Fine.");
    let next = send(
        app,
        user,
        json!({ "key": uuid7(), "chatId": chat.id, "message": "Go on" }),
    )
    .await;
    ended(&turn_of(&next).await?).await?;
    until(first, |_| true).await?;

    Ok(fake.recorded()[0].messages.clone())
}

#[laravel::test]
async fn an_answer_of_white_space_is_not_replayed(app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let turn = started(&chat, vec![vec![Say::Words("\n\n"), Say::Hang]]).await?;
    until(&turn, |turn| !parts(turn).is_empty()).await?;
    run::stop(&turn).await?;

    let asked = replayed(&app, &user, &chat, &turn).await?;

    assert_sendable(&asked);
    assert_eq!(
        asked.len(),
        3,
        "the message, a closing answer, the new message: {asked:?}"
    );

    Ok(())
}

#[laravel::test]
async fn a_call_cut_off_by_the_token_limit_is_not_replayed(app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let turn = started(&chat, vec![vec![Say::CutCall], vec![Say::Words("Done.")]]).await?;
    assert_eq!(ended(&turn).await?["status"], "done");

    let asked = replayed(&app, &user, &chat, &turn).await?;

    assert_sendable(&asked);

    Ok(())
}

#[laravel::test]
async fn a_nul_character_in_a_tool_call_does_not_end_the_turn(_app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;
    let turn = started(&chat, vec![vec![Say::AddTask("Re\0port")], vec![Say::Words("Done.")]]).await?;

    assert_eq!(ended(&turn).await?["status"], "done");

    Ok(())
}

#[laravel::test]
async fn a_nul_character_in_the_message_is_never_a_server_error(app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let _fake = PlannerAgent::fake().reply("Fine.");

    let sent = send(&app, &user, json!({ "key": uuid7(), "message": "Plan\u{0}my week" })).await;

    assert!(sent.status().as_u16() < 500, "{}", sent.status());

    Ok(())
}

#[laravel::test]
async fn an_answer_that_reached_the_token_limit_says_so(_app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let turn = started(
        &chat_of(&user).await?,
        vec![vec![Say::Words("Half an ans"), Say::Length]],
    )
    .await?;

    let cut = ended(&turn).await?;

    assert_eq!(cut["status"], "stopped");
    assert_eq!(cut["notice"]["code"], "length_limit");
    assert_eq!(
        cut["notice"]["message"],
        "The answer reached its longest length and stopped there. Ask it to go on."
    );

    Ok(())
}

#[laravel::test]
async fn a_call_cut_by_the_token_limit_ends_the_turn_without_another_request(_app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let turn = running_turn(&chat_of(&user).await?, Provider::Anthropic).await?;
    let requests = Arc::new(AtomicUsize::new(0));
    let steps = vec![
        vec![Say::AddTask("Report"), Say::CutCall, Say::Length],
        vec![Say::Words("Done.")],
    ];
    let provider = ProviderTarget::custom_named("anthropic", Once(Script(Mutex::new(steps.into())), requests.clone()));
    run::start(turn.clone(), provider).await?;

    let cut = ended(&turn).await?;

    assert_eq!(cut["status"], "stopped");
    assert_eq!(cut["notice"]["code"], "length_limit");
    assert_eq!(parts(&cut), ["change: Report"]);
    assert_eq!(requests.load(Ordering::SeqCst), 1);

    Ok(())
}

#[laravel::test]
async fn an_error_inside_a_running_openai_stream_is_told_by_its_words(_app: Application) -> laravel::Result<()> {
    let user = person("ada@example.com").await?;
    let chat = chat_of(&user).await?;

    for (said, notice) in [
        (
            "You exceeded your current quota, please check your plan and billing details.",
            "no_credit",
        ),
        (
            "Rate limit reached for gpt-5 in organization org-1 on tokens per min.",
            "rate_limited",
        ),
    ] {
        let turn = running_turn(&chat, Provider::Openai).await?;
        let error = ProviderError::new("openai", None, said, true);
        run::start(turn.clone(), script(vec![vec![Say::Fail(error)]])).await?;

        assert_eq!(ended(&turn).await?["notice"]["code"], notice);
    }

    Ok(())
}
