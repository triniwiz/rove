use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use rove_core::{Buttons, GamepadState, StreamEvent};
use rove_xbox::api::{Client, DEFAULT_LOGIN_URL};
use rove_xbox::auth::{Auth, AuthEndpoints, DeviceCode, Poll, Tokens};
use rove_xbox::games::{Endpoints, Remote};
use rove_xbox::signalling::{Signalling, StopFlag, StreamConfig};
use rove_xbox::{Conversation, Payload, CHANNELS};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{playstation, store, Failure};

type Result<T> = std::result::Result<T, Failure>;

/// Slow requests, each on its own thread.
#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Request {
    /// Gives `{userCode, verificationUri}` to show to the user.
    StartSignIn,
    /// Waits until the user has entered the code.
    FinishSignIn,
    Consoles,
    /// What is installed on a console, with pictures.
    Games {
        console: String,
        #[serde(default)]
        fresh: bool,
    },
    Friends,
    /// Starts a game on a console that is on.
    Launch {
        console: String,
        game: String,
    },
    /// Fills in the text box that is open on the console.
    TypeText {
        console: String,
        text: String,
    },
    TurnOff {
        console: String,
    },
    /// Wakes the console. `session` is any new name, and works in `close` right away.
    Open {
        session: String,
        console: String,
        width: u32,
        height: u32,
        #[serde(default)]
        small_picture: bool,
        #[serde(default)]
        max_kbps: Option<u32>,
        #[serde(default)]
        pin: Option<String>,
        #[serde(default)]
        h265: bool,
    },
    /// Trades our offer and candidates for the console's.
    Exchange {
        session: String,
        sdp: String,
        candidates: Vec<String>,
    },
    PlayStations,
    StartPlayStationSignIn,
    FinishPlayStationSignIn {
        address: String,
    },
    PairPlayStation {
        console: String,
        code: String,
    },
    ForgetPlayStation {
        console: String,
    },
    StartPlayStationOnline,
    FinishPlayStationOnline {
        address: String,
    },
    PlayStationFriends,
    PlayStationArt {
        console: String,
    },
}

/// Quick calls on the app's main thread. Those about channels give `{send, event}`.
#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Call {
    /// Comes first. `data_dir` is the app's private directory. `services` replaces Microsoft's
    /// servers with a stand-in (`fake-xbox`), for development.
    Init {
        data_dir: String,
        services: Option<String>,
    },
    CancelSignIn,
    SignOut,
    SignOutPlayStation,
    SignOutPlayStationOnline,
    Channels,
    Opened {
        session: String,
        channel: String,
    },
    Received {
        session: String,
        channel: String,
        text: Option<String>,
        bytes: Option<Vec<u8>>,
    },
    Gamepad {
        session: String,
        pad: Pad,
    },
    GamepadRemoved {
        session: String,
        index: u8,
    },
    Close {
        session: String,
    },
}

/// Follows the browser's Gamepad API: button values in the standard order, and stick up is -1.
#[derive(Deserialize)]
pub struct Pad {
    index: u8,
    buttons: Vec<f32>,
    axes: Vec<f32>,
}

#[derive(Default)]
struct State {
    data_dir: String,
    services: Option<String>,
    /// The stand-in's tokens, which must not replace the user's stored ones.
    test_tokens: Option<Tokens>,
    sign_in: Option<(DeviceCode, Arc<StopFlag>)>,
    client: Option<Client>,
    remote: Option<Remote>,
    sessions: HashMap<String, Arc<Session>>,
}

struct Session {
    stop: Arc<StopFlag>,
    signalling: Mutex<Option<Arc<Signalling>>>,
    conversation: Mutex<Conversation>,
    started: Instant,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
/// Held while refreshing: two refreshes at once could each invalidate the other's token.
static REFRESH: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn state() -> MutexGuard<'static, State> {
    lock(&STATE)
}

fn auth() -> Auth {
    Auth::new(state().services.as_deref().map_or_else(AuthEndpoints::default, AuthEndpoints::at))
}

impl State {
    fn read_tokens(&self) -> Option<Tokens> {
        if self.services.is_some() {
            self.test_tokens.clone()
        } else {
            store::read(&self.data_dir, store::XBOX)
        }
    }

    fn write_tokens(&mut self, tokens: Tokens) -> Result<()> {
        if self.services.is_some() {
            self.test_tokens = Some(tokens);
            return Ok(());
        }
        store::write(&self.data_dir, store::XBOX, &tokens)
    }

    fn clear_tokens(&mut self) {
        self.test_tokens = None;
        if self.services.is_none() {
            store::clear(&self.data_dir, store::XBOX);
        }
    }
}

fn session(name: &str) -> Result<Arc<Session>> {
    state().sessions.get(name).cloned().ok_or_else(|| Failure::new("the session has ended"))
}

pub fn request(request: Request) -> Result<Value> {
    match request {
        Request::StartSignIn => {
            let code = auth().start()?;
            let shown = json!({ "userCode": code.user_code, "verificationUri": code.verification_uri });
            if let Some((_, old)) = state().sign_in.replace((code, Default::default())) {
                old.set();
            }
            Ok(shown)
        }
        Request::FinishSignIn => finish_sign_in(),
        Request::Consoles => Ok(json!(with_client(|client| client.consoles())?)),
        Request::Games { console, fresh } if playstation::owns(&console) => {
            playstation::games(&console, fresh)
        }
        Request::Games { console, .. } => Ok(json!(with_remote(|remote| remote.games(&console))?)),
        Request::Friends => Ok(json!(with_remote(|remote| remote.friends())?)),
        Request::Launch { console, game } => {
            with_remote(|remote| remote.launch(&console, &game))?;
            Ok(Value::Null)
        }
        Request::TypeText { console, text } => {
            with_remote(|remote| remote.type_text(&console, &text))?;
            Ok(Value::Null)
        }
        Request::TurnOff { console } if playstation::owns(&console) => playstation::turn_off(&console),
        Request::TurnOff { console } => {
            with_remote(|remote| remote.turn_off(&console))?;
            Ok(Value::Null)
        }
        Request::Open { session, console, small_picture, max_kbps, pin, h265, .. }
            if playstation::owns(&console) =>
        {
            playstation::open(session, &console, playstation::Wanted { small_picture, max_kbps, pin, h265 })
        }
        Request::Open { session, console, width, height, small_picture, max_kbps, .. } => open(
            session,
            console,
            StreamConfig { width, height, small_picture, max_kbps, ..Default::default() },
        ),
        Request::PlayStations => playstation::consoles(),
        Request::StartPlayStationSignIn => playstation::start_sign_in(),
        Request::FinishPlayStationSignIn { address } => playstation::finish_sign_in(&address),
        Request::PairPlayStation { console, code } => playstation::link(&console, &code),
        Request::ForgetPlayStation { console } => playstation::forget(&console),
        Request::StartPlayStationOnline => playstation::start_online_sign_in(),
        Request::FinishPlayStationOnline { address } => playstation::finish_online_sign_in(&address),
        Request::PlayStationArt { console } => playstation::find_art(&console),
        Request::PlayStationFriends => playstation::friends(),
        Request::Exchange { session, sdp, candidates } if playstation::plays(&session) => {
            playstation::exchange(&session, &sdp, &candidates)
        }
        Request::Exchange { session: name, sdp, candidates } => {
            let signalling = lock(&session(&name)?.signalling).clone();
            let signalling = signalling.ok_or_else(|| Failure::new("the console isn't ready"))?;
            let answer = signalling.exchange(&sdp, &candidates)?;
            Ok(json!({ "sdp": answer.sdp, "candidates": answer.candidates }))
        }
    }
}

pub fn call(call: Call) -> Result<Value> {
    match call {
        Call::Init { data_dir, services } => {
            let mut state = state();
            let playstation = playstation::init(&data_dir);
            state.data_dir = data_dir;
            state.services = services;
            Ok(json!({ "signedIn": state.read_tokens().is_some(), "playStation": playstation }))
        }
        Call::CancelSignIn => {
            if let Some((_, stop)) = state().sign_in.take() {
                stop.set();
            }
            Ok(Value::Null)
        }
        Call::SignOut => {
            let mut state = state();
            state.client = None;
            state.remote = None;
            state.clear_tokens();
            Ok(Value::Null)
        }
        Call::SignOutPlayStationOnline => {
            playstation::sign_out_online();
            Ok(Value::Null)
        }
        Call::SignOutPlayStation => {
            playstation::sign_out();
            Ok(Value::Null)
        }
        Call::Channels => Ok(channels()),
        Call::Opened { session, .. } | Call::GamepadRemoved { session, .. }
            if playstation::plays(&session) =>
        {
            Ok(quiet(Value::Null))
        }
        Call::Received { session, text, .. } if playstation::plays(&session) => {
            Ok(quiet(playstation::received(text)))
        }
        Call::Gamepad { session, pad } if playstation::plays(&session) => {
            playstation::gamepad(&session, pad.state())?;
            Ok(quiet(Value::Null))
        }
        Call::Close { session } if playstation::plays(&session) => {
            playstation::close(&session);
            Ok(Value::Null)
        }
        Call::Opened { session, channel } => talk(&session, |c, now| {
            c.opened(&channel, now);
            None
        }),
        Call::Received { session, channel, text, bytes } => talk(&session, |c, now| {
            let data = text.map(String::into_bytes).or(bytes).unwrap_or_default();
            c.received(&channel, &data, now)
        }),
        Call::Gamepad { session, pad } => talk(&session, |c, now| {
            c.gamepad(pad.state(), now);
            None
        }),
        Call::GamepadRemoved { session, index } => talk(&session, |c, now| {
            c.gamepad_removed(index, now);
            None
        }),
        Call::Close { session } => {
            let session = state().sessions.remove(&session);
            if let Some(session) = session {
                session.stop.set();
                // Ending the session is a network request, so don't drop it on this thread.
                std::thread::spawn(move || drop(session));
            }
            Ok(Value::Null)
        }
    }
}

fn channels() -> Value {
    CHANNELS.iter().map(|(label, protocol)| json!({ "label": label, "protocol": protocol })).collect()
}

fn quiet(event: Value) -> Value {
    json!({ "send": [], "event": event })
}

fn talk(name: &str, act: impl FnOnce(&mut Conversation, f64) -> Option<StreamEvent>) -> Result<Value> {
    let session = session(name)?;
    let mut conversation = lock(&session.conversation);
    let event = act(&mut conversation, session.started.elapsed().as_secs_f64() * 1000.0);
    let send: Vec<Value> = std::iter::from_fn(|| conversation.take())
        .map(|out| match out.payload {
            Payload::Text(text) => json!({ "channel": out.channel, "text": text }),
            Payload::Binary(bytes) => json!({ "channel": out.channel, "bytes": bytes }),
        })
        .collect();
    let event = match event {
        Some(StreamEvent::VideoSize { width, height }) => {
            json!({ "type": "videoSize", "width": width, "height": height })
        }
        Some(StreamEvent::Rumble(r)) => json!({
            "type": "rumble",
            "gamepad": r.gamepad,
            "lowFrequency": r.low_frequency,
            "highFrequency": r.high_frequency,
            "leftTrigger": r.left_trigger,
            "rightTrigger": r.right_trigger,
            "durationMs": r.duration_ms,
        }),
        _ => Value::Null,
    };
    Ok(json!({ "send": send, "event": event }))
}

fn finish_sign_in() -> Result<Value> {
    let (code, stop) = state().sign_in.clone().ok_or_else(|| Failure::new("sign-in hasn't started"))?;
    let auth = auth();
    let mut interval = code.interval();
    let deadline = Instant::now() + code.expires_in();
    loop {
        stop.sleep(interval)?;
        match auth.poll(&code) {
            Ok(Poll::Pending) => {}
            Ok(Poll::SlowDown) => interval += std::time::Duration::from_secs(5),
            Ok(Poll::SignedIn(tokens)) => {
                let mut state = state();
                if stop.is_set() {
                    return Err(rove_xbox::Error::Stopped.into());
                }
                state.write_tokens(tokens)?;
                state.client = None;
                state.remote = None;
                state.sign_in = None;
                return Ok(json!({ "signedIn": true }));
            }
            // The phone may switch networks while the user types the code in a browser.
            Err(rove_xbox::Error::Network(e)) => log::warn!("sign-in: {e}"),
            Err(e) => return Err(e.into()),
        }
        if Instant::now() >= deadline {
            return Err(rove_xbox::Error::CodeExpired.into());
        }
    }
}

/// The stored tokens, refreshed when they're about to run out.
fn tokens() -> Result<Tokens> {
    let _guard = lock(&REFRESH);
    let tokens = state().read_tokens().ok_or(rove_xbox::Error::SignedOut)?;
    if tokens.is_fresh() {
        return Ok(tokens);
    }
    match auth().refresh(&tokens) {
        Ok(tokens) => {
            state().write_tokens(tokens.clone())?;
            Ok(tokens)
        }
        Err(e) => {
            if matches!(e, rove_xbox::Error::SignedOut) {
                state().clear_tokens();
            }
            Err(e.into())
        }
    }
}

/// Runs `work` signed in to the streaming service, signing in again when the token ran out.
fn with_client<T>(work: impl Fn(&Client) -> rove_xbox::Result<T>) -> Result<T> {
    let current = state().client.clone();
    if let Some(client) = current {
        match work(&client) {
            Err(rove_xbox::Error::SignedOut) => {}
            other => return Ok(other?),
        }
    }
    let services = state().services.clone();
    let login_url = services.map_or(DEFAULT_LOGIN_URL.into(), |base| format!("{base}/v2/login/user"));
    let client = Client::sign_in_at(&login_url, &auth().streaming_token(&tokens()?)?)?;
    state().client = Some(client.clone());
    Ok(work(&client)?)
}

/// Runs `work` signed in to Xbox Live, signing in again when the token ran out.
fn with_remote<T>(work: impl Fn(&Remote) -> rove_xbox::Result<T>) -> Result<T> {
    let current = state().remote.clone();
    if let Some(remote) = current {
        match work(&remote) {
            Err(rove_xbox::Error::SignedOut) => {}
            other => return Ok(other?),
        }
    }
    let endpoints = state().services.as_deref().map_or_else(Endpoints::default, Endpoints::at);
    let remote = Remote::new(endpoints, auth().live_authorization(&tokens()?)?);
    state().remote = Some(remote.clone());
    Ok(work(&remote)?)
}

fn open(name: String, console: String, mut config: StreamConfig) -> Result<Value> {
    let stop = Arc::new(StopFlag::default());
    let session = Arc::new(Session {
        stop: stop.clone(),
        signalling: Mutex::new(None),
        conversation: Mutex::new(Conversation::new(config.width, config.height)),
        started: Instant::now(),
    });
    state().sessions.insert(name.clone(), session.clone());

    if state().services.is_some() {
        config.stun_server = None;
    }
    let opened = with_client(|client| {
        let transfer = Box::new(|| {
            let tokens = tokens().map_err(|e| {
                if e.signed_out {
                    rove_xbox::Error::SignedOut
                } else {
                    rove_xbox::Error::Console(e.message)
                }
            })?;
            auth().console_transfer_token(&tokens)
        });
        Signalling::open(client, &console, config.clone(), transfer, stop.clone())
    });
    match opened {
        Ok(signalling) => {
            *lock(&session.signalling) = Some(Arc::new(signalling));
            if stop.is_set() {
                return Err(rove_xbox::Error::Stopped.into());
            }
            Ok(json!({ "stunServer": config.stun_server, "channels": channels() }))
        }
        Err(e) => {
            state().sessions.remove(&name);
            Err(e)
        }
    }
}

impl Pad {
    fn state(&self) -> GamepadState {
        const ORDER: [Buttons; 18] = [
            Buttons::A,
            Buttons::B,
            Buttons::X,
            Buttons::Y,
            Buttons::LEFT_SHOULDER,
            Buttons::RIGHT_SHOULDER,
            Buttons(0), // left trigger
            Buttons(0), // right trigger
            Buttons::VIEW,
            Buttons::MENU,
            Buttons::LEFT_STICK,
            Buttons::RIGHT_STICK,
            Buttons::DPAD_UP,
            Buttons::DPAD_DOWN,
            Buttons::DPAD_LEFT,
            Buttons::DPAD_RIGHT,
            Buttons::HOME,
            Buttons::TOUCHPAD,
        ];
        let mut buttons = Buttons::default();
        for (value, button) in self.buttons.iter().zip(ORDER) {
            if *value > 0.5 {
                buttons |= button;
            }
        }
        let button = |i: usize| self.buttons.get(i).copied().unwrap_or(0.0);
        let axis = |i: usize| self.axes.get(i).copied().unwrap_or(0.0);
        GamepadState {
            index: self.index,
            buttons,
            left_x: axis(0),
            left_y: -axis(1),
            right_x: axis(2),
            right_y: -axis(3),
            left_trigger: button(6),
            right_trigger: button(7),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_standard_gamepad_layout() {
        let mut buttons = vec![0.0; 17];
        (buttons[0], buttons[7], buttons[9], buttons[16]) = (1.0, 0.25, 1.0, 1.0);
        let pad = Pad { index: 2, buttons, axes: vec![0.5, -1.0, 0.0, 1.0] }.state();
        assert_eq!(pad.buttons, Buttons::A | Buttons::MENU | Buttons::HOME);
        assert_eq!((pad.index, pad.right_trigger), (2, 0.25));
        assert_eq!((pad.left_x, pad.left_y, pad.right_y), (0.5, 1.0, -1.0));
        // Windows has no guide button, and a pad can have fewer axes.
        assert_eq!(Pad { index: 0, buttons: vec![0.0; 16], axes: vec![] }.state(), GamepadState::default());
    }

    #[test]
    fn answers_mistakes_with_errors() {
        for bad in
            ["", "{}", r#"{"method":"nope"}"#, r#"{"method":"opened","session":"x","channel":"input"}"#]
        {
            let answer: Value = serde_json::from_str(&crate::call(bad)).unwrap();
            assert!(answer["error"]["message"].is_string(), "{bad}: {answer}");
        }
        let channels: Value = serde_json::from_str(&crate::call(r#"{"method":"channels"}"#)).unwrap();
        assert_eq!(channels["ok"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn carries_the_channel_conversation() {
        let session = Session {
            stop: Default::default(),
            signalling: Mutex::new(None),
            conversation: Mutex::new(Conversation::new(1280, 720)),
            started: Instant::now(),
        };
        state().sessions.insert("t".into(), Arc::new(session));
        let ask = |request: Value| -> Value {
            serde_json::from_str::<Value>(&crate::call(&request.to_string())).unwrap()["ok"].take()
        };
        for channel in ["control", "input"] {
            assert_eq!(
                ask(json!({ "method": "opened", "session": "t", "channel": channel }))["send"],
                json!([])
            );
        }
        let hello = ask(json!({ "method": "opened", "session": "t", "channel": "message" }));
        assert!(hello["send"][0]["text"].as_str().unwrap().contains("Handshake"));
        let ack = json!({ "method": "received", "session": "t", "channel": "message", "text": r#"{"type":"HandshakeAck"}"# });
        assert!(ask(ack)["send"].as_array().unwrap().len() > 5);
        let pad = json!({ "index": 0, "buttons": [1], "axes": [0, 0, 0, 0] });
        let sent = ask(json!({ "method": "gamepad", "session": "t", "pad": pad }));
        assert_eq!(sent["send"][1]["bytes"].as_array().unwrap().len(), 38);
        let size = json!({ "method": "received", "session": "t", "channel": "input", "bytes": [16, 0, 208, 2, 0, 0, 0, 5, 0, 0] });
        assert_eq!(ask(size)["event"], json!({ "type": "videoSize", "width": 1280, "height": 720 }));
        ask(json!({ "method": "close", "session": "t" }));
        assert!(ask(json!({ "method": "opened", "session": "t", "channel": "input" })).is_null());
    }
}
