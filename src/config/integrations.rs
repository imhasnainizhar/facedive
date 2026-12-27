//! The Google and Slack apps of whoever runs the installation. A group of settings is complete or empty; without one,
//! its connection is not offered.

use std::convert::Infallible;
use std::fmt;
use std::str::FromStr;

use laravel::config::{Env, Section};

use super::facedive::{LocalAiUrl, OnlyWhenLocal};

const GOOGLE: [&str; 2] = ["GOOGLE_CLIENT_ID", "GOOGLE_CLIENT_SECRET"];
const DRIVE: [&str; 2] = ["GOOGLE_PICKER_KEY", "GOOGLE_PROJECT_NUMBER"];
const SLACK: [&str; 3] = ["SLACK_CLIENT_ID", "SLACK_CLIENT_SECRET", "SLACK_SIGNING_SECRET"];

/// A setting that `Debug` never shows.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

impl FromStr for Secret {
    type Err = Infallible;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Ok(Self(value.to_owned()))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GoogleApp<'a> {
    pub client_id: &'a str,
    pub client_secret: &'a Secret,
}

/// What Google's picker needs in the browser; none of it is secret.
#[derive(Clone, Copy, Debug)]
pub struct DriveApp<'a> {
    pub picker_key: &'a str,
    pub project_number: &'a str,
    pub client_id: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct SlackApp<'a> {
    pub client_id: &'a str,
    pub client_secret: &'a Secret,
    pub signing_secret: &'a Secret,
}

#[derive(Clone, Debug, Section)]
pub struct Integrations {
    #[env("GOOGLE_CLIENT_ID")]
    pub google_client_id: Option<String>,
    #[env("GOOGLE_CLIENT_SECRET")]
    pub google_client_secret: Option<Secret>,
    #[env("GOOGLE_PICKER_KEY")]
    pub google_picker_key: Option<String>,
    #[env("GOOGLE_PROJECT_NUMBER")]
    pub google_project_number: Option<String>,
    #[env("SLACK_CLIENT_ID")]
    pub slack_client_id: Option<String>,
    #[env("SLACK_CLIENT_SECRET")]
    pub slack_client_secret: Option<Secret>,
    #[env("SLACK_SIGNING_SECRET")]
    pub slack_signing_secret: Option<Secret>,

    /// Local checks only: every call to Google goes to this stand-in server.
    #[env("FACEDIVE_GOOGLE_STAND_IN_URL")]
    pub google_stand_in_url: Option<LocalAiUrl>,
    /// Local checks only: every call to Slack goes to this stand-in server.
    #[env("FACEDIVE_SLACK_STAND_IN_URL")]
    pub slack_stand_in_url: Option<LocalAiUrl>,
}

impl Integrations {
    pub fn google(&self) -> Option<GoogleApp<'_>> {
        Some(GoogleApp {
            client_id: self.google_client_id.as_deref()?,
            client_secret: self.google_client_secret.as_ref()?,
        })
    }

    pub fn drive(&self) -> Option<DriveApp<'_>> {
        Some(DriveApp {
            picker_key: self.google_picker_key.as_deref()?,
            project_number: self.google_project_number.as_deref()?,
            client_id: self.google()?.client_id,
        })
    }

    pub fn slack(&self) -> Option<SlackApp<'_>> {
        Some(SlackApp {
            client_id: self.slack_client_id.as_deref()?,
            client_secret: self.slack_client_secret.as_ref()?,
            signing_secret: self.slack_signing_secret.as_ref()?,
        })
    }

    pub fn google_stand_in(&self) -> Option<&str> {
        self.google_stand_in_url.as_ref().map(LocalAiUrl::as_str)
    }

    pub fn slack_stand_in(&self) -> Option<&str> {
        self.slack_stand_in_url.as_ref().map(LocalAiUrl::as_str)
    }

    /// Half a group stops the server, naming what is missing. So does a stand-in server outside a local installation.
    pub fn check_env(env: &Env) {
        let any = |group: &[&str]| group.iter().any(|name| env.get::<String>(name).is_some());
        let require = |group: &[&str]| {
            for name in group {
                env.require::<String>(name);
            }
        };

        if any(&GOOGLE) {
            require(&GOOGLE);
        }
        if any(&DRIVE) {
            require(&GOOGLE);
            require(&DRIVE);
        }
        if any(&SLACK) {
            require(&SLACK);
        }
        if env.get::<String>("APP_ENV").as_deref() != Some("local") {
            env.get::<OnlyWhenLocal>("FACEDIVE_GOOGLE_STAND_IN_URL");
            env.get::<OnlyWhenLocal>("FACEDIVE_SLACK_STAND_IN_URL");
        }
    }
}
