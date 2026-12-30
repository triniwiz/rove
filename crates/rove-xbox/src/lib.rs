//! Xbox remote play.
//!
//! 1. [`auth`]: sign in to a Microsoft account with a device code, and trade that for a token the
//!    streaming service accepts.
//! 2. [`api`]: list the account's consoles, start a session, exchange SDP and ICE candidates.
//!    [`games`] lists what a console has installed, and starts it. [`friends`] lists the account's friends.
//! 3. [`signalling`]: get a session on a console and exchange WebRTC descriptions with it.
//! 4. [`Conversation`]: talk to the console over the data channels.
//!
//! The last two work with any WebRTC library, such as the one in the app. [`stream`] puts them
//! together with a built-in one.
//!
//! Everything here blocks, so call it from a background thread.

pub mod api;
pub mod auth;
mod channels;
mod conversation;
mod error;
pub mod friends;
pub mod games;
mod http;
mod input;
mod net;
mod rtc;
mod sdp;
pub mod signalling;
pub mod stream;
mod util;

pub use conversation::{Conversation, Outgoing, Payload, CHANNELS};
pub use error::Error;
pub type Result<T> = std::result::Result<T, Error>;
