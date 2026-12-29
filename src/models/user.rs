use laravel::auth::{Authenticatable, RememberToken};
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;
use serde::{Deserialize, Serialize};

use crate::config::facedive::Facedive;
use crate::models::Provider;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Plan {
    #[default]
    Basic,
    Pro,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
    White,
    Blue,
    Red,
    Orange,
    Green,
    Purple,
    Pink,
}

/// What a person may be allowed to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Agent,
    Runs,
    Memory,
    Apps,
}

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub timezone: String,
    #[default]
    pub plan: Plan,
    #[default]
    pub accent: Accent,
    /// The default model of the agent (AGT-25): all three are set, or none.
    pub ai_provider: Option<Provider>,
    pub ai_model: Option<String>,
    pub ai_model_name: Option<String>,
    #[default]
    pub learns: bool,
    /// What was learned travels with their messages (BR-MEM-14).
    #[default]
    pub uses_memory: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl User {
    /// Whether limits (the monthly task cap, no AI) apply to this person. Ask this, never read `plan` directly.
    pub fn limits_on(&self) -> bool {
        laravel::config().section::<Facedive>().limits_on(self.plan)
    }

    /// Whether this person may use `feature` now: everyone in self-host, and Pro on the platform (BR-PLN-07). Ask again
    /// when work that was queued or planned starts.
    pub fn can(&self, feature: Feature) -> bool {
        match feature {
            Feature::Agent | Feature::Runs | Feature::Memory | Feature::Apps => !self.limits_on(),
        }
    }

    pub async fn find_by_email(email: &str) -> laravel::Result<Option<User>> {
        User::query().filter(User::email.eq(email.to_lowercase())).first().await
    }

    /// Locks the person's row until the transaction ends. `NO KEY`, because `lock_for_update` would also stop inserts that
    /// name the person: whoever holds a row this transaction needs next, and inserts, would wait for it the other way
    /// round.
    pub async fn hold(id: Uuid) -> laravel::Result<()> {
        db::query!("SELECT id FROM users WHERE id = {id} FOR NO KEY UPDATE")
            .select()
            .await
            .map(drop)
    }

    /// The IANA time zone called `name`, spelled as the database spells it, or `None` when there is no such zone.
    pub fn known_timezone(name: &str) -> Option<String> {
        TimeZone::get(name).ok()?.iana_name().map(str::to_owned)
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        Address::new(&user.email).with_name(&user.name)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            password: "password",
            timezone: "UTC",
        })
    }
}
