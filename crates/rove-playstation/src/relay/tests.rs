use std::net::Ipv4Addr;

use rove_core::{AudioPacket, Rumble, VideoCodec, VideoFrame};
use str0m::media::{Direction, KeyframeRequestKind};

use super::*;

const PICTURE: &[u8] = b"\0\0\0\x01\x67\x4d\0\x1f\xaa\0\0\0\x01\x68\xee\x3c\x80\0\0\0\x01\x65\x88picture";
const H265_PICTURE: &[u8] =
    b"\0\0\0\x01\x40\x01\x0c\x01\0\0\0\x01\x42\x01\x01\x01\0\0\0\x01\x44\x01\xc1\0\0\0\x01\x26\x01picture";

#[derive(Debug, PartialEq)]
enum Seen {
    Connected,
    Video(Vec<u8>, u64),
    Audio(Vec<u8>),
    Text(String),
    Gone,
}

fn player(wanted: Sender<()>) -> (Relay, Receiver<Seen>) {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let local = socket.local_addr().unwrap();
    let mut rtc = Rtc::builder()
        .set_crypto_provider(Arc::new(str0m::crypto::from_feature_flags()))
        .build(Instant::now());
    let own = Candidate::host(local, "udp").unwrap();
    let line = own.to_sdp_string();
    rtc.add_local_candidate(own);
    let mut change = rtc.sdp_api();
    change.add_media(MediaKind::Audio, Direction::RecvOnly, None, None, None);
    let video = change.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
    change.add_channel("events".into());
    let (offer, pending) = change.apply().unwrap();
    let want = move || {
        wanted.send(()).ok();
    };
    let (relay, answer) =
        Relay::answer(Ipv4Addr::LOCALHOST.into(), &offer.to_sdp_string(), &[line], want).unwrap();
    let answer_sdp = str0m::change::SdpAnswer::from_sdp_string(&answer.sdp).unwrap();
    rtc.sdp_api().accept_answer(pending, answer_sdp).unwrap();
    rtc.add_remote_candidate(Candidate::from_sdp_string(&answer.candidates[0]).unwrap());
    let (tell, seen) = channel();
    std::thread::spawn(move || {
        let mut data = vec![0; 2048];
        let mut asked = false;
        while rtc.is_alive() {
            let at = loop {
                match rtc.poll_output().unwrap() {
                    Output::Timeout(at) => break at,
                    Output::Transmit(packet) => {
                        socket.send_to(&packet.contents, packet.destination).ok();
                    }
                    Output::Event(Event::ChannelOpen(..)) => tell.send(Seen::Connected).unwrap(),
                    Output::Event(Event::ChannelData(data)) => {
                        tell.send(Seen::Text(String::from_utf8(data.data.to_vec()).unwrap())).unwrap();
                    }
                    Output::Event(Event::MediaData(media)) if media.mid == video => {
                        let time = (media.time.as_seconds() * 1000.0).round() as u64;
                        tell.send(Seen::Video(media.data.to_vec(), time)).unwrap();
                        if !asked {
                            asked = true;
                            let mut writer = rtc.writer(video).unwrap();
                            writer.request_keyframe(None, KeyframeRequestKind::Pli).unwrap();
                        }
                    }
                    Output::Event(Event::MediaData(media)) => {
                        tell.send(Seen::Audio(media.data.to_vec())).unwrap();
                    }
                    Output::Event(_) => {}
                }
            };
            let wait = at.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            socket.set_read_timeout(Some(wait)).unwrap();
            let now = Instant::now;
            match socket.recv_from(&mut data) {
                Ok((length, source)) => {
                    let contents = data[..length].try_into().unwrap();
                    let receive = Receive { proto: Protocol::Udp, source, destination: local, contents };
                    rtc.handle_input(Input::Receive(now(), receive)).unwrap();
                }
                Err(_) => rtc.handle_input(Input::Timeout(now())).unwrap(),
            }
        }
        tell.send(Seen::Gone).ok();
    });
    (relay, seen)
}

#[test]
fn passes_h264_on() {
    passes_a_stream_on(VideoCodec::H264, PICTURE);
}

#[test]
fn passes_h265_on() {
    passes_a_stream_on(VideoCodec::H265, H265_PICTURE);
}

fn passes_a_stream_on(codec: VideoCodec, picture: &'static [u8]) {
    let (wanted, asked) = channel();
    let (relay, seen) = player(wanted);
    let wait = || seen.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(wait(), Seen::Connected);
    asked.recv_timeout(Duration::from_secs(5)).unwrap();
    for i in 0..3 {
        relay.send(StreamEvent::Video(VideoFrame {
            codec,
            data: picture.into(),
            timestamp_us: 1_000_000 + i * 20_000,
            keyframe: true,
            received_at: Instant::now(),
        }));
    }
    let mut pictures = Vec::new();
    while pictures.len() < 2 {
        if let Seen::Video(data, time) = wait() {
            assert!(data.ends_with(&picture[picture.len() - 9..]));
            pictures.push(time);
        }
    }
    assert_eq!(pictures[1] - pictures[0], 20);
    asked.recv_timeout(Duration::from_secs(5)).unwrap();
    let sound = AudioPacket { data: b"opus"[..].into(), timestamp_us: 10_000, contiguous: true };
    relay.send(StreamEvent::Audio(sound));
    while !matches!(wait(), Seen::Audio(data) if data == b"opus") {}
    relay.send(StreamEvent::Rumble(Rumble { low_frequency: 0.5, ..Default::default() }));
    while !matches!(wait(), Seen::Text(text) if text.contains("\"lowFrequency\":0.5")) {}
    relay.send(StreamEvent::Ended(EndReason::Failed("bye".into())));
    while !matches!(wait(), Seen::Text(text) if text.contains("\"message\":\"bye\",\"turnedOff\":false")) {}
}
