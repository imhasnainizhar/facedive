//! Why a run failed or was stopped: the codes of docs/architecture/runs.md and the sentence a person reads for each.

use laravel::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Missed,
    Overlap,
    NoKey,
    NoRoutine,
    RoutineRefused,
    KeyRefused,
    NoCredit,
    RateLimited,
    Unavailable,
    ProviderTrouble,
    Declined,
    ModelGone,
    Budget,
    TimeLimit,
    UnknownStart,
    EndedEarly,
    StopUnconfirmed,
    NotPickedUp,
    AppFailed,
    NeedsPro,
    NoMoney,
    Other,
}

impl Reason {
    /// What happened and what to do about it.
    pub fn message(self) -> &'static str {
        match self {
            Self::Missed => "Facedive was not running at this time. Press Run again to start it now.",
            Self::Overlap => {
                "The earlier run of this plan was still going, so this one did not start. Run it again once the earlier one has ended."
            }
            Self::NoKey => "This run needs an AI key. Add one in Settings > AI models, then run it again.",
            Self::NoRoutine => {
                "The routine for this run was removed. Choose another one in the plan, or add it again in Settings > Agent runs."
            }
            Self::RoutineRefused => {
                "The Claude app refused to start this routine. Check there that it is switched on, then run it again."
            }
            Self::KeyRefused => {
                "The provider refused your key or token. Check a key in Settings > AI models and a routine's token in Settings > Agent runs, then run it again."
            }
            Self::NoCredit => {
                "Your provider account is out of credit. Add credit with the provider, then run it again."
            }
            Self::RateLimited => "The provider asked us to slow down. Run it again in a few minutes.",
            Self::Unavailable => {
                "The provider could not be reached or was too busy for 10 minutes. Run it again later."
            }
            Self::ProviderTrouble => "The provider ran into trouble and gave up on this run. Run it again later.",
            Self::Declined => "The model declined to do this work. Change the instructions and run it again.",
            Self::ModelGone => "The provider no longer offers this model. Choose another model in the plan.",
            Self::Budget => {
                "The run reached its spending limit and stopped. Raise the limit in the plan to let it go further."
            }
            Self::TimeLimit => "The run took longer than one hour and was stopped. Split the work into smaller runs.",
            Self::UnknownStart => {
                "We could not tell whether this run started, so it was not started again. It may be working and costing money, so look at the provider's page before you run it again."
            }
            Self::EndedEarly => "The provider ended the session before the work was done. Run it again.",
            Self::StopUnconfirmed => {
                "The provider did not confirm that this run stopped. It may still be working and costing money, so look at the provider's page."
            }
            Self::NotPickedUp => {
                "No app picked this run up within two hours of its time. Check in Settings > Connected apps that your app is connected, and in the app that its repeating task is on. Then run it again."
            }
            Self::AppFailed => {
                "Your app said that it could not do this work. Read what it sent back, then run it again."
            }
            Self::NeedsPro => "This run did not start because agent runs are part of Pro.",
            Self::NoMoney => {
                "This run did not start because its spending limit is more than the AI usage and credit that are left. Buy credits or lower the limit, then run it again."
            }
            Self::Other => "Something went wrong. Run it again.",
        }
    }

    /// `message` for a run on Facedive's keys, whose person cannot look at the provider's pages.
    pub fn message_on_facedives_keys(self) -> &'static str {
        match self {
            Self::UnknownStart => {
                "We could not tell whether this run started, so it was not started again. It may have used some of your AI usage. Run it again if you still need the work."
            }
            Self::StopUnconfirmed => {
                "The provider did not confirm that this run stopped. It may have kept working and used some of your AI usage."
            }
            _ => self.message(),
        }
    }
}
