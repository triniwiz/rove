//! Getting a session on a console, and exchanging WebRTC descriptions with it.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::api::{Client, PlaySession, PlayState};
use crate::sdp::{ice_ufrag, limit_video};
use crate::{net, Error, Result};

#[derive(Debug, Clone)]
pub struct StreamConfig {
    pub width: u32,
    pub height: u32,
    /// Ask for 720p instead of 1440p.
    pub small_picture: bool,
    /// The most video data to send, in kbit/s. The console makes the picture smaller when it has to.
    pub max_kbps: Option<u32>,
    /// The language of the console's stream menus, such as `en-US`.
    pub locale: String,
    /// `host:port`. Without one, only consoles on the local network can be reached.
    pub stun_server: Option<String>,
    /// How long the console may take to wake up.
    pub wake_timeout: Duration,
    /// Time between checks while waiting for the service.
    pub poll_interval: Duration,
    /// Also connect over the loopback interface. For tests.
    pub include_loopback: bool,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            small_picture: false,
            max_kbps: None,
            locale: "en-US".into(),
            stun_server: Some("relay.communication.microsoft.com:3478".into()),
            wake_timeout: Duration::from_secs(90),
            poll_interval: Duration::from_secs(1),
            include_loopback: false,
        }
    }
}

/// Gets the console transfer token, only when a console asks for it. Usually
/// [`crate::auth::Auth::console_transfer_token`].
pub type TransferToken = Box<dyn FnOnce() -> Result<String> + Send>;

/// Cuts the waiting short from another thread.
#[derive(Default)]
pub struct StopFlag {
    set: Mutex<bool>,
    changed: Condvar,
}

impl StopFlag {
    pub fn is_set(&self) -> bool {
        *self.set.lock().unwrap()
    }

    pub fn set(&self) {
        *self.set.lock().unwrap() = true;
        self.changed.notify_all();
    }

    /// Sleeps for `time`, or fails as soon as the stream is stopped.
    pub fn sleep(&self, time: Duration) -> Result<()> {
        let guard = self.set.lock().unwrap();
        let (guard, _) = self.changed.wait_timeout_while(guard, time, |set| !*set).unwrap();
        if *guard {
            Err(Error::Stopped)
        } else {
            Ok(())
        }
    }
}

/// The console's side of the connection.
#[derive(Debug, Clone)]
pub struct Answer {
    pub sdp: String,
    /// `candidate:...` strings.
    pub candidates: Vec<String>,
}

/// A session on a console. Dropping it ends the session, which frees the console.
pub struct Signalling {
    play: PlaySession,
    config: StreamConfig,
    stop: Arc<StopFlag>,
}

impl Signalling {
    /// Wakes the console, and returns once it's ready for an offer.
    pub fn open(
        client: &Client,
        console_id: &str,
        config: StreamConfig,
        transfer_token: TransferToken,
        stop: Arc<StopFlag>,
    ) -> Result<Self> {
        let small = config.small_picture.then(|| client.with_small_picture());
        let play = small.as_ref().unwrap_or(client).play(console_id, &config.locale)?;
        // Built first, so that a failure while waiting ends the session too.
        let signalling = Self { play, config, stop };
        wait_until_provisioned(&signalling.play, &signalling.config, transfer_token, &signalling.stop)?;
        Ok(signalling)
    }

    /// Sends the offer and every local candidate (`candidate:...` strings), and waits for the
    /// console's. From here on the session is kept alive in the background.
    pub fn exchange(&self, offer: &str, candidates: &[String]) -> Result<Answer> {
        let (play, config, stop) = (&self.play, &self.config, &*self.stop);
        match config.max_kbps {
            Some(kbps) => play.send_offer(&limit_video(offer, kbps))?,
            None => play.send_offer(offer)?,
        }
        let sdp = wait_for(config, stop, "waiting for the console's answer", || play.answer())?;
        play.send_candidates(candidates, ice_ufrag(offer).unwrap_or_default())?;
        let remote = wait_for(config, stop, "waiting for the console's address", || play.candidates())?;
        self.keep_alive()?;
        let candidates = net::remote_candidates(&remote).iter().map(|c| c.to_sdp_string()).collect();
        Ok(Answer { sdp, candidates })
    }

    fn keep_alive(&self) -> Result<()> {
        let (play, stop) = (self.play.clone(), self.stop.clone());
        std::thread::Builder::new().name("rove-keepalive".into()).spawn(move || {
            while stop.sleep(Duration::from_secs(30)).is_ok() {
                match play.keep_alive() {
                    Ok(()) => log::debug!("keepalive"),
                    Err(e) => log::warn!("keepalive: {e}"),
                }
            }
        })?;
        Ok(())
    }
}

impl Drop for Signalling {
    fn drop(&mut self) {
        self.stop.set();
        // Without this the console stays reserved until the service notices that we're gone.
        if let Err(e) = self.play.end() {
            log::warn!("couldn't end the session: {e}");
        }
    }
}

fn wait_until_provisioned(
    play: &PlaySession,
    config: &StreamConfig,
    transfer_token: TransferToken,
    stop: &StopFlag,
) -> Result<()> {
    let deadline = Instant::now() + config.wake_timeout;
    let mut transfer_token = Some(transfer_token);
    loop {
        match play.state()? {
            PlayState::Provisioned => return Ok(()),
            PlayState::ReadyToConnect => {
                // The state stays the same for a while after connecting.
                if let Some(token) = transfer_token.take() {
                    play.connect(&token()?)?;
                }
            }
            PlayState::Waiting => {}
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout("waking the console"));
        }
        stop.sleep(config.poll_interval)?;
    }
}

fn wait_for<T>(
    config: &StreamConfig,
    stop: &StopFlag,
    what: &'static str,
    mut poll: impl FnMut() -> Result<Option<T>>,
) -> Result<T> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = poll()? {
            return Ok(value);
        }
        if Instant::now() >= deadline {
            return Err(Error::Timeout(what));
        }
        stop.sleep(config.poll_interval)?;
    }
}
