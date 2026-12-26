use std::str::FromStr;

use laravel::config::Section;
use serde::Serialize;

use crate::models::Plan;

/// How this installation is run. Chosen by whoever runs it and fixed for the life of the process (BR-ACC-01).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    Platform,
    #[default]
    SelfHost,
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "platform" => Ok(Self::Platform),
            "self-host" => Ok(Self::SelfHost),
            other => Err(format!("`{other}` is not a mode; use `platform` or `self-host`")),
        }
    }
}

/// Facedive's own settings, read from the environment at start-up. A bad value stops the server.
#[derive(Clone, Debug, Section)]
pub struct Facedive {
    #[env("FACEDIVE_MODE", required)]
    pub mode: Mode,

    /// Self-host only: let people sign up after the first one has.
    #[env("FACEDIVE_OPEN_SIGNUP", default = false)]
    pub open_signup: bool,
}

impl Facedive {
    /// The one answer to "are limits on for this person". Limits apply only on the platform, and only on Basic.
    /// Self-host never reads the plan.
    pub fn limits_on(&self, plan: Plan) -> bool {
        self.mode == Mode::Platform && plan == Plan::Basic
    }

    /// Plans, prices, credits and limits are shown to people only on the platform (BR-ACC-02).
    pub fn shows_plans(&self) -> bool {
        self.mode == Mode::Platform
    }
}
