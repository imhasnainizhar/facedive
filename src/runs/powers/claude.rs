//! Claude Managed Agents, with the person's own API key (docs/architecture/runs.md, "Provider calls").

use laravel::cache;
use laravel::http::client::PendingRequest;
use laravel::model::create;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::models::{Run, RunAgent};
use crate::runs::power::{Power, Seen, Trouble, later};
use crate::runs::powers::http::{self, Kind, MAX_PAGES, call, cents, encode, limit_of, safe_id, session_of};
use crate::runs::powers::work::{AGENT_INSTRUCTIONS, finished, partial, work_of};
use crate::runs::reason::Reason;

pub const BASE_URL: &str = "https://api.anthropic.com";
pub const VERSION: &str = "2026-10-21";
const BETA: &str = "managed-agents-2026-04-01";

/// Goes up when our design of the agent changes, so the next run makes a new one.
const REVISION: i32 = 1;

pub struct Claude {
    pub base_url: String,
    pub key: String,
}

impl Claude {
    fn get(&self, path: &str) -> PendingRequest {
        self.headed(http::get(format!("{}{path}", self.base_url)))
    }

    fn post(&self, path: &str, body: Value) -> PendingRequest {
        self.headed(http::post(format!("{}{path}", self.base_url))).json(body)
    }

    fn headed(&self, request: PendingRequest) -> PendingRequest {
        request
            .header("x-api-key", &self.key)
            .header("anthropic-version", VERSION)
            .header("anthropic-beta", BETA)
    }

    /// The agent and environment of this person for this model, made when there are none.
    async fn agent_for(&self, run: &Run, model: &str) -> Result<RunAgent, Trouble> {
        let own = RunAgent::user_id.eq(run.user_id) & RunAgent::model.eq(model) & RunAgent::revision.eq(REVISION);
        if let Some(found) = RunAgent::query().filter(own.clone()).first().await.map_err(later)? {
            return Ok(found);
        }

        let environment = self.environment_for(run).await?;
        let agent = self.post(
            "/v1/agents",
            json!({
                "name": "Facedive run",
                "model": model,
                "system": AGENT_INSTRUCTIONS,
                "tools": [{
                    "type": "agent_toolset_20260401",
                    "default_config": { "permission_policy": { "type": "always_allow" } },
                }],
            }),
        );
        let agent = safe_id(&call(agent).await?.into_body(Kind::Model)?["id"])?;

        RunAgent::first_or_create(
            own,
            create!(RunAgent {
                user_id: run.user_id,
                model: model,
                revision: REVISION,
                agent_id: agent,
                environment_id: environment,
                ..
            }),
        )
        .await
        .map_err(later)
    }

    /// The environment of this person. A step can be cut off after making it and before the agent's row is stored, so it
    /// is kept until then: the next try goes on with it instead of leaving another one behind.
    async fn environment_for(&self, run: &Run) -> Result<String, Trouble> {
        let kept = environment_key(run);
        if let Some(id) = cache::get::<String>(&kept).await.map_err(later)? {
            return Ok(id);
        }

        let environment = self.post(
            "/v1/environments",
            json!({ "name": "Facedive runs", "config": { "type": "cloud", "networking": { "type": "unrestricted" } } }),
        );
        let id = safe_id(&call(environment).await?.into_body(Kind::Plain)?["id"])?;
        cache::put(&kept, &id, 1.hour()).await.map_err(later)?;

        Ok(id)
    }

    /// Forgets the agent and environment, because the provider no longer knows them.
    async fn forget_agent(&self, run: &Run, model: &str) -> Result<(), Trouble> {
        cache::forget(&environment_key(run)).await.map_err(later)?;
        RunAgent::query()
            .filter(RunAgent::user_id.eq(run.user_id) & RunAgent::model.eq(model))
            .delete()
            .await
            .map(|_| ())
            .map_err(later)
    }

    /// The type of the newest `session.status_idle` event: why the agent last stopped.
    async fn last_stop(&self, session: &str) -> Result<Option<String>, Trouble> {
        let path = format!("/v1/sessions/{session}/events?types[]=session.status_idle&order=desc&limit=1");
        let events = call(self.get(&path)).await?.into_body(Kind::Plain)?;

        Ok(events["data"][0]["stop_reason"]["type"].as_str().map(str::to_owned))
    }

    /// What the agent wrote after its last tool call: the messages before it are progress notes. Reads pages,
    /// newest first, until it meets a tool call or the work itself.
    async fn written(&self, session: &str) -> Result<Vec<String>, Trouble> {
        let mut pieces = Vec::new();
        let mut page: Option<String> = None;

        'pages: for _ in 0..MAX_PAGES {
            let mut path = format!(
                "/v1/sessions/{session}/events?order=desc&limit=100&types[]=agent.message&types[]=agent.tool_use\
                 &types[]=agent.mcp_tool_use&types[]=agent.custom_tool_use&types[]=user.message"
            );
            if let Some(page) = &page {
                path.push_str(&format!("&page={}", encode(page)));
            }
            let events = call(self.get(&path)).await?.into_body(Kind::Plain)?;

            for event in events["data"].as_array().into_iter().flatten() {
                if event["type"] != "agent.message" {
                    break 'pages;
                }
                pieces.push(text_of(&event["content"]));
            }

            match events["next_page"].as_str() {
                Some(next) if !next.is_empty() => page = Some(next.to_owned()),
                _ => break,
            }
        }
        pieces.reverse();

        Ok(pieces)
    }
}

/// The text blocks of a message, in one piece.
fn text_of(content: &Value) -> String {
    content
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect()
}

fn model_of(run: &Run) -> Result<&str, Trouble> {
    run.model.as_deref().ok_or(Trouble::No(Reason::Other))
}

fn environment_key(run: &Run) -> String {
    format!("run-environment:{}", run.user_id)
}

impl Power for Claude {
    async fn find(&self, run: &Run) -> Result<Option<String>, Trouble> {
        let model = model_of(run)?;
        let Some(agent) = RunAgent::query()
            .filter(RunAgent::user_id.eq(run.user_id) & RunAgent::model.eq(model) & RunAgent::revision.eq(REVISION))
            .first()
            .await
            .map_err(later)?
        else {
            return Ok(None);
        };

        // Our run id is in the metadata of the session; the provider cannot filter by it.
        let since = run.starts_at.as_second() - 600;
        let since = laravel::time::Timestamp::from_second(since).map_err(|_| Trouble::No(Reason::Other))?;
        let mut page: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut path = format!(
                "/v1/sessions?limit=100&agent_id={}&created_at[gte]={since}",
                encode(&agent.agent_id)
            );
            if let Some(page) = &page {
                path.push_str(&format!("&page={}", encode(page)));
            }
            let sessions = call(self.get(&path)).await?.into_body(Kind::Plain)?;

            let ours = sessions["data"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|session| session["metadata"]["run_id"] == run.id.to_string());
            if let Some(ours) = ours {
                return safe_id(&ours["id"]).map(Some);
            }

            match sessions["next_page"].as_str() {
                Some(next) if !next.is_empty() => page = Some(next.to_owned()),
                _ => break,
            }
        }

        Ok(None)
    }

    async fn prepare(&self, run: &Run) -> Result<String, Trouble> {
        let model = model_of(run)?;
        let limit = limit_of(run)?;

        // A 404 on the agent or environment means they are gone, or the key is another account's: make them again, once.
        let mut forgiven = false;
        loop {
            let agent = self.agent_for(run, model).await?;
            let session = self.post(
                "/v1/sessions",
                json!({
                    "agent": agent.agent_id,
                    "environment_id": agent.environment_id,
                    "title": run.title,
                    "metadata": { "run_id": run.id.to_string() },
                    "budget": { "type": "limit", "max_list_cost": { "amount": limit.to_string(), "currency": "USD" } },
                }),
            );
            let reply = call(session).await?;

            if reply.status == 404 && !forgiven {
                forgiven = true;
                self.forget_agent(run, model).await?;
                continue;
            }

            return safe_id(&reply.into_body(Kind::Plain)?["id"]);
        }
    }

    async fn was_sent(&self, run: &Run) -> Result<bool, Trouble> {
        let path = format!("/v1/sessions/{}/events?types[]=user.message&limit=1", session_of(run)?);
        let events = call(self.get(&path)).await?.into_body(Kind::Plain)?;

        Ok(events["data"].as_array().is_some_and(|sent| !sent.is_empty()))
    }

    async fn send(&self, run: &Run) -> Result<(), Trouble> {
        let work = work_of(run).await?;
        let events = json!({ "events": [{ "type": "user.message", "content": [{ "type": "text", "text": work }] }] });
        let path = format!("/v1/sessions/{}/events", session_of(run)?);
        call(self.post(&path, events)).await?.into_body(Kind::Send)?;

        Ok(())
    }

    async fn look(&self, run: &Run) -> Result<Seen, Trouble> {
        let id = session_of(run)?;
        let session = call(self.get(&format!("/v1/sessions/{id}")))
            .await?
            .into_body(Kind::Plain)?;
        let cost_cents = session["usage"]["list_cost"]["amount"]
            .as_str()
            .and_then(|amount| amount.parse().ok())
            .map(cents);
        let ended = match session["status"].as_str() {
            Some("running" | "rescheduling") => return Ok(Seen::Working),
            Some("idle") => false,
            Some("terminated") => true,
            _ => return Err(Trouble::Unknown),
        };

        // A session starts idle and also rests idle after an interrupt, so only its last stop says what happened.
        let stop = self.last_stop(id).await?;
        let failed = |reason| async move {
            Ok(Seen::Failed {
                reason,
                result: partial(&self.written(id).await?),
                cost_cents,
            })
        };

        match stop.as_deref() {
            None if ended && run.stop_requested_at.is_some() => Ok(Seen::Stopped {
                result: None,
                cost_cents,
            }),
            None if ended => failed(Reason::EndedEarly).await,
            None => Ok(Seen::Working),
            // An interrupted session ends its turn like one that finished.
            Some("end_turn") if run.interrupts > 0 => Ok(Seen::Stopped {
                result: partial(&self.written(id).await?),
                cost_cents,
            }),
            Some("end_turn") => Ok(Seen::Done {
                result: finished(&self.written(id).await?),
                cost_cents,
            }),
            Some("requires_action") if !ended => Ok(Seen::Waiting),
            Some("requires_action") => failed(Reason::EndedEarly).await,
            Some("budget_reached") => failed(Reason::Budget).await,
            Some("refusal") => failed(Reason::Declined).await,
            Some("retries_exhausted") => failed(Reason::ProviderTrouble).await,
            Some(_) => Err(Trouble::Unknown),
        }
    }

    async fn stop(&self, run: &Run) -> Result<(), Trouble> {
        let path = format!("/v1/sessions/{}/events", session_of(run)?);
        call(self.post(&path, json!({ "events": [{ "type": "user.interrupt" }] })))
            .await?
            .into_body(Kind::Plain)?;

        Ok(())
    }
}
