//! A local stand-in for Microsoft's services and the console.
//!
//! Every URL lives under [`Fake::base`]: `/devicecode`, `/token`, `/live`, `/user`, `/xsts` and
//! `/v2/login/user`. Tests watch what the client does through [`Fake::wait_for`].

mod media;

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use str0m::change::SdpOffer;
use str0m::channel::ChannelId;
use str0m::format::Codec;
use str0m::media::{Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::rtp::{Extension, ExtensionSerializer, ExtensionValues};
use str0m::{Candidate, Event, Input, Output, Rtc};

pub use media::Clip;

const WAIT: Duration = Duration::from_secs(8);

/// What the console saw, for the test to check.
#[derive(Debug, PartialEq)]
pub enum Seen {
    /// A client asked for a session.
    Play {
        os: String,
    },
    /// A game was started from outside a stream.
    Launch {
        console: String,
        game: String,
    },
    /// Any other command from outside a stream, with its parameters.
    Command {
        name: String,
        parameters: String,
    },
    /// The first sound from the client's microphone.
    Voice,
    Offer(String),
    ClientCandidates(usize),
    TransferToken(String),
    Text {
        channel: String,
        text: String,
    },
    Input(Vec<u8>),
    KeyframeRequest,
    /// A video packet was dropped on the way to the client.
    Lost,
    SessionEnded,
}

#[derive(Default)]
pub struct Script {
    /// What to stream. Without one: made-up data that looks like H.264 and Opus but doesn't decode.
    pub clip: Option<Clip>,
    /// The address to serve on, 127.0.0.1 by default.
    pub address: Option<IpAddr>,
    pub port: u16,
    /// Lose this delta frame on the way.
    pub skip_frame: Option<u32>,
    /// Let packets that the client asked for again through.
    pub resend: bool,
    pub fail: Option<&'static str>,
    pub xsts_error: Option<u64>,
    /// Made-up games on the console, besides the usual ones.
    pub more_games: usize,
    pub idle_limit: Option<Duration>,
}

impl Script {
    fn ip(&self) -> IpAddr {
        self.address.unwrap_or(Ipv4Addr::LOCALHOST.into())
    }
}

pub struct Fake {
    pub base: String,
    seen: Receiver<Seen>,
}

impl Fake {
    pub fn start(script: Script) -> Self {
        let server = tiny_http::Server::http((script.ip(), script.port)).unwrap();
        let base = format!("http://{}", server.server_addr().to_ip().unwrap());
        let (tx, seen) = channel();
        let url = base.clone();
        std::thread::spawn(move || serve(server, &url, script, tx));
        Self { base, seen }
    }

    pub fn next(&self) -> Result<Seen, std::sync::mpsc::RecvError> {
        self.seen.recv()
    }

    /// Skips over what the console saw until `pick` finds something.
    pub fn wait_for<T>(&self, what: &str, mut pick: impl FnMut(Seen) -> Option<T>) -> T {
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.seen.recv_timeout(left) {
                Ok(seen) => {
                    if let Some(found) = pick(seen) {
                        return found;
                    }
                }
                Err(_) => panic!("the console never saw {what}"),
            }
        }
    }
}

/// Id, name, model and power state. They all stream the same picture.
const CONSOLES: [(&str, &str, &str, &str); 5] = [
    ("F4001", "Den", "XboxSeriesX", "ConnectedStandby"),
    ("F4002", "Bedroom", "XboxSeriesS", "On"),
    ("F4003", "Office", "XboxOneX", "Off"),
    ("F4004", "Kitchen", "XboxOneS", "On"),
    ("F4005", "Attic", "XboxOne", "Off"),
];

/// Id, name, type and when it was last played.
const GAMES: [(&str, &str, &str, Option<&str>); 8] = [
    ("9NTESTAPP001", "Movie Player", "App", None),
    ("9NBLGGH537BL", "Minecraft", "Game", Some("2026-12-20T10:00:00Z")),
    ("9NTESTGAME01", "Night Circuit", "Game", Some("2026-12-24T10:00:00Z")),
    ("9NTESTGAME02", "Ember Vale", "Game", None),
    ("9NTESTGAME03", "Last Orbit", "Game", None),
    ("9NTESTADDON1", "Bonus Level", "Dlc", None),
    ("9NTESTGAME04", "Quiet Pines", "Game", None),
    ("9NTESTGAME05", "Skyline Drift", "Game", None),
];

fn serve(server: tiny_http::Server, base: &str, script: Script, seen: Sender<Seen>) {
    let mut polls = HashMap::<String, u32>::new();
    let mut answer = None;
    let mut remote: Option<Sender<Vec<String>>> = None;
    let mut local = Vec::new();
    let mut connected = false;
    let script = Arc::new(script);

    for mut request in server.incoming_requests() {
        let mut body = String::new();
        request.as_reader().read_to_string(&mut body).unwrap();
        let path = request.url().to_owned();
        let route = format!("{} {path}", request.method());
        let nth = *polls.entry(route.clone()).and_modify(|n| *n += 1).or_insert(1);
        let parsed: Value = serde_json::from_str(&body).unwrap_or_default();
        let authorized = request
            .headers()
            .iter()
            .any(|h| h.field.equiv("Authorization") && h.value.as_str() == "Bearer gs-token");
        let live = request
            .headers()
            .iter()
            .any(|h| h.field.equiv("Authorization") && h.value.as_str() == "XBL3.0 x=user-hash;xsts-token");
        if path.starts_with("/lists") || path.starts_with("/users") || path == "/commands" {
            assert!(live, "{route} without the Xbox Live token");
        } else if path.starts_with("/v") && !path.starts_with("/v7.0/") && !path.ends_with("/login/user") {
            assert!(authorized, "{route} without the streaming token");
        }

        let (status, reply) = match route.as_str() {
            "POST /devicecode" => (
                200,
                json!({ "user_code": "ABCD1234", "device_code": "dev", "verification_uri": "https://example.com/link", "expires_in": 900, "interval": 1 }),
            ),
            "POST /token" if body.contains("device_code") && nth == 1 => {
                (400, json!({ "error": "authorization_pending" }))
            }
            "POST /token" if body.contains("grant_type=refresh_token") && nth > 2 => {
                (400, json!({ "error": "invalid_grant" }))
            }
            "POST /token" => {
                (200, json!({ "access_token": "at", "refresh_token": "rt", "expires_in": 3600 }))
            }
            "POST /live" => {
                assert!(body.contains("CONSOLE_TRANSFER_TOKEN") && body.contains("refresh_token=rt"));
                (200, json!({ "access_token": "transfer", "expires_in": 60 }))
            }
            "POST /user" => {
                assert_eq!(parsed["Properties"]["RpsTicket"], "d=at");
                (200, json!({ "Token": "user-token" }))
            }
            "POST /xsts" => {
                assert_eq!(parsed["Properties"]["UserTokens"][0], "user-token");
                match script.xsts_error {
                    Some(code) => (401, json!({ "XErr": code, "Message": "" })),
                    None => {
                        let claims = json!({ "xui": [{ "uhs": "user-hash" }] });
                        (200, json!({ "Token": "xsts-token", "DisplayClaims": claims }))
                    }
                }
            }
            "POST /v2/login/user" => {
                assert_eq!(parsed, json!({ "token": "xsts-token", "offeringId": "xhome" }));
                let regions = json!([
                    { "name": "Other", "baseUri": "http://127.0.0.1:1", "isDefault": false },
                    { "name": "Here", "baseUri": base, "isDefault": true },
                ]);
                (200, json!({ "gsToken": "gs-token", "offeringSettings": { "regions": regions } }))
            }
            "GET /v6/servers/home?mr=50" => (
                200,
                json!({ "results": CONSOLES.map(|(id, name, model, power)| json!({
                    "serverId": id, "deviceName": name, "consoleType": model, "powerState": power,
                })) }),
            ),
            r if r.starts_with("GET /lists/installedApps?deviceId=F400") => {
                let games: Vec<Value> = GAMES
                    .iter()
                    .map(|(id, name, kind, played)| {
                        json!({ "oneStoreProductId": id, "name": name, "contentType": kind, "lastActiveTime": played })
                    })
                    .chain((1..=script.more_games).map(|i| {
                        json!({
                            "oneStoreProductId": format!("TEST{i:08}"), "name": format!("Test game {i}"),
                            "contentType": "Game", "lastActiveTime": null,
                        })
                    }))
                    .collect();
                (200, json!({ "status": { "errorCode": "OK", "errorMessage": null }, "result": games }))
            }
            r if r.starts_with("GET /v7.0/products?bigIds=") => {
                let art = "//store-images.s-microsoft.com/image/apps.13222.13510798887677013.1077fa20-ea39-4722-a9c2-5f072733521f.16fb32c5-3c41-4d90-a6c8-21090c01cf10";
                let product = |id: &str, art: String| {
                    let images = json!([{ "ImagePurpose": "Poster", "Uri": "//poster" }, { "ImagePurpose": "BoxArt", "Uri": art }]);
                    json!({ "ProductId": id, "LocalizedProperties": [{ "Images": images }] })
                };
                let ids = r.split("bigIds=").nth(1).unwrap().split('&').next().unwrap().split(',');
                let products: Vec<Value> = std::iter::once(product("9NBLGGH537BL", art.into()))
                    .chain(
                        ids.filter(|id| id.starts_with("TEST"))
                            .map(|id| product(id, format!("{art}?n={id}"))),
                    )
                    .collect();
                (200, json!({ "Products": products }))
            }
            "GET /users/me/people/social/decoration/presenceDetail" => {
                let person = |id: &str, name: &str, state: &str, text: &str, favorite: bool| {
                    json!({
                        "xuid": id, "gamertag": name, "uniqueModernGamertag": name, "realName": "Not Shown",
                        "presenceState": state, "presenceText": text, "isFavorite": favorite,
                        "displayPicRaw": "", "presenceDetails": [],
                    })
                };
                let people = [
                    person("1", "Zed", "Offline", "Last seen 2h ago: Minecraft", true),
                    person("2", "Maple", "Online", "Online", false),
                    person("3", "Otter#42", "Online", "Night Circuit", true),
                    person("4", "Birch", "Offline", "Last seen yesterday", false),
                ];
                (200, json!({ "people": people }))
            }
            "POST /commands" => {
                let text = |v: &Value| v.as_str().unwrap().to_owned();
                let (name, console) = (text(&parsed["command"]), text(&parsed["linkedXboxId"]));
                let parameters = &parsed["parameters"][0];
                let known = if name == "ActivateApplicationWithOneStoreProductId" {
                    let game = text(&parameters["oneStoreProductId"]);
                    let known = GAMES.iter().any(|g| g.0 == game);
                    seen.send(Seen::Launch { console, game }).ok();
                    known
                } else {
                    seen.send(Seen::Command { name, parameters: parameters.to_string() }).ok();
                    true
                };
                let code = if known { "OK" } else { "AppNotInstalled" };
                (200, json!({ "status": { "errorCode": code, "errorMessage": null }, "result": null }))
            }
            "POST /v5/sessions/home/play" => {
                assert!(CONSOLES.iter().any(|c| parsed["serverId"] == c.0));
                seen.send(Seen::Play { os: parsed["settings"]["osName"].as_str().unwrap().into() }).ok();
                (202, json!({ "sessionPath": "v5/sessions/home/S1" }))
            }
            "GET /v5/sessions/home/S1/state" => match (script.fail, nth, connected) {
                (Some(m), ..) => {
                    (200, json!({ "state": "Failed", "errorDetails": { "code": "E1", "message": m } }))
                }
                (_, 1, _) => (200, json!({ "state": "Provisioning" })),
                (_, _, false) => (200, json!({ "state": "ReadyToConnect" })),
                _ => (200, json!({ "state": "Provisioned" })),
            },
            "POST /v5/sessions/home/S1/connect" => {
                connected = true;
                seen.send(Seen::TransferToken(parsed["userToken"].as_str().unwrap().into())).ok();
                (202, json!({}))
            }
            "POST /v5/sessions/home/S1/sdp" => {
                let offer = parsed["sdp"].as_str().unwrap();
                seen.send(Seen::Offer(offer.into())).ok();
                let (sdp, candidate, sender) = start_console(offer, script.clone(), seen.clone());
                answer = Some(sdp);
                local = vec![candidate];
                remote = Some(sender);
                (202, json!({}))
            }
            "GET /v5/sessions/home/S1/sdp" if nth == 1 => (204, Value::Null),
            "GET /v5/sessions/home/S1/sdp" => (
                200,
                json!({ "exchangeResponse": json!({ "sdp": answer, "messageType": "answer" }).to_string() }),
            ),
            "POST /v5/sessions/home/S1/ice" => {
                let entries = parsed["candidates"].as_array().unwrap();
                let candidates: Vec<String> = entries
                    .iter()
                    .filter_map(|e| serde_json::from_str::<Value>(e.as_str().unwrap()).ok())
                    .map(|c| c["candidate"].as_str().unwrap().to_owned())
                    .collect();
                seen.send(Seen::ClientCandidates(candidates.len())).ok();
                remote.as_ref().unwrap().send(candidates).unwrap();
                (202, json!({}))
            }
            "GET /v5/sessions/home/S1/ice" if nth == 1 => (204, Value::Null),
            "GET /v5/sessions/home/S1/ice" => {
                let mut entries: Vec<_> = local
                    .iter()
                    .map(|c: &String| json!({ "candidate": format!("a={c}"), "sdpMid": "0" }))
                    .collect();
                entries.push(json!({ "candidate": "a=end-of-candidates" }));
                (200, json!({ "exchangeResponse": Value::Array(entries).to_string() }))
            }
            "POST /v5/sessions/home/S1/keepalive" => (200, json!({})),
            "DELETE /v5/sessions/home/S1" => {
                connected = false;
                polls.clear();
                seen.send(Seen::SessionEnded).ok();
                (202, json!({}))
            }
            other => panic!("unexpected request: {other}"),
        };
        let text = if status == 204 { String::new() } else { reply.to_string() };
        request.respond(tiny_http::Response::from_string(text).with_status_code(status)).ok();
    }
}

const PLAYOUT_DELAY: &str = "http://www.webrtc.org/experiments/rtp-hdrext/playout-delay";
/// str0m knows the extension, but can't send it. Under another name it lets us.
const NO_DELAY_ALIAS: &str = "urn:fake-xbox:no-playout-delay";

/// Asks for each picture to be shown at once, as consoles do.
#[derive(Debug)]
struct NoPlayoutDelay;

impl ExtensionSerializer for NoPlayoutDelay {
    fn write_to(&self, buf: &mut [u8], _: &ExtensionValues) -> usize {
        // The least and the most, 12 bits each.
        buf[..3].fill(0);
        3
    }

    fn parse_value(&self, _: &[u8], _: &mut ExtensionValues) -> bool {
        true
    }

    fn is_video(&self) -> bool {
        true
    }

    fn is_audio(&self) -> bool {
        false
    }
}

fn start_console(
    offer: &str,
    script: Arc<Script>,
    seen: Sender<Seen>,
) -> (String, String, Sender<Vec<String>>) {
    let mut rtc = Rtc::builder()
        .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
        .set_extension(9, Extension::with_serializer(NO_DELAY_ALIAS, NoPlayoutDelay))
        .build(Instant::now());
    let socket = UdpSocket::bind((script.ip(), 0)).unwrap();
    let candidate = Candidate::host(socket.local_addr().unwrap(), "udp").unwrap();
    let line = candidate.to_sdp_string();
    rtc.add_local_candidate(candidate);
    let offer = SdpOffer::from_sdp_string(&offer.replace(PLAYOUT_DELAY, NO_DELAY_ALIAS)).unwrap();
    let answer = rtc.sdp_api().accept_offer(offer).unwrap().to_sdp_string();
    let answer = answer.replace(NO_DELAY_ALIAS, PLAYOUT_DELAY);
    let (tx, candidates) = channel();
    std::thread::spawn(move || Console::new(rtc, socket, script, seen).run(candidates));
    (answer, line, tx)
}

struct Console {
    rtc: Rtc,
    socket: UdpSocket,
    script: Arc<Script>,
    seen: Sender<Seen>,
    audio: Option<Mid>,
    video: Option<Mid>,
    resent_types: Vec<u8>,
    labels: HashMap<ChannelId, String>,
    outbox: Vec<(ChannelId, bool, Vec<u8>)>,
    connected: bool,
    last_input: Instant,
    want_keyframe: bool,
    frame: u32,
    lost: u32,
    clip_started: Option<u32>,
    audio_sent: usize,
    heard: bool,
}

impl Console {
    fn new(rtc: Rtc, socket: UdpSocket, script: Arc<Script>, seen: Sender<Seen>) -> Self {
        Self {
            rtc,
            socket,
            script,
            seen,
            audio: None,
            video: None,
            resent_types: Vec::new(),
            labels: HashMap::new(),
            outbox: Vec::new(),
            connected: false,
            last_input: Instant::now(),
            want_keyframe: true,
            frame: 0,
            lost: 0,
            clip_started: None,
            audio_sent: 0,
            heard: false,
        }
    }

    fn run(mut self, candidates: Receiver<Vec<String>>) {
        for line in candidates.recv().unwrap() {
            self.poll();
            self.rtc.add_remote_candidate(Candidate::from_sdp_string(&line).unwrap());
        }
        let started = Instant::now();
        let mut buf = vec![0; 2048];
        let limit = if self.script.clip.is_some() { Duration::MAX } else { WAIT };
        while self.rtc.is_alive() && started.elapsed() < limit && !self.is_idle() {
            let deadline = self.poll();
            let next_frame = started + self.interval() * (self.frame + 1);
            let wait = deadline.min(next_frame).saturating_duration_since(Instant::now());
            self.socket.set_read_timeout(Some(wait.max(Duration::from_millis(1)))).unwrap();
            match self.socket.recv_from(&mut buf) {
                Ok((n, source)) => {
                    let receive = Receive {
                        proto: Protocol::Udp,
                        source,
                        destination: self.socket.local_addr().unwrap(),
                        contents: buf[..n].try_into().unwrap(),
                    };
                    self.rtc.handle_input(Input::Receive(Instant::now(), receive)).unwrap();
                }
                Err(_) => self.rtc.handle_input(Input::Timeout(Instant::now())).unwrap(),
            }
            self.poll();
            if Instant::now() >= next_frame {
                self.frame += 1;
                if self.connected {
                    self.send_media();
                }
            }
        }
    }

    fn is_idle(&self) -> bool {
        self.script.idle_limit.is_some_and(|limit| self.last_input.elapsed() > limit)
    }

    fn poll(&mut self) -> Instant {
        loop {
            match self.rtc.poll_output().unwrap() {
                Output::Timeout(at) => match self.outbox.pop() {
                    Some((id, binary, data)) => {
                        self.rtc.channel(id).unwrap().write(binary, &data).unwrap();
                    }
                    None => return at,
                },
                Output::Transmit(t) => {
                    // Only video packets are this big, and a frame has more of them than get lost
                    // here, so what's lost is always part of a single frame.
                    // RTP headers aren't encrypted.
                    let resent =
                        self.resent_types.contains(&(t.contents[1] & 0x7f)) && t.contents[0] >> 6 == 2;
                    if resent && !self.script.resend {
                        continue;
                    }
                    let due = self.script.skip_frame.is_some_and(|at| self.frame >= at);
                    if due && self.lost < 3 && !resent && t.contents.len() > 700 {
                        self.lost += 1;
                        self.seen.send(Seen::Lost).ok();
                    } else {
                        self.socket.send_to(&t.contents, t.destination).ok();
                    }
                }
                Output::Event(event) => self.event(event),
            }
        }
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Connected => {
                self.connected = true;
                self.last_input = Instant::now();
            }
            Event::MediaAdded(m) if m.kind == MediaKind::Audio => self.audio = Some(m.mid),
            Event::MediaAdded(m) => {
                self.video = Some(m.mid);
                let writer = self.rtc.writer(m.mid).unwrap();
                self.resent_types =
                    writer.payload_params().filter_map(|p| p.resend()).map(|pt| *pt).collect();
            }
            Event::MediaData(data) if self.audio == Some(data.mid) && !self.heard => {
                self.heard = true;
                self.seen.send(Seen::Voice).ok();
            }
            Event::KeyframeRequest(_) => {
                self.want_keyframe = true;
                self.seen.send(Seen::KeyframeRequest).ok();
            }
            Event::ChannelOpen(id, label) => {
                if label == "input" {
                    let mut size = vec![16, 0];
                    size.extend(720u32.to_le_bytes());
                    size.extend(1280u32.to_le_bytes());
                    self.outbox.push((id, true, size));
                    let rumble = [128, 0, 0, 0, 100, 50, 0, 0, 200, 0, 0, 0, 1];
                    self.outbox.push((id, true, rumble.to_vec()));
                }
                self.labels.insert(id, label);
            }
            Event::ChannelData(data) => {
                let channel = self.labels[&data.id].clone();
                if data.binary {
                    self.last_input = Instant::now();
                    self.seen.send(Seen::Input(data.data.to_vec())).ok();
                    return;
                }
                let text = String::from_utf8(data.data.to_vec()).unwrap();
                if text.contains("\"Handshake\"") {
                    self.outbox.push((data.id, false, br#"{"type":"HandshakeAck"}"#.to_vec()));
                }
                self.seen.send(Seen::Text { channel, text }).ok();
            }
            _ => {}
        }
    }

    fn send_media(&mut self) {
        if self.script.clip.is_some() {
            return self.send_clip();
        }
        let now = Instant::now();
        let n = u64::from(self.frame);
        let keyframe = std::mem::take(&mut self.want_keyframe);
        if let Some(mid) = self.video {
            // SPS + PPS + IDR, or one non-IDR slice big enough to need several packets.
            let mut data = Vec::new();
            if keyframe {
                data.extend([0, 0, 0, 1, 0x67, 0x4d, 0, 0x1f, 0xaa, 0, 0, 0, 1, 0x68, 0xee, 0x3c, 0x80]);
            }
            data.extend([0, 0, 0, 1, if keyframe { 0x65 } else { 0x41 }]);
            data.extend([21, 14, 7, 0].map(|shift| (self.frame >> shift) as u8 | 0x80));
            data.extend([0xab; 5000]);
            let writer = self.rtc.writer(mid).unwrap();
            let pt = writer.payload_params().find(|p| p.spec().codec == Codec::H264).unwrap().pt();
            writer.write(pt, now, MediaTime::from_90khz(n * 1500), data).unwrap();
            self.poll();
        }
        if let Some(mid) = self.audio {
            let writer = self.rtc.writer(mid).unwrap();
            let pt = writer.payload_params().find(|p| p.spec().codec == Codec::Opus).unwrap().pt();
            let time = MediaTime::new(n * 768, Frequency::FORTY_EIGHT_KHZ);
            writer.write(pt, now, time, vec![0xfc, 0xff, 0xfe]).unwrap();
            self.poll();
        }
    }

    fn interval(&self) -> Duration {
        self.script.clip.as_ref().map_or(Duration::from_millis(16), |c| Duration::from_secs(1) / c.fps)
    }

    /// Called for each picture.
    fn send_clip(&mut self) {
        let (now, script) = (Instant::now(), self.script.clone());
        let Some(clip) = &script.clip else { return };
        let started = *self.clip_started.get_or_insert(self.frame);
        let n = (self.frame - started) as usize;
        if let Some(mid) = self.video {
            let writer = self.rtc.writer(mid).unwrap();
            let pt = writer.payload_params().find(|p| p.spec().codec == Codec::H264).unwrap().pt();
            let picture = clip.video[n % clip.video.len()].clone();
            writer
                .write(pt, now, MediaTime::from_90khz(n as u64 * 90_000 / u64::from(clip.fps)), picture)
                .unwrap();
            self.poll();
        }
        let Some(mid) = self.audio.filter(|_| !clip.audio.is_empty()) else { return };
        // 50 packets a second.
        while self.audio_sent * clip.fps as usize <= n * 50 {
            let writer = self.rtc.writer(mid).unwrap();
            let pt = writer.payload_params().find(|p| p.spec().codec == Codec::Opus).unwrap().pt();
            let time = MediaTime::new(self.audio_sent as u64 * 960, Frequency::FORTY_EIGHT_KHZ);
            let packet = clip.audio[self.audio_sent % clip.audio.len()].clone();
            writer.write(pt, now, time, packet).unwrap();
            self.audio_sent += 1;
            self.poll();
        }
    }
}
