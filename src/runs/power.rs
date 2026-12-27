//! What powers a run: the trait every provider's adapter implements, what an adapter answers, and the choice of
//! adapter for a run. HTTP to a provider is in `powers/`, nothing else.

use crate::config::facedive::Facedive;
use crate::models::Run;
use crate::runs::powers::claude::Claude;
use crate::runs::powers::openai::OpenAi;
use crate::runs::powers::routine::Routine;
use crate::runs::reason::Reason;

/// What went wrong with a call, as far as we can tell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Refused for good: the run fails with this reason.
    No(Reason),
    /// Certainly not done: try again later.
    Later,
    /// Cannot tell whether it was done.
    Unknown,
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

/// How a run is carried out: a session that is followed, or a routine that is fired once and not followed.
pub enum Way {
    Session(Session),
    Routine(Routine),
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

/// The adapter for a run, built from the person's key or routine. `No(NoKey)` or `No(NoRoutine)` when it is missing.
pub async fn choose(run: &Run) -> Result<Way, Trouble> {
    let _ = run;
    Err(Trouble::Unknown)
}

/// The address of a provider: `real`, or the stand-in server when this installation has one (local checks only).
pub fn base_url(real: &str) -> String {
    laravel::config()
        .section::<Facedive>()
        .runs_stand_in()
        .unwrap_or(real)
        .to_owned()
}
