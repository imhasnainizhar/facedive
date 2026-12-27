//! A provider of agent runs that lives in memory: it keeps the sessions and messages that reach it, and loses answers
//! or crashes us where a test says so.
#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use app::models::Run;
use app::runs::power::{Power, Seen, Trouble};
use laravel::prelude::*;
use laravel::task;

/// How the next `prepare`, `send` or `fire` goes. Without one it succeeds.
#[derive(Clone, Copy)]
pub enum Fate {
    /// Refused or put off: it does not reach the provider.
    Trouble(Trouble),
    /// It does not reach the provider, and we get no answer.
    LostOnTheWay,
    /// The provider does it, and we get no answer.
    AnswerLost,
    /// Our server dies just before the call leaves.
    CrashBefore,
    /// The provider does it, and our server dies before it hears so.
    CrashAfter,
}

#[derive(Default)]
pub struct Provider {
    pub fates: VecDeque<Fate>,
    /// The run id of each session, by session.
    pub sessions: Vec<String>,
    /// The session of each piece of work that arrived.
    pub work: Vec<String>,
    pub fired: usize,
    pub interrupts: usize,
    /// What `look` answers; an interrupt changes it to `after_interrupt`.
    pub seen: Option<Result<Seen, Trouble>>,
    pub after_interrupt: Option<Seen>,
    /// `find`, `was_sent` and `look` get no answer.
    pub silent: bool,
}

#[derive(Default)]
pub struct FakePower(Mutex<Provider>);

impl FakePower {
    pub fn now(&self) -> MutexGuard<'_, Provider> {
        self.0.lock().expect("no test panics while holding the provider")
    }

    pub fn next(&self, fate: Fate) {
        self.now().fates.push_back(fate);
    }

    pub fn sees(&self, seen: Seen) {
        self.now().seen = Some(Ok(seen));
    }

    pub async fn fire(&self, _run: &Run) -> Result<Option<String>, Trouble> {
        self.carry_out(|provider| {
            provider.fired += 1;
            Some("https://claude.ai/code/session_1".to_owned())
        })
        .await
    }

    async fn carry_out<T: Send>(&self, act: impl FnOnce(&mut Provider) -> T + Send) -> Result<T, Trouble> {
        // Time for another driver to get between two calls.
        task::sleep(2.milliseconds()).await;

        let fate = self.now().fates.pop_front();
        match fate {
            None => Ok(act(&mut self.now())),
            Some(Fate::Trouble(trouble)) => Err(trouble),
            Some(Fate::LostOnTheWay) => Err(Trouble::Unknown),
            Some(Fate::AnswerLost) => {
                act(&mut self.now());
                Err(Trouble::Unknown)
            }
            Some(Fate::CrashBefore) => std::future::pending().await,
            Some(Fate::CrashAfter) => {
                act(&mut self.now());
                std::future::pending().await
            }
        }
    }

    fn answer<T>(&self, tell: impl FnOnce(&Provider) -> T) -> Result<T, Trouble> {
        let provider = self.now();

        if provider.silent {
            Err(Trouble::Later)
        } else {
            Ok(tell(&provider))
        }
    }
}

impl Power for FakePower {
    async fn find(&self, run: &Run) -> Result<Option<String>, Trouble> {
        let id = run.id.to_string();

        self.answer(|provider| {
            let place = provider.sessions.iter().position(|run_id| *run_id == id);
            place.map(|place| format!("session_{place}"))
        })
    }

    async fn prepare(&self, run: &Run) -> Result<String, Trouble> {
        self.carry_out(|provider| {
            provider.sessions.push(run.id.to_string());
            format!("session_{}", provider.sessions.len() - 1)
        })
        .await
    }

    async fn was_sent(&self, run: &Run) -> Result<bool, Trouble> {
        self.answer(|provider| {
            provider
                .work
                .iter()
                .any(|session| Some(session) == run.session_id.as_ref())
        })
    }

    async fn send(&self, run: &Run) -> Result<(), Trouble> {
        let session = run.session_id.clone().expect("work is sent to a session");

        self.carry_out(|provider| provider.work.push(session)).await
    }

    async fn look(&self, _run: &Run) -> Result<Seen, Trouble> {
        self.answer(|provider| provider.seen.clone().unwrap_or(Ok(Seen::Working)))?
    }

    async fn stop(&self, _run: &Run) -> Result<(), Trouble> {
        let mut provider = self.now();

        provider.interrupts += 1;
        if let Some(seen) = provider.after_interrupt.clone() {
            provider.seen = Some(Ok(seen));
        }

        Ok(())
    }
}
