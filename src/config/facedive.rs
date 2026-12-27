use std::str::FromStr;

use laravel::config::{Env, Section};
use laravel::http::MiddlewareConfig;
use serde::Serialize;

use crate::models::Plan;

/// The product's name wherever the server writes it. The pages have their own copy.
pub const BRAND: &str = "Facedive";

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

/// The reverse proxies whose forwarded address and scheme are believed: addresses or networks, comma-separated.
#[derive(Clone, Debug, Default)]
pub struct TrustedProxies(Vec<String>);

impl TrustedProxies {
    pub fn trust_in(&self, middleware: &mut MiddlewareConfig) {
        // An empty list would switch off the framework's own choice on Laravel Cloud.
        if !self.0.is_empty() {
            middleware.trust_proxies(&self.0);
        }
    }
}

impl FromStr for TrustedProxies {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let proxies: Vec<String> = value
            .split(',')
            .map(str::trim)
            .filter(|proxy| !proxy.is_empty())
            .map(str::to_owned)
            .collect();

        MiddlewareConfig::default()
            .try_trust_proxies(&proxies)
            .map_err(|invalid| invalid.to_string())?;

        Ok(Self(proxies))
    }
}

/// An http or https address that whoever runs the installation sets: of their own OpenAI-compatible server (BR-AGT-31)
/// or of a stand-in server. People cannot enter an address themselves, so nobody can use Facedive to reach machines
/// inside that network.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalUrl(String);

impl LocalUrl {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for LocalUrl {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let host = value
            .strip_prefix("http://")
            .or_else(|| value.strip_prefix("https://"))
            .ok_or("it must be an http or https address, such as `http://localhost:11434/v1`")?;

        if host.is_empty() || host.starts_with('/') || value.chars().any(char::is_whitespace) {
            return Err("it must be an http or https address with a host, such as `http://localhost:11434/v1`".into());
        }

        Ok(Self(value.trim_end_matches('/').to_owned()))
    }
}

/// Never parses: reading `FACEDIVE_RUNS_STAND_IN_URL`, `FACEDIVE_GOOGLE_STAND_IN_URL` or `FACEDIVE_SLACK_STAND_IN_URL`
/// as this records a start-up problem naming the variable.
pub(super) struct OnlyWhenLocal;

impl FromStr for OnlyWhenLocal {
    type Err = &'static str;

    fn from_str(_: &str) -> Result<Self, Self::Err> {
        Err("it would send real keys to another server, so leave it empty unless APP_ENV=local")
    }
}

/// Never parses: reading `FACEDIVE_LOCAL_AI_URL` as this records a start-up problem naming the variable.
struct NotOnThePlatform;

impl FromStr for NotOnThePlatform {
    type Err = &'static str;

    fn from_str(_: &str) -> Result<Self, Self::Err> {
        Err("the platform has no local model server, so leave it empty")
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

    /// Unset behind a proxy, everyone shares one sign-in limit and links start with `http://`.
    #[env("FACEDIVE_TRUSTED_PROXIES")]
    pub trusted_proxies: TrustedProxies,

    /// Self-host only: a local model server offered to everyone on the installation as provider `local`.
    #[env("FACEDIVE_LOCAL_AI_URL")]
    pub local_ai_url: Option<LocalUrl>,

    /// Local checks only: all three powers of agent runs go to this stand-in server (docs/architecture/runs.md).
    #[env("FACEDIVE_RUNS_STAND_IN_URL")]
    pub runs_stand_in_url: Option<LocalUrl>,
}

impl Facedive {
    /// The one answer to "are limits on for this person". Limits apply only on the platform, and only on Basic.
    /// Self-host never reads the plan.
    pub fn limits_on(&self, plan: Plan) -> bool {
        self.mode == Mode::Platform && plan == Plan::Basic
    }

    /// The agent is shown, and its routes answer, only in self-host until plans and the AI allowance exist (BR-AGT-34).
    pub fn agent_on(&self) -> bool {
        self.mode == Mode::SelfHost
    }

    /// The connector, its sign-in and its settings exist only in self-host until plans exist; on the platform every
    /// address answers 404 (BR-CON-01).
    pub fn connector_on(&self) -> bool {
        self.mode == Mode::SelfHost
    }

    /// Settings that depend on two variables, which the section's own fields cannot check one by one.
    pub fn check_env(env: &Env) {
        if env.get::<String>("FACEDIVE_MODE").as_deref() == Some("platform") {
            env.get::<NotOnThePlatform>("FACEDIVE_LOCAL_AI_URL");
        }
        if env.get::<String>("APP_ENV").as_deref() != Some("local") {
            env.get::<OnlyWhenLocal>("FACEDIVE_RUNS_STAND_IN_URL");
        }
    }

    /// The local model server, if the installation has one.
    pub fn local_url(&self) -> Option<&str> {
        self.local_ai_url.as_ref().map(LocalUrl::as_str)
    }

    /// The stand-in server that stands for every provider of agent runs, if this is a local installation that has one.
    pub fn runs_stand_in(&self) -> Option<&str> {
        self.runs_stand_in_url.as_ref().map(LocalUrl::as_str)
    }

    /// Plans, prices, credits and limits are shown to people only on the platform (BR-ACC-02).
    pub fn shows_plans(&self) -> bool {
        self.mode == Mode::Platform
    }
}
