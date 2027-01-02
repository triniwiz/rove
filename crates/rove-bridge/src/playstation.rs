use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use rove_core::{EndReason, GamepadState, Session, SessionState, StreamEvent, VideoCodec};
use rove_playstation::account::SignIn;
use rove_playstation::discovery::{find, Model, Power};
use rove_playstation::online::{Online, OnlineSignIn, Places, Tokens};
use rove_playstation::pairing::{pair, Pairing};
use rove_playstation::relay::{Relay, TURNED_OFF};
use rove_playstation::stream::{Config, PlayStationSession};
use rove_playstation::Values;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{store, Failure};

type Result<T> = std::result::Result<T, Failure>;

const PREFIX: &str = "playstation-";
const SEARCH: Duration = Duration::from_secs(3);
const EVENTS: &str = "events";

impl From<rove_playstation::Error> for Failure {
    fn from(e: rove_playstation::Error) -> Self {
        let pin_wanted = matches!(e, rove_playstation::Error::PinWanted { .. });
        let online_ended = matches!(e, rove_playstation::Error::SignedOut);
        Self { pin_wanted, online_ended, ..Self::new(e.to_string()) }
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Saved {
    account: Option<String>,
    consoles: Vec<Pairing>,
    #[serde(default)]
    addresses: HashMap<String, IpAddr>,
}

struct Found {
    name: String,
    power: Power,
    address: IpAddr,
}

#[derive(Default)]
struct State {
    dir: String,
    sign_in: Option<Arc<SignIn>>,
    online_sign_in: Option<Arc<OnlineSignIn>>,
    online: Option<Arc<Online>>,
    found: HashMap<String, Found>,
    plays: HashMap<String, Arc<Play>>,
}

#[derive(Default)]
struct Play {
    console: String,
    address: OnceLock<IpAddr>,
    session: Mutex<Option<PlayStationSession>>,
    relay: Mutex<Option<Relay>>,
    closed: Mutex<bool>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn owns(console: &str) -> bool {
    console.starts_with(PREFIX)
}

pub fn plays(session: &str) -> bool {
    lock(&STATE).plays.contains_key(session)
}

fn play_of(session: &str) -> Result<Arc<Play>> {
    lock(&STATE).plays.get(session).cloned().ok_or_else(|| Failure::new("the session has ended"))
}

fn values() -> Result<Values> {
    let dir = lock(&STATE).dir.clone();
    Ok(Values::read(&Path::new(&dir).join("playstation-values.json"))?)
}

fn saved() -> Saved {
    store::read(&lock(&STATE).dir, store::PLAYSTATION).unwrap_or_default()
}

fn change(change: impl FnOnce(&mut Saved)) -> Result<()> {
    static CHANGES: Mutex<()> = Mutex::new(());
    let _guard = lock(&CHANGES);
    let mut saved = saved();
    change(&mut saved);
    store::write(&lock(&STATE).dir, store::PLAYSTATION, &saved)
}

pub fn init(dir: &str) -> Value {
    lock(&STATE).dir = dir.into();
    let values = values().ok();
    let phone_app = values.as_ref().is_some_and(Values::has_phone_app);
    json!({
        "ready": values.is_some(),
        "signedIn": values.is_some() && saved().account.is_some(),
        "onlineReady": phone_app,
        "online": phone_app && store::read::<Tokens>(dir, store::PLAYSTATION_ONLINE).is_some(),
    })
}

pub fn consoles() -> Result<Value> {
    let saved = saved();
    let known: Vec<IpAddr> = saved.addresses.values().copied().collect();
    let found = find(SEARCH, &known).map_err(|e| Failure::new(format!("network: {e}")))?;
    let moved: Vec<(String, IpAddr)> = found
        .iter()
        .filter(|console| saved.consoles.iter().any(|pairing| pairing.id == console.id))
        .filter(|console| saved.addresses.get(&console.id) != Some(&console.address))
        .map(|console| (console.id.clone(), console.address))
        .collect();
    if !moved.is_empty() {
        change(|saved| saved.addresses.extend(moved))?;
    }
    let mut known: Vec<(String, String)> =
        saved.consoles.into_iter().map(|pairing| (pairing.id, pairing.name)).collect();
    let paired = known.len();
    let mut state = lock(&STATE);
    state.found.clear();
    for console in found.into_iter().filter(|console| console.model == Model::Ps5) {
        if !known.iter().any(|(id, _)| *id == console.id) {
            known.push((console.id.clone(), console.name.clone()));
        }
        let found = Found { name: console.name, power: console.power, address: console.address };
        state.found.insert(console.id, found);
    }
    let list = known.iter().enumerate().map(|(i, (id, name))| {
        let found = state.found.get(id);
        let power = match found.map(|found| found.power) {
            Some(Power::On) => "On",
            Some(Power::Standby) => "ConnectedStandby",
            None => "Silent",
        };
        json!({
            "serverId": format!("{PREFIX}{id}"),
            "deviceName": found.map_or(name, |found| &found.name),
            "consoleType": "PlayStation5",
            "powerState": power,
            "paired": i < paired,
        })
    });
    Ok(list.collect())
}

pub fn start_sign_in() -> Result<Value> {
    let sign_in = SignIn::new(&values()?)?;
    let (page, redirect) = (sign_in.page(), sign_in.redirect().to_owned());
    lock(&STATE).sign_in = Some(Arc::new(sign_in));
    Ok(json!({ "page": page, "redirect": redirect }))
}

pub fn finish_sign_in(address: &str) -> Result<Value> {
    let sign_in = lock(&STATE).sign_in.clone().ok_or_else(|| Failure::new("sign-in hasn't started"))?;
    let account = sign_in.finish(address)?.to_string();
    change(|saved| saved.account = Some(account))?;
    lock(&STATE).sign_in = None;
    Ok(json!({ "signedIn": true }))
}

pub fn sign_out() {
    let mut state = lock(&STATE);
    state.sign_in = None;
    store::clear(&state.dir, store::PLAYSTATION);
}

pub fn start_online_sign_in() -> Result<Value> {
    let sign_in = OnlineSignIn::new(&values()?, Places::default())?;
    let (page, redirect) = (sign_in.page(), sign_in.redirect().to_owned());
    lock(&STATE).online_sign_in = Some(Arc::new(sign_in));
    Ok(json!({ "page": page, "redirect": redirect }))
}

pub fn finish_online_sign_in(address: &str) -> Result<Value> {
    let sign_in =
        lock(&STATE).online_sign_in.clone().ok_or_else(|| Failure::new("sign-in hasn't started"))?;
    let tokens = sign_in.finish(address)?;
    let mut state = lock(&STATE);
    close_online(&mut state);
    Online::forget(Path::new(&state.dir));
    store::write(&state.dir, store::PLAYSTATION_ONLINE, &tokens)?;
    Ok(json!({ "signedIn": true }))
}

pub fn sign_out_online() {
    let mut state = lock(&STATE);
    close_online(&mut state);
    store::clear(&state.dir, store::PLAYSTATION_ONLINE);
    Online::forget(Path::new(&state.dir));
}

fn close_online(state: &mut State) {
    state.online_sign_in = None;
    if let Some(online) = state.online.take() {
        online.close();
    }
}

fn with_online<T>(ask: impl FnOnce(&Online) -> rove_playstation::Result<T>) -> Result<T> {
    let online = online()?;
    ask(&online).map_err(|e| {
        let failure = Failure::from(e);
        if failure.online_ended {
            sign_out_online();
        }
        failure
    })
}

fn online() -> Result<Arc<Online>> {
    let values = values()?;
    let mut state = lock(&STATE);
    if let Some(online) = &state.online {
        return Ok(online.clone());
    }
    let tokens = store::read(&state.dir, store::PLAYSTATION_ONLINE);
    let tokens = tokens.ok_or_else(|| Failure::from(rove_playstation::Error::SignedOut))?;
    let dir = state.dir.clone();
    let keep = Box::new(move |tokens: &Tokens| {
        if let Err(e) = store::write(&dir, store::PLAYSTATION_ONLINE, tokens) {
            log::warn!("{}", e.message);
        }
    });
    let online = Arc::new(Online::new(&values, Places::default(), tokens, Path::new(&state.dir), keep)?);
    state.online = Some(online.clone());
    Ok(online)
}

pub fn friends() -> Result<Value> {
    Ok(json!(with_online(Online::friends)?))
}

pub fn games(console: &str, fresh: bool) -> Result<Value> {
    let name = name_of(console);
    Ok(json!(with_online(|online| online.games(&name, fresh))?))
}

pub fn find_art(console: &str) -> Result<Value> {
    let name = name_of(console);
    Ok(json!(with_online(|online| online.find_art(&name))?))
}

fn name_of(console: &str) -> String {
    let id = id_of(console);
    let found = lock(&STATE).found.get(id).map(|found| found.name.clone());
    let paired = || saved().consoles.into_iter().find(|pairing| pairing.id == id).map(|pairing| pairing.name);
    found.or_else(paired).unwrap_or_default()
}

fn address(id: &str) -> Result<IpAddr> {
    if let Some(found) = lock(&STATE).found.get(id) {
        return Ok(found.address);
    }
    consoles()?;
    let state = lock(&STATE);
    let found = state.found.get(id).map(|found| found.address);
    drop(state);
    found
        .or_else(|| saved().addresses.get(id).copied())
        .ok_or_else(|| Failure::new("the PlayStation didn't answer: it has to be on or in rest mode"))
}

fn id_of(console: &str) -> &str {
    console.strip_prefix(PREFIX).unwrap_or(console)
}

pub fn link(console: &str, code: &str) -> Result<Value> {
    let code = code.parse()?;
    let account = saved().account.ok_or_else(|| Failure::new("sign in to PlayStation first"))?.parse()?;
    let new = pair(address(id_of(console))?, account, code, &values()?)?;
    change(|saved| {
        saved.consoles.retain(|pairing| pairing.id != new.id);
        saved.consoles.push(new);
    })?;
    Ok(Value::Null)
}

pub fn forget(console: &str) -> Result<Value> {
    change(|saved| {
        saved.consoles.retain(|pairing| pairing.id != id_of(console));
        saved.addresses.remove(id_of(console));
    })?;
    Ok(Value::Null)
}

pub struct Wanted {
    pub small_picture: bool,
    pub max_kbps: Option<u32>,
    pub pin: Option<String>,
    pub h265: bool,
}

pub fn open(name: String, console: &str, wanted: Wanted) -> Result<Value> {
    let id = id_of(console);
    let pairing = saved().consoles.into_iter().find(|pairing| pairing.id == id);
    let pairing = pairing.ok_or_else(|| Failure::new("pair with this PlayStation first"))?;
    let values = values()?;
    let play = Arc::new(Play { console: id.into(), ..Default::default() });
    lock(&STATE).plays.insert(name.clone(), play.clone());
    let opened = start(&play, id, pairing, values, wanted);
    if opened.is_err() {
        close(&name);
    }
    opened
}

fn start(play: &Arc<Play>, id: &str, pairing: Pairing, values: Values, wanted: Wanted) -> Result<Value> {
    let (width, height, usual_kbps) =
        if wanted.small_picture { (1280, 720, 10_000) } else { (1920, 1080, 15_000) };
    let config = Config {
        width,
        height,
        bitrate_kbps: wanted.max_kbps.unwrap_or(usual_kbps),
        codec: if wanted.h265 { VideoCodec::H265 } else { VideoCodec::H264 },
        pin: wanted.pin,
        ..Default::default()
    };
    let address = address(id)?;
    play.address.set(address).ok();
    let (tell, news) = channel();
    let watching = Arc::downgrade(play);
    let session = PlayStationSession::start(address, pairing, values, config, move |event: StreamEvent| {
        match &event {
            StreamEvent::State(SessionState::Streaming) => {
                tell.send(Ok(())).ok();
            }
            StreamEvent::Ended(reason) => {
                tell.send(Err(reason.clone())).ok();
            }
            _ => {}
        }
        if let Some(play) = watching.upgrade() {
            if let Some(relay) = &*lock(&play.relay) {
                relay.send(event);
            }
        }
    })?;
    if *lock(&play.closed) {
        session.stop();
    }
    *lock(&play.session) = Some(session);
    if *lock(&play.closed) {
        lock(&play.session).take();
    }
    match news.recv() {
        Ok(Ok(())) => {
            let channels = json!([{ "label": EVENTS, "protocol": "" }]);
            Ok(json!({ "stunServer": null, "channels": channels, "address": address.to_string() }))
        }
        Ok(Err(EndReason::Failed(message))) => {
            let pin_wanted = lock(&play.session).as_ref().is_some_and(PlayStationSession::pin_wanted);
            Err(Failure { pin_wanted, ..Failure::new(message) })
        }
        Ok(Err(EndReason::TurnedOff)) => Err(Failure::new(TURNED_OFF)),
        Ok(Err(EndReason::Disconnected)) => Err(Failure::new("the PlayStation stopped answering")),
        Ok(Err(EndReason::Stopped)) | Err(_) => Err(Failure::new("stopped")),
    }
}

pub fn exchange(name: &str, sdp: &str, candidates: &[String]) -> Result<Value> {
    let play = play_of(name)?;
    let address = *play.address.get().ok_or_else(|| Failure::new("the session hasn't started"))?;
    let watching = Arc::downgrade(&play);
    let want_keyframe = move || {
        if let Some(play) = watching.upgrade() {
            if let Some(session) = &*lock(&play.session) {
                session.request_keyframe();
            }
        }
    };
    let (relay, answer) = Relay::answer(address, sdp, candidates, want_keyframe)?;
    *lock(&play.relay) = Some(relay);
    Ok(json!({ "sdp": answer.sdp, "candidates": answer.candidates }))
}

pub fn received(text: Option<String>) -> Value {
    text.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn gamepad(name: &str, state: GamepadState) -> Result<()> {
    if let Some(session) = &*lock(&play_of(name)?.session) {
        session.send_gamepad(state);
    }
    Ok(())
}

pub fn turn_off(console: &str) -> Result<Value> {
    let plays: Vec<Arc<Play>> = lock(&STATE).plays.values().cloned().collect();
    for play in plays.iter().filter(|play| play.console == id_of(console)) {
        if let Some(session) = &*lock(&play.session) {
            session.rest()?;
            return Ok(Value::Null);
        }
    }
    Err(Failure::new("start playing first"))
}

pub fn close(name: &str) {
    let play = lock(&STATE).plays.remove(name);
    if let Some(play) = play {
        *lock(&play.closed) = true;
        std::thread::spawn(move || drop(lock(&play.session).take()));
    }
}
