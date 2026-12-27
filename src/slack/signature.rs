use hmac::{Hmac, KeyInit, Mac};
use laravel::prelude::*;
use laravel::time::Timestamp;
use sha2::Sha256;

use crate::config::integrations::Integrations;

const MAX_AGE_SECONDS: u64 = 5 * 60;

/// The raw body of a request Slack signed, its time within five minutes of now, or a 401. Read nothing else of the
/// request: the signature covers only the body and its time.
pub fn trusted_body(request: &Request) -> laravel::Result<&[u8]> {
    checked(request).or_abort(401)
}

fn checked(request: &Request) -> Option<&[u8]> {
    let config = laravel::config();
    let app = config.section::<Integrations>().slack()?;
    let body = request.content()?;
    let sent_at = request.header("x-slack-request-timestamp")?;
    let signature = request.header("x-slack-signature")?;

    is_signed(
        app.signing_secret.as_str(),
        sent_at,
        signature,
        body,
        laravel::now().timestamp(),
    )
    .then_some(&body[..])
}

fn is_signed(secret: &str, sent_at: &str, signature: &str, body: &[u8], now: Timestamp) -> bool {
    let fresh = sent_at
        .parse::<i64>()
        .is_ok_and(|sent_at| now.as_second().abs_diff(sent_at) <= MAX_AGE_SECONDS);
    let Some(signature) = signature.strip_prefix("v0=").and_then(|hex| hex::decode(hex).ok()) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(format!("v0:{sent_at}:").as_bytes());
    mac.update(body);

    // `verify_slice` compares in constant time.
    fresh && mac.verify_slice(&signature).is_ok()
}
