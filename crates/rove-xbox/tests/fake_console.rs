//! Runs the whole client against a local stand-in for Microsoft's services and the console.

use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use fake_xbox::{Fake, Script, Seen};
use rove_core::{Buttons, EndReason, GamepadState, Session, SessionState, StreamEvent};
use rove_xbox::api::Client;
use rove_xbox::auth::{Auth, AuthEndpoints, Poll};
use rove_xbox::games::{Endpoints, Kind, Remote};
use rove_xbox::signalling::StreamConfig;
use rove_xbox::stream::XboxSession;
use rove_xbox::Error;

const WAIT: Duration = Duration::from_secs(8);

fn config() -> StreamConfig {
    StreamConfig {
        stun_server: None,
        poll_interval: Duration::from_millis(20),
        include_loopback: true,
        small_picture: true,
        max_kbps: Some(6000),
        ..Default::default()
    }
}

fn auth(fake: &Fake) -> Auth {
    Auth::new(AuthEndpoints::at(&fake.base))
}

struct Player {
    session: XboxSession,
    events: Receiver<StreamEvent>,
}

fn play(fake: &Fake) -> Player {
    let auth = auth(fake);
    let code = auth.start().unwrap();
    assert_eq!(code.user_code, "ABCD1234");
    assert!(matches!(auth.poll(&code).unwrap(), Poll::Pending));
    let Poll::SignedIn(tokens) = auth.poll(&code).unwrap() else { panic!() };
    let client =
        Client::sign_in_at(&format!("{}/v2/login/user", fake.base), &auth.streaming_token(&tokens).unwrap())
            .unwrap();
    let consoles = client.consoles().unwrap();
    assert_eq!((consoles[0].name.as_str(), consoles[0].id.as_str()), ("Den", "F4001"));

    let (tx, events) = channel();
    let session = XboxSession::start(
        client,
        consoles[0].id.clone(),
        config(),
        Box::new(move || auth.console_transfer_token(&tokens)),
        move |event| {
            tx.send(event).ok();
        },
    )
    .unwrap();
    Player { session, events }
}

impl Player {
    fn wait_for<T>(&self, what: &str, mut pick: impl FnMut(StreamEvent) -> Option<T>) -> T {
        let deadline = Instant::now() + WAIT;
        loop {
            match self.events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(StreamEvent::Ended(reason)) => match pick(StreamEvent::Ended(reason.clone())) {
                    Some(found) => return found,
                    None => panic!("ended ({reason:?}) before {what}"),
                },
                Ok(event) => {
                    if let Some(found) = pick(event) {
                        return found;
                    }
                }
                Err(_) => panic!("never got {what}"),
            }
        }
    }

    fn ended(&self) -> EndReason {
        self.wait_for("the end", |e| if let StreamEvent::Ended(r) = e { Some(r) } else { None })
    }
}

#[test]
fn streams_from_sign_in_to_stop() {
    let _ = env_logger::builder().is_test(true).try_init();
    let fake = Fake::start(Script::default());
    let player = play(&fake);
    // Sent before the connection is up: it must not get lost.
    player.session.send_gamepad(GamepadState { buttons: Buttons::A, left_y: 1.0, ..Default::default() });

    let os = fake.wait_for("a session", |s| if let Seen::Play { os } = s { Some(os) } else { None });
    assert_eq!(os, "android", "for a small picture");
    assert_eq!(
        fake.wait_for("a transfer token", |s| match s {
            Seen::TransferToken(t) => Some(t),
            _ => None,
        }),
        "transfer"
    );
    let offer = fake.wait_for("an offer", |s| if let Seen::Offer(o) = s { Some(o) } else { None });
    for expected in
        ["a=mid:0", "a=mid:1", "a=mid:2", "m=application", "a=rtpmap:102 H264/90000", "transport-wide-cc"]
    {
        assert!(offer.contains(expected), "no {expected} in:\n{offer}");
    }
    assert_eq!(offer.matches("b=AS:6000\r\n").count(), 1);
    assert!(
        fake.wait_for("candidates", |s| if let Seen::ClientCandidates(n) = s { Some(n) } else { None }) > 0
    );

    player.wait_for("streaming", |e| matches!(e, StreamEvent::State(SessionState::Streaming)).then_some(()));
    let (mut frames, mut audio, mut size, mut rumble, mut stats) = (0, 0, None, None, None);
    while frames < 30 || audio < 30 || size.is_none() || rumble.is_none() || stats.is_none() {
        player.wait_for("media", |e| {
            match e {
                StreamEvent::Video(f) => {
                    assert_eq!(f.data[..4], [0, 0, 0, 1], "Annex B");
                    assert!(f.data.len() > 5000);
                    assert!(frames > 0 || f.keyframe, "starts with a keyframe");
                    frames += 1;
                }
                StreamEvent::Audio(p) => {
                    assert_eq!(p.data[..], [0xfc, 0xff, 0xfe]);
                    audio += 1;
                }
                StreamEvent::VideoSize { width, height } => size = Some((width, height)),
                StreamEvent::Rumble(r) => rumble = Some((r.low_frequency, r.high_frequency, r.duration_ms)),
                StreamEvent::Stats(s) if s.frames_received > 0 => stats = Some(s),
                _ => {}
            }
            Some(())
        });
    }
    assert_eq!(size, Some((1280, 720)));
    assert_eq!(rumble, Some((1.0, 0.5, 200)));
    assert!(stats.unwrap().fps > 10.0, "{stats:?}");

    // The console saw the introduction, the early gamepad state and frame timings.
    let (mut texts, mut pad, mut timing) = (Vec::new(), false, false);
    while !(pad && timing && texts.len() >= 9) {
        fake.wait_for("setup messages and input", |s| {
            match s {
                Seen::Text { channel, text } => texts.push((channel, text)),
                Seen::Input(r) if r[0] == 2 => {
                    assert_eq!(r[16..18], 0x10u16.to_le_bytes(), "A is held");
                    pad = true;
                }
                Seen::Input(r) if r[0] == 1 => timing = true,
                _ => {}
            }
            Some(())
        });
    }
    let position = |needle: &str| texts.iter().position(|(_, t)| t.contains(needle)).expect(needle);
    assert_eq!(position("\"Handshake\""), 0);
    assert_eq!(texts[position("authorizationRequest")].0, "control");
    assert!(position("gamepadChanged") > position("authorizationRequest"));
    assert_eq!(texts[position("dimensionschanged")].0, "message");

    player.session.stop();
    assert_eq!(player.ended(), EndReason::Stopped);
    fake.wait_for("the session's end", |s| (s == Seen::SessionEnded).then_some(()));
}

/// The frame's number in the fake console's video.
fn frame_number(f: &rove_core::VideoFrame) -> u32 {
    // The console sets the top bits, to keep start codes out of the data.
    let at = if f.keyframe { 22 } else { 5 };
    f.data[at..at + 4].iter().fold(0, |n, b| n << 7 | u32::from(b & 0x7f))
}

/// Plays past frame 90, and returns the first frame after a gap if there was one.
fn play_past_the_loss(player: &Player) -> Option<rove_core::VideoFrame> {
    let mut last = None;
    player.wait_for("frame 180", |e| {
        let StreamEvent::Video(f) = e else { return None };
        let n = frame_number(&f);
        let gap = last.is_some_and(|l| n != l + 1);
        last = Some(n);
        if gap {
            Some(Some(f))
        } else {
            (n > 180).then_some(None)
        }
    })
}

#[test]
fn a_lost_frame_asks_for_a_keyframe_and_hides_the_damage() {
    let fake = Fake::start(Script { skip_frame: Some(90), ..Default::default() });
    let player = play(&fake);
    let resumed = play_past_the_loss(&player).expect("a gap");
    assert!(resumed.keyframe, "the first picture after the gap must decode on its own");
    fake.wait_for("a keyframe request", |s| (s == Seen::KeyframeRequest).then_some(()));
}

#[test]
fn a_resent_frame_leaves_no_gap() {
    let fake = Fake::start(Script { skip_frame: Some(90), resend: true, ..Default::default() });
    let player = play(&fake);
    assert!(play_past_the_loss(&player).is_none());
    fake.wait_for("a loss", |s| (s == Seen::Lost).then_some(()));
}

#[test]
fn reports_why_a_console_failed() {
    let fake = Fake::start(Script { fail: Some("console is busy"), ..Default::default() });
    let player = play(&fake);
    let EndReason::Failed(message) = player.ended() else { panic!() };
    assert!(message.contains("E1: console is busy"), "{message}");
    fake.wait_for("the session's end", |s| (s == Seen::SessionEnded).then_some(()));
}

#[test]
fn stopping_while_the_console_wakes_is_quick() {
    let fake = Fake::start(Script::default());
    let player = play(&fake);
    let at = Instant::now();
    player.session.stop();
    assert_eq!(player.ended(), EndReason::Stopped);
    assert!(at.elapsed() < Duration::from_secs(2));
}

#[test]
fn explains_accounts_without_an_xbox_profile() {
    let fake = Fake::start(Script { xsts_error: Some(2148916233), ..Default::default() });
    let auth = auth(&fake);
    let code = auth.start().unwrap();
    auth.poll(&code).unwrap();
    let Poll::SignedIn(tokens) = auth.poll(&code).unwrap() else { panic!() };
    assert!(tokens.is_fresh());
    assert!(!format!("{tokens:?}").contains("rt"), "tokens stay out of debug output");
    let error = auth.streaming_token(&tokens).unwrap_err();
    assert!(error.to_string().contains("no Xbox profile"), "{error}");
    // The third use of the token endpoint: the refresh token has been revoked.
    assert!(matches!(auth.refresh(&tokens), Err(Error::SignedOut)));
}

#[test]
fn lists_friends_and_starts_games() {
    let fake = Fake::start(Script::default());
    let auth = auth(&fake);
    let code = auth.start().unwrap();
    auth.poll(&code).unwrap();
    let Poll::SignedIn(tokens) = auth.poll(&code).unwrap() else { panic!() };
    let remote = Remote::new(Endpoints::at(&fake.base), auth.live_authorization(&tokens).unwrap());

    let games = remote.games("F4001").unwrap();
    let names: Vec<_> = games.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(names[..3], ["Night Circuit", "Minecraft", "Ember Vale"]);
    assert_eq!((names.len(), games[6].kind), (7, Kind::App), "without add-ons, and apps last");
    assert!(games[1].image.as_ref().unwrap().starts_with("https://store-images"));
    assert_eq!(games[0].image, None);

    let friends = remote.friends().unwrap();
    let names: Vec<_> = friends.iter().map(|f| (f.gamertag.as_str(), f.online)).collect();
    assert_eq!(names, [("Otter#42", true), ("Maple", true), ("Zed", false), ("Birch", false)]);
    assert_eq!((friends[0].activity.as_str(), friends[0].image.as_ref()), ("Night Circuit", None));

    remote.launch("F4001", &games[1].id).unwrap();
    fake.wait_for("the game", |seen| match seen {
        Seen::Launch { console, game } => {
            assert_eq!((console.as_str(), game.as_str()), ("F4001", "9NBLGGH537BL"));
            Some(())
        }
        _ => None,
    });
    remote.type_text("F4001", "halo \"3\"").unwrap();
    remote.turn_off("F4001").unwrap();
    let command = || {
        fake.wait_for("a command", |seen| match seen {
            Seen::Command { name, parameters } => Some((name, parameters)),
            _ => None,
        })
    };
    assert_eq!(command(), ("InjectString".into(), r#"{"replacementString":"halo \"3\""}"#.into()));
    assert_eq!(command(), ("TurnOff".into(), "{}".into()));
    assert!(matches!(remote.launch("F4001", "nope"), Err(Error::Refused(m)) if m == "AppNotInstalled"));
}
