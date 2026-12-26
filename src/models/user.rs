use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::config::facedive::Facedive;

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
    Blue,
    Red,
    Orange,
    Green,
    Purple,
    Pink,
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
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl User {
    /// Whether limits (the monthly task cap, no AI) apply to this person. Ask this, never read `plan` directly.
    pub fn limits_on(&self) -> bool {
        laravel::config().section::<Facedive>().limits_on(self.plan)
    }

    pub async fn find_by_email(email: &str) -> laravel::Result<Option<User>> {
        User::query().filter(User::email.eq(email.to_lowercase())).first().await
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
