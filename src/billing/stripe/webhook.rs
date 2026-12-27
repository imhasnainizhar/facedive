//! Stripe's calls to us: whether one is Stripe's own, and what it is about.

use hmac::{Hmac, KeyInit, Mac};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde_json::Value;
use sha2::Sha256;

use crate::config::facedive::Facedive;

/// How old a signed call may be, so that a recorded one is worth nothing later.
const SIGNATURE_SECONDS: i64 = 300;

/// A hint that something changed. What changed is read fresh from Stripe by `object_id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub kind: String,
    pub object_id: String,
}

/// The event in a webhook call, or `None` when payments are not set up or `signature` (the `Stripe-Signature` header)
/// does not vouch for `body`.
pub fn read_event(body: &[u8], signature: &str, now: Timestamp) -> laravel::Result<Option<Event>> {
    let config = laravel::config();
    let Some(payments) = config.section::<Facedive>().payments() else {
        return Ok(None);
    };
    if !vouches(payments.webhook_secret.as_str(), body, signature, now) {
        return Ok(None);
    }

    let event: Value = serde_json::from_slice(body).map_err(|_| laravel::abort(400))?;

    Ok(Some(event_of(&event).or_abort(400)?))
}

pub(super) fn event_of(event: &Value) -> Option<Event> {
    let text = |value: &Value| value.as_str().map(str::to_owned);

    Some(Event {
        id: text(&event["id"])?,
        kind: text(&event["type"])?,
        // Some kinds are about an object without an id. None of them is carried out.
        object_id: text(&event["data"]["object"]["id"]).unwrap_or_default(),
    })
}

/// The header is `t=<seconds>,v1=<hex>`, with several `v1` while the secret is being changed. As in Stripe's own
/// libraries, any `v1` will do and only an old time is refused.
fn vouches(secret: &str, body: &[u8], signature: &str, now: Timestamp) -> bool {
    let parts = || signature.split(',').filter_map(|part| part.trim().split_once('='));
    let Some((_, time)) = parts().find(|(name, _)| *name == "t") else {
        return false;
    };
    if !time
        .parse::<i64>()
        .is_ok_and(|sent| sent >= now.as_second() - SIGNATURE_SECONDS)
    {
        return false;
    }

    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any length");
    mac.update(time.as_bytes());
    mac.update(b".");
    mac.update(body);

    parts()
        .filter(|(name, _)| *name == "v1")
        .filter_map(|(_, hex)| from_hex(hex))
        .any(|given| mac.clone().verify_slice(&given).is_ok())
}

fn from_hex(hex: &str) -> Option<Vec<u8>> {
    hex.as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}
