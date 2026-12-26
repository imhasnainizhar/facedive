use app::models::{AiKey, ClaudeRoutine, PowerKind, Provider, Repeats, Run, RunAgent, RunPlan, RunState, User};
use app::runs::power::{Power, Seen, Trouble, Way, choose};
use app::runs::powers::claude::Claude;
use app::runs::powers::openai::OpenAi;
use app::runs::powers::routine::Routine;
use app::runs::reason::Reason;
use laravel::http::client::{self, Request};
use laravel::model::create;
use laravel::str::uuid7;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use serde_json::Value;

const KEY: &str = "sk-test-SECRET-KEY-1234";

fn claude() -> Claude {
    Claude {
        base_url: "https://api.anthropic.com".into(),
        key: KEY.into(),
    }
}

fn openai() -> OpenAi {
    OpenAi {
        base_url: "https://api.openai.com/v1".into(),
        key: KEY.into(),
    }
}

async fn person(zone: &str) -> laravel::Result<User> {
    create!(User {
        name: "Ada",
        email: format!("{}@example.com", uuid7()),
        password: "a-long-password",
        timezone: zone
    })
    .await
}

/// A run that has started, in the plan's power. `session` is set once the session is made.
async fn run_of(owner: &User, power: PowerKind, session: Option<&str>) -> laravel::Result<Run> {
    let plan = create!(RunPlan {
        user: owner,
        idempotency_key: uuid7(),
        title: "Summarise my week",
        instructions: "Read the notes and write a summary.",
        power: power,
        model: (power != PowerKind::ClaudeApp).then_some("claude-sonnet-5-5"),
        spend_limit_cents: (power != PowerKind::ClaudeApp).then_some(200),
        first_on: date(2027, 1, 4),
        start_minute: 540,
        repeats: Repeats::Never,
    })
    .await?;
    let mut run = create!(Run {
        user_id: owner.id,
        plan_id: plan.id,
        slot_on: date(2027, 1, 4),
        starts_at: "2027-01-04T08:00:00Z".parse::<laravel::time::Timestamp>().unwrap(),
        title: plan.title.clone(),
        instructions: plan.instructions.clone(),
        power: power,
        model: plan.model.clone(),
        spend_limit_cents: plan.spend_limit_cents,
        state: RunState::Starting,
        check_at: laravel::now().timestamp(),
    })
    .await?;
    run.session_id = session.map(str::to_owned);

    Ok(run)
}

fn json_of(body: Value) -> client::FakeResponse {
    client::response().json(body)
}

/// The path and query of a request, after the host.
fn at(request: &Request) -> String {
    let url = request.url();
    url[url.find("://").map_or(0, |at| at + 3)..]
        .split_once('/')
        .map(|(_, rest)| format!("/{rest}"))
        .unwrap_or_default()
}

#[laravel::test]
async fn a_session_made_before_a_lost_answer_is_found_again_by_run_id_on_a_later_page(
    _app: Application,
) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Claude, None).await?;
    let ours = run.id.to_string();

    // Nobody made an agent for this person yet, so no session can exist.
    let http = client::fake();
    assert_eq!(claude().find(&run).await, Ok(None));
    http.assert_nothing_sent();

    create!(RunAgent {
        user: &owner,
        model: "claude-sonnet-5-5",
        revision: 1,
        agent_id: "agent_1",
        environment_id: "env_1"
    })
    .await?;
    let http = client::fake().with("api.anthropic.com/v1/sessions*", move |request: &Request| {
        if at(request).contains("page=next-1") {
            json_of(json!({ "data": [{ "id": "sesn_ours", "metadata": { "run_id": ours } }], "next_page": null }))
        } else {
            json_of(json!({
                "data": [{ "id": "sesn_other", "metadata": { "run_id": "another" } }, { "id": "sesn_bare", "metadata": {} }],
                "next_page": "next-1",
            }))
        }
    });

    assert_eq!(claude().find(&run).await, Ok(Some("sesn_ours".to_owned())));
    http.assert_sent(|request| {
        at(request).contains("agent_id=agent_1") && at(request).contains("created_at[gte]=2027-01-04T07:50")
    });

    // The same session of another run is not ours.
    let other = run_of(&owner, PowerKind::Claude, None).await?;
    assert_eq!(claude().find(&other).await, Ok(None));

    Ok(())
}

#[laravel::test]
async fn openai_finds_its_session_by_run_id_and_ignores_another_runs(_app: Application) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Openai, None).await?;
    let ours = run.id.to_string();

    let http = client::fake().with("api.openai.com/v1/agents/sessions*", move |_: &Request| {
        json_of(json!({ "data": [
            { "id": "sess_other", "metadata": { "run_id": "another" } },
            { "id": "sess_ours", "metadata": { "run_id": ours } },
        ] }))
    });

    assert_eq!(openai().find(&run).await, Ok(Some("sess_ours".to_owned())));
    http.assert_sent(|request| {
        request.has_header("openai-beta", "agents=v1") && at(request).contains("metadata[run_id]=")
    });

    Ok(())
}

#[laravel::test]
async fn claude_is_done_only_after_its_own_end_of_turn_and_never_after_an_interrupt_or_a_bare_idle(
    _app: Application,
) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let mut run = run_of(&owner, PowerKind::Claude, Some("sesn_1")).await?;

    // A session starts idle: without a stop on record nothing has happened yet.
    let http = client::fake()
        .with("api.anthropic.com/v1/sessions/sesn_1/events*", json!({ "data": [] }))
        .with(
            "api.anthropic.com/v1/sessions/sesn_1",
            json!({ "status": "idle", "usage": { "list_cost": { "amount": "37", "currency": "USD" } } }),
        );
    assert_eq!(claude().look(&run).await, Ok(Seen::Working));
    drop(http);

    // The stop of the turn, and what the agent wrote.
    let ended = |stop: Value| {
        client::fake()
            .with("api.anthropic.com/v1/sessions/sesn_1/events*", move |request: &Request| {
                if at(request).contains("session.status_idle") {
                    json_of(json!({ "data": [{ "type": "session.status_idle", "stop_reason": stop.clone() }] }))
                } else {
                    json_of(json!({ "data": [{ "type": "agent.message", "content": [{ "type": "text", "text": "Done." }] }] }))
                }
            })
            .with(
                "api.anthropic.com/v1/sessions/sesn_1",
                json!({ "status": "idle", "usage": { "list_cost": { "amount": "37", "currency": "USD" } } }),
            )
    };

    let _http = ended(json!({ "type": "end_turn" }));
    assert_eq!(
        claude().look(&run).await,
        Ok(Seen::Done {
            result: "Done.".into(),
            cost_cents: Some(37)
        })
    );

    // An interrupt also ends in end_turn: our own stop decides.
    run.stop_requested_at = Some(laravel::now().timestamp());
    run.interrupts = 1;
    assert_eq!(
        claude().look(&run).await,
        Ok(Seen::Stopped {
            result: Some("Done.".into()),
            cost_cents: Some(37)
        })
    );

    Ok(())
}

#[laravel::test]
async fn a_run_that_finished_before_its_stop_was_sent_is_done(_app: Application) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let mut run = run_of(&owner, PowerKind::Claude, Some("sesn_1")).await?;
    run.stop_requested_at = Some(laravel::now().timestamp());

    let _http = client::fake()
        .with(
            "api.anthropic.com/v1/sessions/sesn_1/events*",
            json!({ "data": [{ "type": "agent.message", "stop_reason": { "type": "end_turn" }, "content": [{ "type": "text", "text": "Done." }] }] }),
        )
        .with("api.anthropic.com/v1/sessions/sesn_1", json!({ "status": "idle" }));

    assert_eq!(
        claude().look(&run).await,
        Ok(Seen::Done {
            result: "Done.".into(),
            cost_cents: None
        })
    );

    Ok(())
}

#[laravel::test]
async fn a_passing_rate_limit_that_mentions_billing_is_not_an_empty_account(_app: Application) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Openai, Some("sess_1")).await?;

    for (code, says) in [
        ("rate_limit_exceeded", Trouble::Later),
        ("insufficient_quota", Trouble::No(Reason::NoCredit)),
    ] {
        let _http = client::fake().with(
            "api.openai.com/*",
            client::response().status(429).json(json!({ "error": {
                "code": code,
                "message": "Rate limit reached. See https://platform.openai.com/account/billing to raise your quota.",
            } })),
        );
        assert_eq!(openai().was_sent(&run).await, Err(says), "{code}");
    }

    Ok(())
}

#[laravel::test]
async fn claude_tells_waiting_budget_and_refusal_apart(_app: Application) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Claude, Some("sesn_1")).await?;

    for (stop, seen) in [
        ("requires_action", Seen::Waiting),
        (
            "budget_reached",
            Seen::Failed {
                reason: Reason::Budget,
                result: None,
                cost_cents: None,
            },
        ),
        (
            "refusal",
            Seen::Failed {
                reason: Reason::Declined,
                result: None,
                cost_cents: None,
            },
        ),
    ] {
        let _http = client::fake()
            .with(
                "api.anthropic.com/v1/sessions/sesn_1/events*",
                move |request: &Request| {
                    if at(request).contains("session.status_idle") {
                        json_of(json!({ "data": [{ "stop_reason": { "type": stop } }] }))
                    } else {
                        json_of(json!({ "data": [] }))
                    }
                },
            )
            .with("api.anthropic.com/v1/sessions/sesn_1", json!({ "status": "idle" }));

        assert_eq!(claude().look(&run).await, Ok(seen), "{stop}");
    }

    Ok(())
}

#[laravel::test]
async fn openai_is_not_done_after_a_cancelled_turn_or_before_any_turn_and_tells_its_stops_apart(
    _app: Application,
) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let mut run = run_of(&owner, PowerKind::Openai, Some("sess_1")).await?;

    let session = |status: &'static str, turns: Value| {
        client::fake()
            .with(
                "api.openai.com/v1/agents/sessions/sess_1/turns/turn_1/items*",
                json!({ "data": [], "has_more": false }),
            )
            .with(
                "api.openai.com/v1/agents/sessions/sess_1/turns*",
                json!({ "data": turns, "has_more": false }),
            )
            .with(
                "api.openai.com/v1/agents/sessions/sess_1",
                json!({ "status": status, "spend_control": { "consumed": 12, "limit": 200 } }),
            )
    };
    let failed = |reason, result| {
        Ok(Seen::Failed {
            reason,
            result,
            cost_cents: Some(12),
        })
    };

    // Idle with no turn yet proves nothing.
    drop(session("idle", json!([])));
    let _http = session("idle", json!([]));
    assert_eq!(openai().look(&run).await, Ok(Seen::Working));

    // An interrupt cancels the turn; without our own stop, a cancelled turn is a session that ended early.
    let _http = session(
        "idle",
        json!([{ "id": "turn_1", "status": "cancelled", "subagent_id": null }]),
    );
    assert_eq!(openai().look(&run).await, failed(Reason::EndedEarly, None));
    run.stop_requested_at = Some(laravel::now().timestamp());
    assert_eq!(
        openai().look(&run).await,
        Ok(Seen::Stopped {
            result: None,
            cost_cents: Some(12)
        })
    );

    // A turn of a subagent is not the root turn.
    let _http = session(
        "in_progress",
        json!([{ "id": "turn_2", "status": "completed", "subagent_id": "sub_1" }, { "id": "turn_1", "status": "waiting", "subagent_id": null }]),
    );
    assert_eq!(openai().look(&run).await, Ok(Seen::Waiting));

    let _http = session(
        "budget_reached",
        json!([{ "id": "turn_1", "status": "cancelled", "subagent_id": null }]),
    );
    assert_eq!(openai().look(&run).await, failed(Reason::Budget, None));

    let _http = session(
        "failed",
        json!([{ "id": "turn_1", "status": "failed", "subagent_id": null, "error": { "code": "misalignment_policy_violation", "message": "x" } }]),
    );
    assert_eq!(openai().look(&run).await, failed(Reason::Declined, None));

    Ok(())
}

#[laravel::test]
async fn the_answer_is_the_text_after_the_last_tool_call_joined_across_pages_and_cut_when_huge(
    _app: Application,
) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Claude, Some("sesn_1")).await?;
    let message = |text: String| json!({ "type": "agent.message", "content": [{ "type": "text", "text": text }, { "type": "redacted" }] });
    let huge = format!("x\0{}", "x".repeat(250_000));

    // Newest first: the end of the answer on the first page, its start and what came before it on the second.
    let _http = client::fake()
        .with(
            "api.anthropic.com/v1/sessions/sesn_1/events*",
            move |request: &Request| {
                let url = at(request);
                if url.contains("session.status_idle") {
                    json_of(json!({ "data": [{ "stop_reason": { "type": "end_turn" } }] }))
                } else if url.contains("page=older") {
                    json_of(json!({ "data": [
                    message(huge.clone()),
                    { "type": "agent.tool_use" },
                    message("Looking again.".into()),
                ] }))
                } else {
                    json_of(json!({ "data": [
                    message("Second part.".into()),
                ], "next_page": "older" }))
                }
            },
        )
        .with("api.anthropic.com/v1/sessions/sesn_1", json!({ "status": "idle" }));

    let Ok(Seen::Done { result, .. }) = claude().look(&run).await else {
        panic!("the session ended its turn");
    };
    assert!(result.starts_with(&"x".repeat(1000)), "the cut keeps the start");
    assert!(result.ends_with("[Cut here: the answer is longer than 200,000 characters.]"));
    assert!(!result.contains("Looking again") && !result.contains('\0'));
    assert!(result.chars().count() < 200_100);

    // And a short one: only what follows the last tool call, in the order it was written.
    let _http = client::fake()
        .with(
            "api.anthropic.com/v1/sessions/sesn_1/events*",
            move |request: &Request| {
                if at(request).contains("session.status_idle") {
                    json_of(json!({ "data": [{ "stop_reason": { "type": "end_turn" } }] }))
                } else {
                    json_of(json!({ "data": [
                    message("Second part.".into()),
                    message("First part.".into()),
                    { "type": "agent.tool_use" },
                    message("Looking again.".into()),
                ] }))
                }
            },
        )
        .with(
            "api.anthropic.com/v1/sessions/sesn_1",
            json!({ "status": "terminated" }),
        );
    let Ok(Seen::Done { result, .. }) = claude().look(&run).await else {
        panic!("it ended after its turn");
    };
    assert_eq!(result, "First part.\n\nSecond part.");

    // OpenAI: the commentary is left out, the parts of one message are joined without a break.
    let run = run_of(&owner, PowerKind::Openai, Some("sess_1")).await?;
    let _http = client::fake()
        .with(
            "api.openai.com/v1/agents/sessions/sess_1/turns/turn_1/items*",
            json!({ "data": [
                { "type": "message", "role": "assistant", "phase": "commentary", "content": [{ "type": "output_text", "text": "Searching." }] },
                { "type": "reasoning" },
                { "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "the work" }] },
                { "type": "message", "role": "assistant", "phase": "final_answer", "content": [{ "type": "output_text", "text": "Hel" }, { "type": "output_text", "text": "lo." }] },
            ], "has_more": false }),
        )
        .with("api.openai.com/v1/agents/sessions/sess_1/turns*", json!({ "data": [{ "id": "turn_1", "status": "completed", "subagent_id": null }] }))
        .with("api.openai.com/v1/agents/sessions/sess_1", json!({ "status": "idle" }));
    assert_eq!(
        openai().look(&run).await,
        Ok(Seen::Done {
            result: "Hello.".into(),
            cost_cents: None
        })
    );

    Ok(())
}

#[laravel::test]
async fn a_busy_provider_is_later_a_lost_answer_is_unknown_and_the_routine_never_says_later_for_a_5xx(
    _app: Application,
) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Claude, Some("sesn_1")).await?;
    let routine = Routine {
        base_url: "https://api.anthropic.com".into(),
        routine_id: "trig_01AbC".into(),
        token: KEY.into(),
    };
    let provider = claude();

    for (status, body, claude_says, routine_says) in [
        (429, json!({}), Trouble::Later, Trouble::No(Reason::RateLimited)),
        (500, json!({}), Trouble::Later, Trouble::Unknown),
        (529, json!({}), Trouble::Later, Trouble::Unknown),
        (
            429,
            json!({ "error": { "code": "insufficient_quota", "message": "You exceeded your current quota" } }),
            Trouble::No(Reason::NoCredit),
            Trouble::No(Reason::RateLimited),
        ),
        (
            400,
            json!({ "error": { "message": "Your credit balance is too low" } }),
            Trouble::No(Reason::NoCredit),
            Trouble::No(Reason::NoCredit),
        ),
        (
            400,
            json!({ "error": { "message": "bad" } }),
            Trouble::No(Reason::Other),
            Trouble::No(Reason::Other),
        ),
        (
            401,
            json!({}),
            Trouble::No(Reason::KeyRefused),
            Trouble::No(Reason::KeyRefused),
        ),
        (
            402,
            json!({}),
            Trouble::No(Reason::NoCredit),
            Trouble::No(Reason::NoCredit),
        ),
    ] {
        let _http = client::fake().with("api.anthropic.com/*", client::response().status(status).json(body));
        assert_eq!(provider.was_sent(&run).await, Err(claude_says), "claude {status}");
        assert_eq!(routine.fire(&run).await, Err(routine_says), "routine {status}");
    }

    // A connection that fails after a request may have left is not a certain "no".
    let _http = client::fake().with("api.anthropic.com/*", client::failed_connection());
    assert_eq!(provider.was_sent(&run).await, Err(Trouble::Unknown));
    assert_eq!(routine.fire(&run).await, Err(Trouble::Unknown));

    // A model that is gone says so on the call that names it.
    let owner_run = run_of(&owner, PowerKind::Openai, None).await?;
    let _http = client::fake().with("api.openai.com/*", 404);
    assert_eq!(openai().prepare(&owner_run).await, Err(Trouble::No(Reason::ModelGone)));

    Ok(())
}

#[laravel::test]
async fn a_5xx_on_the_work_is_unknown_and_a_429_is_later(_app: Application) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let claude_run = run_of(&owner, PowerKind::Claude, Some("sesn_1")).await?;
    let openai_run = run_of(&owner, PowerKind::Openai, Some("sesn_1")).await?;

    for (status, says) in [(429, Trouble::Later), (500, Trouble::Unknown), (529, Trouble::Unknown)] {
        let _http = client::fake().with("api.anthropic.com/*", client::response().status(status).json(json!({})));
        assert_eq!(claude().send(&claude_run).await, Err(says), "claude {status}");
        let _http = client::fake().with("api.openai.com/*", client::response().status(status).json(json!({})));
        assert_eq!(openai().send(&openai_run).await, Err(says), "openai {status}");
    }

    Ok(())
}

#[laravel::test]
async fn a_dropped_connection_is_unknown_and_a_refused_one_is_later(_app: Application) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Openai, Some("sess_1")).await?;

    // A server that takes the request and hangs up without an answer.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut buffer = [0; 4096];
            let _ = tokio::io::AsyncReadExt::read(&mut stream, &mut buffer).await;
        }
    });
    let hung_up = OpenAi {
        base_url: format!("http://{address}"),
        key: KEY.into(),
    };
    assert_eq!(hung_up.was_sent(&run).await, Err(Trouble::Unknown));

    // A port nobody listens on: nothing can have reached the provider.
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let nobody = OpenAi {
        base_url: format!("http://{}", closed.local_addr().unwrap()),
        key: KEY.into(),
    };
    drop(closed);
    assert_eq!(nobody.was_sent(&run).await, Err(Trouble::Later));

    Ok(())
}

#[laravel::test]
async fn the_routine_keeps_a_session_address_only_from_claude_and_sends_the_person_s_date_first(
    _app: Application,
) -> laravel::Result<()> {
    let owner = person("Europe/Paris").await?;
    let run = run_of(&owner, PowerKind::ClaudeApp, None).await?;
    let routine = Routine {
        base_url: "https://api.anthropic.com".into(),
        routine_id: "trig_01AbC".into(),
        token: "sk-ant-oat01-TOKEN".into(),
    };

    for (given, kept) in [
        (
            json!("https://claude.ai/code/session_1"),
            Some("https://claude.ai/code/session_1"),
        ),
        (json!("https://claude.ai.evil.example/x"), None),
        (json!("http://claude.ai/code/session_1"), None),
        (json!("https://evil.example/https://claude.ai/"), None),
        (json!(null), None),
    ] {
        let http = client::fake().with(
            "api.anthropic.com/v1/claude_code/routines/trig_01AbC/fire",
            json!({ "claude_code_session_url": given }),
        );
        assert_eq!(routine.fire(&run).await, Ok(kept.map(str::to_owned)), "{given}");

        http.assert_sent(|request| {
            request.has_header("authorization", "Bearer sk-ant-oat01-TOKEN")
                && request.data()["text"].as_str().is_some_and(|text| {
                    text.starts_with(
                        "For the person you work for it is Monday 4 January 2027, 09:00 (Europe/Paris).\n\n",
                    ) && text.ends_with("Read the notes and write a summary.")
                })
        });
    }

    Ok(())
}

#[laravel::test]
async fn a_stale_agent_is_made_again_once_and_the_session_carries_our_run_id_and_limit(
    _app: Application,
) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Claude, None).await?;
    create!(RunAgent {
        user: &owner,
        model: "claude-sonnet-5-5",
        revision: 1,
        agent_id: "agent_old",
        environment_id: "env_old"
    })
    .await?;

    let http = client::fake().with("api.anthropic.com/v1/*", |request: &Request| {
        let url = at(request);
        if url == "/v1/environments" {
            json_of(json!({ "id": "env_new" }))
        } else if url == "/v1/agents" {
            json_of(json!({ "id": "agent_new" }))
        } else if request.data()["agent"] == "agent_old" {
            client::response()
                .status(404)
                .json(json!({ "error": { "type": "not_found_error" } }))
        } else {
            json_of(json!({ "id": "sesn_new", "status": "idle" }))
        }
    });

    assert_eq!(claude().prepare(&run).await, Ok("sesn_new".to_owned()));
    let kept = RunAgent::query().get().await?;
    assert_eq!(
        kept.iter()
            .map(|agent| (agent.agent_id.as_str(), agent.environment_id.as_str()))
            .collect::<Vec<_>>(),
        [("agent_new", "env_new")]
    );
    http.assert_sent(|request| {
        at(request) == "/v1/sessions"
            && request.data()["metadata"]["run_id"] == run.id.to_string()
            && request.data()["budget"]["max_list_cost"] == json!({ "amount": "200", "currency": "USD" })
            && request.has_header("x-api-key", KEY)
    });
    http.assert_sent(|request| {
        at(request) == "/v1/agents"
            && request.data()["system"]
                .as_str()
                .is_some_and(|system| system.contains("never ask"))
    });

    // If even the new agent is refused, it stops after the one retry.
    let http = client::fake().with("api.anthropic.com/v1/*", |request: &Request| {
        match at(request).as_str() {
            "/v1/environments" => json_of(json!({ "id": "env_next" })),
            "/v1/agents" => json_of(json!({ "id": "agent_next" })),
            _ => client::response().status(404).json(json!({})),
        }
    });
    assert_eq!(claude().prepare(&run).await, Err(Trouble::No(Reason::Other)));
    // The session is refused, the agent and environment are made again, the session is refused again, and that is all.
    http.assert_sent_count(4);

    Ok(())
}

#[laravel::test]
async fn the_power_is_chosen_from_the_person_s_own_key_or_routine(_app: Application) -> laravel::Result<()> {
    let owner = person("UTC").await?;
    let stranger = person("UTC").await?;
    let run = run_of(&owner, PowerKind::Claude, None).await?;

    assert!(matches!(choose(&run).await, Err(Trouble::No(Reason::NoKey))));
    create!(AiKey {
        user: &stranger,
        provider: Provider::Anthropic,
        secret: "sk-ant-stranger",
        last_four: "nger"
    })
    .await?;
    assert!(matches!(choose(&run).await, Err(Trouble::No(Reason::NoKey))));
    create!(AiKey {
        user: &owner,
        provider: Provider::Anthropic,
        secret: "sk-ant-mine",
        last_four: "mine"
    })
    .await?;
    let Ok(Way::Session(_)) = choose(&run).await else {
        panic!("the person's own key is enough");
    };

    // A routine of another person is no routine of this one.
    let theirs = create!(ClaudeRoutine {
        user: &stranger,
        name: "Digest",
        routine_id: "trig_01AbC",
        token: "tok",
        last_four: "tok"
    })
    .await?;
    let mut app_run = run_of(&owner, PowerKind::ClaudeApp, None).await?;
    app_run.routine_id = Some(theirs.id);
    assert!(matches!(choose(&app_run).await, Err(Trouble::No(Reason::NoRoutine))));
    app_run.routine_id = None;
    assert!(matches!(choose(&app_run).await, Err(Trouble::No(Reason::NoRoutine))));

    Ok(())
}
