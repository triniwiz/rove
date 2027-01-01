//! The Rust core as the app sees it.
//!
//! [`call`] answers at once and is for the data channels, on the app's main thread. [`request`]
//! does the slow work, sign-in and signalling, on a thread of its own. Both take
//! `{"method": ..., ...}` and give `{"ok": ...}` or `{"error": {"message": ..., "signedOut": ...}}`.
//! JSON keeps the glue for each platform down to passing two strings, and nothing here is big or
//! frequent enough for the parsing to matter: video and audio never come this way.

mod platform;
mod playstation;
mod service;
mod store;

use serde_json::{json, Value};

pub(crate) struct Failure {
    message: String,
    signed_out: bool,
    pin_wanted: bool,
    online_ended: bool,
}

impl Failure {
    fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), signed_out: false, pin_wanted: false, online_ended: false }
    }
}

impl From<rove_xbox::Error> for Failure {
    fn from(e: rove_xbox::Error) -> Self {
        Self { signed_out: matches!(e, rove_xbox::Error::SignedOut), ..Self::new(e.to_string()) }
    }
}

impl From<serde_json::Error> for Failure {
    fn from(e: serde_json::Error) -> Self {
        Self::new(format!("bad request: {e}"))
    }
}

pub fn call(request: &str) -> String {
    respond(|| service::call(serde_json::from_str(request)?))
}

pub fn request(request: String, done: impl FnOnce(String) + Send + 'static) {
    std::thread::spawn(move || done(respond(|| service::request(serde_json::from_str(&request)?))));
}

/// A panic must not unwind into the app, or leave it waiting for an answer.
fn respond(work: impl FnOnce() -> Result<Value, Failure>) -> String {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(Failure::new("internal error")));
    match result {
        Ok(value) => json!({ "ok": value }),
        Err(e) => json!({
            "error": {
                "message": e.message,
                "signedOut": e.signed_out,
                "pinWanted": e.pin_wanted,
                "onlineEnded": e.online_ended,
            }
        }),
    }
    .to_string()
}
