//! A complete stream over the built-in WebRTC connection.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use rove_core::{EndReason, EventSink, GamepadState, Session, SessionState, StreamEvent};
use str0m::Candidate;

use crate::api::Client;
use crate::rtc::{Command, Connection};
use crate::signalling::{Signalling, StopFlag, StreamConfig, TransferToken};
use crate::{Error, Result};

pub struct XboxSession {
    commands: Sender<Command>,
    stop: Arc<StopFlag>,
}

impl XboxSession {
    /// Starts streaming in the background. Progress, media and errors all go to `sink`.
    pub fn start(
        client: Client,
        console_id: String,
        config: StreamConfig,
        transfer_token: TransferToken,
        mut sink: impl EventSink,
    ) -> Result<Self> {
        let (commands, receiver) = channel();
        let stop = Arc::new(StopFlag::default());
        let session = Self { commands: commands.clone(), stop: stop.clone() };
        std::thread::Builder::new().name("rove-xbox".into()).spawn(move || {
            let result =
                run(&client, &console_id, config, transfer_token, receiver, commands, &stop, &mut sink);
            stop.set();
            sink.on_event(StreamEvent::Ended(match result {
                Ok(reason) => reason,
                Err(Error::Stopped) => EndReason::Stopped,
                Err(e) => EndReason::Failed(e.to_string()),
            }));
        })?;
        Ok(session)
    }
}

impl Session for XboxSession {
    fn send_gamepad(&self, state: GamepadState) {
        self.commands.send(Command::Gamepad(state)).ok();
    }

    fn request_keyframe(&self) {
        self.commands.send(Command::Keyframe).ok();
    }

    fn stop(&self) {
        // Through the queue while connected, so that the console hears about it. Before that,
        // nothing reads the queue, and the flag cuts the waiting short.
        self.commands.send(Command::Stop).ok();
        self.stop.set();
    }
}

impl Drop for XboxSession {
    fn drop(&mut self) {
        self.stop();
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    client: &Client,
    console_id: &str,
    config: StreamConfig,
    transfer_token: TransferToken,
    commands: Receiver<Command>,
    packets: Sender<Command>,
    stop: &Arc<StopFlag>,
    sink: &mut dyn EventSink,
) -> Result<EndReason> {
    sink.on_event(StreamEvent::State(SessionState::Provisioning));
    let signalling = Signalling::open(client, console_id, config.clone(), transfer_token, stop.clone())?;
    sink.on_event(StreamEvent::State(SessionState::Connecting));

    let size = (config.width, config.height);
    let (mut connection, offer) =
        Connection::offer(size, config.stun_server.as_deref(), config.include_loopback)?;
    let answer = signalling.exchange(&offer.sdp, &offer.candidates)?;
    connection.accept(offer, &answer.sdp)?;
    let remote = answer.candidates.iter().filter_map(|c| Candidate::from_sdp_string(c).ok()).collect();
    connection.run(remote, commands, packets, stop, sink)
}
