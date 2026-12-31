//! Serves a fake Xbox until interrupted: `fake-xbox [address] [port] [fps] [size | recording.h264]`

use std::net::IpAddr;
use std::time::Duration;

use fake_xbox::{Clip, Fake, Script, Seen};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let mut args = std::env::args().skip(1);
    let address: IpAddr = args.next().as_deref().unwrap_or("127.0.0.1").parse()?;
    let port = args.next().as_deref().unwrap_or("7780").parse()?;
    let fps = args.next().as_deref().unwrap_or("60").parse()?;
    let size = args.next().unwrap_or("1280x720".into());
    let dir = std::env::temp_dir();
    let clip = if size.ends_with(".h264") {
        Clip::recording(&dir, size.as_ref(), fps)?
    } else {
        Clip::test_pattern(&dir, &size, fps)?
    };
    println!("{} pictures, {} audio packets", clip.video.len(), clip.audio.len());
    let more_games = std::env::var("FAKE_GAMES").map_or(Ok(0), |n| n.parse())?;
    let idle_limit = std::env::var("FAKE_IDLE").map_or(Ok(57), |n| n.parse())?;
    let fake = Fake::start(Script {
        clip: Some(clip),
        address: Some(address),
        port,
        more_games,
        idle_limit: Some(Duration::from_secs(idle_limit)),
        resend: true,
        ..Default::default()
    });
    println!("listening on {}", fake.base);
    let mut inputs = 0u64;
    loop {
        match fake.next()? {
            Seen::Input(report) if report[0] & 2 != 0 => {
                inputs += 1;
                println!("gamepad report {inputs}: {:02x?}", &report[15..]);
            }
            Seen::Input(_) => {}
            Seen::Offer(_) => println!("offer"),
            Seen::Text { channel, text } => println!("{channel}: {text}"),
            seen => println!("{seen:?}"),
        }
    }
}
