//! A routine of the person's own Claude app, fired once (docs/architecture/runs.md, "Provider calls").

use serde_json::json;

use crate::models::Run;
use crate::runs::power::Trouble;
use crate::runs::powers::claude::VERSION;
use crate::runs::powers::http::{self, Kind, call};
use crate::runs::powers::work::work_of;

pub const BASE_URL: &str = "https://api.anthropic.com";

/// Where the page of a session may be, whatever the provider answers.
const PAGE_START: &str = "https://claude.ai/";

/// A routine of the person's own Claude app. It has no session to follow: it is fired, and what
/// became of it shows only there.
pub struct Routine {
    pub base_url: String,
    pub routine_id: String,
    pub token: String,
}

impl Routine {
    /// Fires the routine with the run's work and returns the address of the session it started. The address is `None`
    /// when the provider gave none, or one that is not a page of Claude: the routine did start, so that is no failure.
    pub async fn fire(&self, run: &Run) -> Result<Option<String>, Trouble> {
        let work = work_of(run).await?;
        let request = http::post(format!(
            "{}/v1/claude_code/routines/{}/fire",
            self.base_url, self.routine_id
        ))
        .token(&self.token)
        .header("anthropic-version", VERSION)
        .json(json!({ "text": work }));
        let answer = call(request).await?.into_body(Kind::Routine)?;

        Ok(answer["claude_code_session_url"]
            .as_str()
            .filter(|url| url.starts_with(PAGE_START))
            .map(str::to_owned))
    }
}
