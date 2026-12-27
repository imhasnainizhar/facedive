//! What powers a run: the trait every provider's adapter implements, what an adapter answers, and the choice of
//! adapter for a run. Only `powers/` talks to a provider.

use crate::agent::providers;
use crate::config::facedive::Facedive;
use crate::models::{ClaudeRoutine, PowerKind, Provider, Run};
use crate::runs::powers::claude::{self, Claude};
use crate::runs::powers::openai::{self, OpenAi};
use crate::runs::powers::routine::{self, Routine};
use crate::runs::reason::Reason;

/// What went wrong with a call, as far as we can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Refused, with the reason. It ends a run whose work was not sent; it says nothing about one that was.
    No(Reason),
    /// Certainly not done: try again later.
    Later,
    /// Cannot tell whether it was done.
    Unknown,
}

/// Our own database failed, not the provider: reported here, because the run only hears "try again later".
pub fn later(error: laravel::Error) -> Trouble {
    laravel::report(error);

    Trouble::Later
}

/// What a session looks like now. `cost_cents` is absent when the provider has not said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    Working,
    Waiting,
    Done {
        result: String,
        cost_cents: Option<i32>,
    },
    Failed {
        reason: Reason,
        result: Option<String>,
        cost_cents: Option<i32>,
    },
    Stopped {
        result: Option<String>,
        cost_cents: Option<i32>,
    },
}

/// The futures are `Send`, so the driver can run a step in a background task.
pub trait Power {
    /// A session made earlier for this run, found by our run id in its metadata.
    fn find(&self, run: &Run) -> impl Future<Output = Result<Option<String>, Trouble>> + Send;
    /// Makes an empty session. Does no work and costs nothing.
    fn prepare(&self, run: &Run) -> impl Future<Output = Result<String, Trouble>> + Send;
    /// Whether the work reached the session.
    fn was_sent(&self, run: &Run) -> impl Future<Output = Result<bool, Trouble>> + Send;
    fn send(&self, run: &Run) -> impl Future<Output = Result<(), Trouble>> + Send;
    fn look(&self, run: &Run) -> impl Future<Output = Result<Seen, Trouble>> + Send;
    fn stop(&self, run: &Run) -> impl Future<Output = Result<(), Trouble>> + Send;
}

/// The provider that follows a run through a session.
pub enum Session {
    Claude(Claude),
    OpenAi(OpenAi),
}

/// How a run is carried out: a session that is followed, a routine that is fired once and not followed, or the
/// person's own app, which comes for the work itself, so there is nobody to call.
pub enum Way {
    Session(Session),
    Routine(Routine),
    OwnApp,
}

impl Power for Session {
    async fn find(&self, run: &Run) -> Result<Option<String>, Trouble> {
        match self {
            Self::Claude(power) => power.find(run).await,
            Self::OpenAi(power) => power.find(run).await,
        }
    }

    async fn prepare(&self, run: &Run) -> Result<String, Trouble> {
        match self {
            Self::Claude(power) => power.prepare(run).await,
            Self::OpenAi(power) => power.prepare(run).await,
        }
    }

    async fn was_sent(&self, run: &Run) -> Result<bool, Trouble> {
        match self {
            Self::Claude(power) => power.was_sent(run).await,
            Self::OpenAi(power) => power.was_sent(run).await,
        }
    }

    async fn send(&self, run: &Run) -> Result<(), Trouble> {
        match self {
            Self::Claude(power) => power.send(run).await,
            Self::OpenAi(power) => power.send(run).await,
        }
    }

    async fn look(&self, run: &Run) -> Result<Seen, Trouble> {
        match self {
            Self::Claude(power) => power.look(run).await,
            Self::OpenAi(power) => power.look(run).await,
        }
    }

    async fn stop(&self, run: &Run) -> Result<(), Trouble> {
        match self {
            Self::Claude(power) => power.stop(run).await,
            Self::OpenAi(power) => power.stop(run).await,
        }
    }
}

impl Session {
    fn claude(key: String) -> Self {
        Self::Claude(Claude {
            base_url: base_url(claude::BASE_URL),
            key,
        })
    }

    fn openai(key: String) -> Self {
        Self::OpenAi(OpenAi {
            base_url: base_url(openai::BASE_URL),
            key,
        })
    }
}

/// Whether `key` can see the session of `run`, so that the run can still be followed and stopped with it (BR-RUN-32).
/// `Err` when the provider gave no usable answer.
pub async fn sees_session(run: &Run, key: &str) -> Result<bool, Trouble> {
    let session = match run.power {
        PowerKind::Claude => Session::claude(key.to_owned()),
        PowerKind::Openai => Session::openai(key.to_owned()),
        // A routine has its own token and is not followed; work in the person's own app has no session.
        PowerKind::ClaudeApp | PowerKind::OwnApp => return Ok(false),
    };

    match session.was_sent(run).await {
        Ok(_) => Ok(true),
        Err(Trouble::No(_)) => Ok(false),
        Err(trouble) => Err(trouble),
    }
}

/// The adapter for a run, built from the key it uses or the person's routine. `No(NoKey)` or `No(NoRoutine)` when it is missing.
pub async fn choose(run: &Run) -> Result<Way, Trouble> {
    match run.power {
        PowerKind::Claude => Ok(Way::Session(Session::claude(key_of(run, Provider::Anthropic).await?))),
        PowerKind::Openai => Ok(Way::Session(Session::openai(key_of(run, Provider::Openai).await?))),
        PowerKind::ClaudeApp => {
            let routine = match run.routine_id {
                Some(id) => ClaudeRoutine::owned(run.user_id, id).await.map_err(later)?,
                None => None,
            };
            let routine = routine.ok_or(Trouble::No(Reason::NoRoutine))?;

            Ok(Way::Routine(Routine {
                base_url: base_url(routine::BASE_URL),
                routine_id: routine.routine_id.clone(),
                token: routine.token.as_str().to_owned(),
            }))
        }
        PowerKind::OwnApp => Ok(Way::OwnApp),
    }
}

/// Whether this installation still lets a run use this model. A run in the person's own app has none to choose.
pub fn offers(power: PowerKind, model: &str) -> bool {
    power
        .provider()
        .is_none_or(|provider| providers::offers(provider, model))
}

async fn key_of(run: &Run, provider: Provider) -> Result<String, Trouble> {
    providers::key_for(run.user_id, provider)
        .await
        .map_err(later)?
        .ok_or(Trouble::No(Reason::NoKey))
}

/// The address of a provider: `real`, or the stand-in server when this installation has one (local checks only).
pub fn base_url(real: &str) -> String {
    laravel::config()
        .section::<Facedive>()
        .runs_stand_in()
        .unwrap_or(real)
        .to_owned()
}
