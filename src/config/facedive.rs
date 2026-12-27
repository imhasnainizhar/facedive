use std::convert::Infallible;
use std::fmt;
use std::str::FromStr;

use laravel::config::{Env, Section};
use laravel::http::MiddlewareConfig;
use serde::Serialize;

use crate::models::{Plan, Provider};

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

/// Never parses: reading a stand-in server's variable (runs, Stripe, Google or Slack) as this records a start-up
/// problem naming the variable.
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

/// A key that never shows in debug output.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl FromStr for Secret {
    type Err = Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self(value.to_owned()))
    }
}

/// What it takes to be paid through Stripe (docs/architecture/billing.md, "Configuration").
#[derive(Clone, Copy, Debug)]
pub struct Payments<'a> {
    pub base_url: &'a str,
    pub secret_key: &'a Secret,
    pub webhook_secret: &'a Secret,
    pub pro_price: &'a str,
}

const STRIPE_GROUP: [&str; 3] = ["STRIPE_SECRET_KEY", "STRIPE_WEBHOOK_SECRET", "STRIPE_PRO_PRICE"];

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

    /// Platform only, as the next two: Facedive's own keys, which every person's AI work uses there. A provider without
    /// one is not offered.
    #[env("FACEDIVE_ANTHROPIC_KEY")]
    pub anthropic_key: Option<Secret>,

    #[env("FACEDIVE_OPENAI_KEY")]
    pub openai_key: Option<Secret>,

    #[env("FACEDIVE_GOOGLE_KEY")]
    pub google_key: Option<Secret>,

    /// Platform only, as the next two: all of them or none.
    #[env("STRIPE_SECRET_KEY")]
    pub stripe_secret_key: Option<Secret>,

    #[env("STRIPE_WEBHOOK_SECRET")]
    pub stripe_webhook_secret: Option<Secret>,

    /// Stripe's id of the monthly 30 dollar price.
    #[env("STRIPE_PRO_PRICE")]
    pub stripe_pro_price: Option<String>,

    /// Local checks only: a stand-in server that answers for Stripe.
    #[env("FACEDIVE_STRIPE_STAND_IN_URL")]
    pub stripe_stand_in_url: Option<LocalUrl>,
}

impl Facedive {
    /// The one answer to "are limits on for this person". Limits apply only on the platform, and only on Basic.
    /// Self-host never reads the plan.
    pub fn limits_on(&self, plan: Plan) -> bool {
        self.mode == Mode::Platform && plan == Plan::Basic
    }

    /// On the platform the AI works with Facedive's keys and each use is charged through the wallet (BR-PLN-11). In
    /// self-host people bring their own keys, and nothing is charged.
    pub fn pays_for_ai(&self) -> bool {
        self.mode == Mode::Platform
    }

    /// Facedive's own key for `provider`. `None` in self-host, whatever the environment says.
    pub fn ai_key(&self, provider: Provider) -> Option<&str> {
        if !self.pays_for_ai() {
            return None;
        }

        match provider {
            Provider::Anthropic => self.anthropic_key.as_ref(),
            Provider::Openai => self.openai_key.as_ref(),
            Provider::Google => self.google_key.as_ref(),
            Provider::Local => None,
        }
        .map(Secret::as_str)
    }

    /// Settings that depend on two variables, which the section's own fields cannot check one by one.
    pub fn check_env(env: &Env) {
        if env.get::<String>("FACEDIVE_MODE").as_deref() == Some("platform") {
            env.get::<NotOnThePlatform>("FACEDIVE_LOCAL_AI_URL");

            let (set, missing): (Vec<_>, Vec<_>) = STRIPE_GROUP
                .into_iter()
                .partition(|name| env.get::<String>(name).is_some());
            if !set.is_empty() {
                for name in missing {
                    env.require::<String>(name);
                }
            }
        }
        if env.get::<String>("APP_ENV").as_deref() != Some("local") {
            env.get::<OnlyWhenLocal>("FACEDIVE_RUNS_STAND_IN_URL");
            env.get::<OnlyWhenLocal>("FACEDIVE_STRIPE_STAND_IN_URL");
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

    /// `None` in self-host, and on a platform that cannot be paid yet.
    pub fn payments(&self) -> Option<Payments<'_>> {
        if self.mode != Mode::Platform {
            return None;
        }

        Some(Payments {
            base_url: self
                .stripe_stand_in_url
                .as_ref()
                .map_or("https://api.stripe.com", LocalUrl::as_str),
            secret_key: self.stripe_secret_key.as_ref()?,
            webhook_secret: self.stripe_webhook_secret.as_ref()?,
            pro_price: self.stripe_pro_price.as_deref()?,
        })
    }

    /// Plans, prices, credits and limits are shown to people only on the platform (BR-ACC-02).
    pub fn shows_plans(&self) -> bool {
        self.mode == Mode::Platform
    }
}
