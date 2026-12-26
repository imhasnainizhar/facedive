//! One turn from start to end. The runner is separate from the request: closing the page neither loses the answer
//! nor cuts a change in half (BH-AGT-19).

// Remove when the bodies below are built: until then their arguments are unused.
#![allow(unused_variables)]

use laravel::str::Uuid;

use crate::agent::not_built;
use crate::http::payloads::TurnPayload;
use crate::models::AiTurn;

/// Spawns the runner of a stored, running turn and returns at once. The turn is written after every step.
pub async fn start(turn: AiTurn) -> laravel::Result<()> {
    not_built("start")
}

/// Asks the runner of the turn to stop. What was written and changed stays. Also fine when it already ended.
pub async fn stop(turn_id: Uuid) -> laravel::Result<()> {
    not_built("stop")
}

/// Follows a turn: each call waits for a newer version of the whole turn, at most ten times a second, and answers
/// `None` after the one whose status is not running. A running turn whose `beat_at` is older than 60 seconds is closed
/// as failed with `interrupted` by whoever looks at it.
pub struct TurnWatch {
    turn_id: Uuid,
}

impl TurnWatch {
    pub fn turn_id(&self) -> Uuid {
        self.turn_id
    }

    pub async fn next(&mut self) -> laravel::Result<Option<TurnPayload>> {
        not_built("TurnWatch::next")
    }
}

pub async fn watch(turn_id: Uuid) -> laravel::Result<TurnWatch> {
    not_built("watch")
}
