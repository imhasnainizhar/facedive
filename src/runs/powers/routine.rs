use crate::models::Run;
use crate::runs::power::Trouble;

pub const BASE_URL: &str = "https://api.anthropic.com";

/// A routine of the person's own Claude app. It has no session to follow: it is fired once, and never again.
pub struct Routine {
    pub base_url: String,
    pub routine_id: String,
    pub token: String,
}

impl Routine {
    /// Fires the routine with the run's work and returns the address of the session it started.
    pub async fn fire(&self, run: &Run) -> Result<String, Trouble> {
        let _ = (self, run);
        Err(Trouble::Unknown)
    }
}
