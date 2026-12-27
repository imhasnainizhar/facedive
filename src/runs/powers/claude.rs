use crate::models::Run;
use crate::runs::power::{Power, Seen, Trouble};

pub const BASE_URL: &str = "https://api.anthropic.com";

pub struct Claude {
    pub base_url: String,
    pub key: String,
}

impl Power for Claude {
    async fn find(&self, run: &Run) -> Result<Option<String>, Trouble> {
        let _ = (self, run);
        Err(Trouble::Unknown)
    }

    async fn prepare(&self, run: &Run) -> Result<String, Trouble> {
        let _ = (self, run);
        Err(Trouble::Unknown)
    }

    async fn was_sent(&self, run: &Run) -> Result<bool, Trouble> {
        let _ = (self, run);
        Err(Trouble::Unknown)
    }

    async fn send(&self, run: &Run) -> Result<(), Trouble> {
        let _ = (self, run);
        Err(Trouble::Unknown)
    }

    async fn look(&self, run: &Run) -> Result<Seen, Trouble> {
        let _ = (self, run);
        Err(Trouble::Unknown)
    }

    async fn stop(&self, run: &Run) -> Result<(), Trouble> {
        let _ = (self, run);
        Err(Trouble::Unknown)
    }
}
