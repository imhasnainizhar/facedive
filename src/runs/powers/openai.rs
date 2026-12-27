//! OpenAI's managed agent sessions, with the person's own API key (docs/architecture/runs.md, "Provider calls").

use laravel::http::client::{self, PendingRequest};
use serde_json::{Value, json};

use crate::models::Run;
use crate::runs::power::{Power, Seen, Trouble};
use crate::runs::powers::http::{
    AGENT_INSTRUCTIONS, DEFAULT_SPEND_CENTS, Kind, MAX_PAGES, call, cents, encode, finished, partial, safe_id, work_of,
};
use crate::runs::reason::Reason;

pub const BASE_URL: &str = "https://api.openai.com/v1";

pub struct OpenAi {
    pub base_url: String,
    pub key: String,
}

impl OpenAi {
    fn get(&self, path: &str) -> PendingRequest {
        self.headed(client::get(format!("{}{path}", self.base_url)))
    }

    fn post(&self, path: &str, body: Value) -> PendingRequest {
        self.headed(client::post(format!("{}{path}", self.base_url))).json(body)
    }

    fn headed(&self, request: PendingRequest) -> PendingRequest {
        request.token(&self.key).header("OpenAI-Beta", "agents=v1")
    }

    /// The newest turn of the session that no subagent ran, reading pages until it is met.
    async fn root_turn(&self, session: &str) -> Result<Option<Value>, Trouble> {
        let mut after: Option<String> = None;

        for _ in 0..MAX_PAGES {
            let mut path = format!("/agents/sessions/{session}/turns?order=desc&limit=20");
            if let Some(after) = &after {
                path.push_str(&format!("&after={}", encode(after)));
            }
            let turns = call(self.get(&path)).await?.into_body(Kind::Plain)?;

            let root = turns["data"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|turn| turn["subagent_id"].is_null());
            if let Some(root) = root {
                return Ok(Some(root.clone()));
            }
            match next_after(&turns) {
                Some(next) => after = Some(next),
                None => break,
            }
        }

        Ok(None)
    }

    /// What the agent answered in a turn, apart from the commentary it gave while it worked.
    async fn written(&self, session: &str, turn: &str) -> Result<Vec<String>, Trouble> {
        let mut pieces = Vec::new();
        let mut after: Option<String> = None;

        for _ in 0..MAX_PAGES {
            let mut path = format!(
                "/agents/sessions/{session}/turns/{}/items?order=asc&limit=100",
                encode(turn)
            );
            if let Some(after) = &after {
                path.push_str(&format!("&after={}", encode(after)));
            }
            let items = call(self.get(&path)).await?.into_body(Kind::Plain)?;

            for item in items["data"].as_array().into_iter().flatten() {
                if item["type"] == "message" && item["role"] == "assistant" && item["phase"] != "commentary" {
                    pieces.push(
                        item["content"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|part| part["type"] == "output_text")
                            .filter_map(|part| part["text"].as_str())
                            .collect(),
                    );
                }
            }
            match next_after(&items) {
                Some(next) => after = Some(next),
                None => break,
            }
        }

        Ok(pieces)
    }

    async fn failed(
        &self,
        session: &str,
        turn: Option<&Value>,
        reason: Reason,
        cost_cents: Option<i32>,
    ) -> Result<Seen, Trouble> {
        Ok(Seen::Failed {
            reason,
            result: partial(&self.written_in(session, turn).await?),
            cost_cents,
        })
    }

    /// The text of a turn, when there is a turn.
    async fn written_in(&self, session: &str, turn: Option<&Value>) -> Result<Vec<String>, Trouble> {
        match turn.and_then(|turn| turn["id"].as_str()) {
            Some(turn) => self.written(session, turn).await,
            None => Ok(Vec::new()),
        }
    }
}

/// The cursor of the next page of a list, when there is one.
fn next_after(page: &Value) -> Option<String> {
    if page["has_more"] != true {
        return None;
    }
    let last = page["last_id"]
        .as_str()
        .or_else(|| page["data"].as_array()?.last()?["id"].as_str())?;

    Some(last.to_owned())
}

/// Why a failed turn failed, from the code the provider gives.
fn reason_of(code: &str) -> Reason {
    match code {
        "session_budget_exceeded" => Reason::Budget,
        "usage_limit_exceeded"
        | "project_spend_limit_exceeded"
        | "organization_spend_limit_exceeded"
        | "organization_usage_limit_exceeded"
        | "billing_not_active"
        | "credit_balance_exhausted" => Reason::NoCredit,
        "rate_limit_exceeded" => Reason::RateLimited,
        "authentication_error" => Reason::KeyRefused,
        "resource_not_found" => Reason::ModelGone,
        "cyber_policy" | "misalignment_policy_violation" => Reason::Declined,
        "flex_unavailable" | "server_overloaded" | "connection_failed" | "server_error" | "request_timeout"
        | "internal_error" => Reason::Unavailable,
        _ => Reason::Other,
    }
}

fn session_of(run: &Run) -> Result<&str, Trouble> {
    run.session_id.as_deref().ok_or(Trouble::No(Reason::Other))
}

impl Power for OpenAi {
    async fn find(&self, run: &Run) -> Result<Option<String>, Trouble> {
        let path = format!("/agents/sessions?limit=20&metadata[run_id]={}", run.id);
        let sessions = call(self.get(&path)).await?.into_body(Kind::Plain)?;

        // The filter is the provider's; the run id in the metadata is checked again here.
        let ours = sessions["data"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|session| session["metadata"]["run_id"] == run.id.to_string());

        ours.map(|session| safe_id(&session["id"])).transpose()
    }

    async fn prepare(&self, run: &Run) -> Result<String, Trouble> {
        let model = run.model.as_deref().ok_or(Trouble::No(Reason::Other))?;
        let session = self.post(
            "/agents/sessions",
            json!({
                "agent": { "model": model, "instructions": AGENT_INSTRUCTIONS, "tools": [{ "type": "web_search" }] },
                "environment": { "type": "openai_hosted" },
                "metadata": { "run_id": run.id.to_string() },
                "spend_control": { "limit": run.spend_limit_cents.unwrap_or(DEFAULT_SPEND_CENTS) },
                "stream": false,
            }),
        );

        safe_id(&call(session).await?.into_body(Kind::Model)?["id"])
    }

    async fn was_sent(&self, run: &Run) -> Result<bool, Trouble> {
        let path = format!("/agents/sessions/{}/turns?limit=1", session_of(run)?);
        let turns = call(self.get(&path)).await?.into_body(Kind::Plain)?;

        Ok(turns["data"].as_array().is_some_and(|turns| !turns.is_empty()))
    }

    async fn send(&self, run: &Run) -> Result<(), Trouble> {
        let work = work_of(run).await?;
        let events = json!({ "events": [{
            "type": "agent.session.input.message",
            "input": [{ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": work }] }],
        }] });
        let path = format!("/agents/sessions/{}/events", session_of(run)?);
        let request = self.post(&path, events).header("Idempotency-Key", run.id.to_string());
        call(request).await?.into_body(Kind::Plain)?;

        Ok(())
    }

    async fn look(&self, run: &Run) -> Result<Seen, Trouble> {
        let id = session_of(run)?;
        let session = call(self.get(&format!("/agents/sessions/{id}")))
            .await?
            .into_body(Kind::Plain)?;
        let cost_cents = session["spend_control"]["consumed"].as_i64().map(cents);
        let turn = self.root_turn(id).await?;
        let failed = |reason| self.failed(id, turn.as_ref(), reason, cost_cents);
        if session["status"] == "budget_reached" {
            return failed(Reason::Budget).await;
        }
        let Some(turn) = &turn else {
            // Idle before the first turn begins proves nothing.
            return if session["status"] == "failed" {
                failed(Reason::Other).await
            } else {
                Ok(Seen::Working)
            };
        };

        match turn["status"].as_str() {
            Some("queued" | "in_progress") => Ok(Seen::Working),
            Some("waiting") => Ok(Seen::Waiting),
            Some("completed") => Ok(Seen::Done {
                result: finished(&self.written_in(id, Some(turn)).await?),
                cost_cents,
            }),
            Some("failed") => failed(reason_of(turn["error"]["code"].as_str().unwrap_or_default())).await,
            Some("cancelled") if run.stop_requested => Ok(Seen::Stopped {
                result: partial(&self.written_in(id, Some(turn)).await?),
                cost_cents,
            }),
            Some("cancelled") => failed(Reason::EndedEarly).await,
            _ => Err(Trouble::Unknown),
        }
    }

    async fn stop(&self, run: &Run) -> Result<(), Trouble> {
        let path = format!("/agents/sessions/{}/events", session_of(run)?);
        call(self.post(&path, json!({ "events": [{ "type": "agent.session.input.cancel" }] })))
            .await?
            .into_body(Kind::Plain)?;

        Ok(())
    }
}
