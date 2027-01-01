//! `rove xbox login`, `rove xbox consoles`, `rove xbox games <console id>`,
//! `rove xbox launch <console id> <game id>`, `rove xbox stream <console id> [file.h264]`

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;

use rove_core::{EndReason, Session, StreamEvent};
use rove_playstation::account::SignIn;
use rove_playstation::discovery::{Console, Power};
use rove_playstation::pairing::Pairing;
use rove_playstation::session::{self, Codec, Event};
use rove_playstation::Values;
use rove_xbox::api::Client;
use rove_xbox::auth::{Auth, Poll, Tokens};
use rove_xbox::games::{Endpoints, Remote};
use rove_xbox::signalling::StreamConfig;
use rove_xbox::stream::XboxSession;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "usage:
  rove xbox login                      sign in to a Microsoft account
  rove xbox logout                     forget the account
  rove xbox consoles                   list the account's consoles
  rove xbox friends                    list the account's friends and what they do
  rove xbox games <id>                 list what is installed on a console
  rove xbox launch <id> <game>         start a game on a console that is on
  rove xbox type <id> <text>           fill in the text box that is open on a console
  rove xbox off <id>                   turn a console off
  rove xbox stream <id> [file.h264]    show the stream in ffplay, or save the video
  rove playstation consoles            find the PlayStations on this network
  rove playstation login               sign in once, to find the account's number
  rove playstation pair <code> [address]
                                       pair with the PlayStation that shows the code
  rove playstation wake                wake the paired PlayStation
  rove playstation check [seconds]     open a session, keep it for a while and close it

Set RUST_LOG=debug for details.";

fn main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["xbox", "login"] => login(),
        ["xbox", "logout"] => token_path().and_then(|p| Ok(fs::remove_file(p)?)),
        ["xbox", "consoles"] => consoles(),
        ["xbox", "games", id] => games(id),
        ["xbox", "friends"] => friends(),
        ["xbox", "launch", id, game] => remote().and_then(|r| Ok(r.launch(id, game)?)),
        ["xbox", "type", id, text] => remote().and_then(|r| Ok(r.type_text(id, text)?)),
        ["xbox", "off", id] => remote().and_then(|r| Ok(r.turn_off(id)?)),
        ["xbox", "stream", id] => stream(id, None),
        ["xbox", "stream", id, file] => stream(id, Some(file)),
        ["playstation", "consoles"] => playstations(),
        ["playstation", "login"] => playstation_login(),
        ["playstation", "pair", code] => pair(code, None),
        ["playstation", "pair", code, address] => pair(code, Some(address)),
        ["playstation", "wake"] => playstation_wake().map(|_| ()),
        ["playstation", "check"] => playstation_check(20),
        ["playstation", "check", seconds] => seconds.parse().map_err(Into::into).and_then(playstation_check),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn playstations() -> Result<()> {
    let consoles = rove_playstation::discovery::find(Duration::from_secs(3))?;
    if consoles.is_empty() {
        println!("No PlayStation answered. It has to be on, or in rest mode and connected to the internet.");
    }
    for c in consoles {
        println!("{}  {:?}  {:?}  {}  {}", c.id, c.model, c.power, c.address, c.name);
    }
    Ok(())
}

fn playstation_values() -> Result<Values> {
    Ok(Values::read(&config_path("playstation-values.json")?)?)
}

fn playstation_login() -> Result<()> {
    let sign_in = SignIn::new(&playstation_values()?)?;
    println!("Open this page and sign in:\n\n{}\n", sign_in.page());
    println!("You end up on an almost empty page. Paste its whole address here and press Enter:");
    let mut address = String::new();
    std::io::stdin().read_line(&mut address)?;
    let account = sign_in.finish(&address)?;
    save_private(config_path("playstation-account")?, account.to_string().as_bytes())?;
    println!("Found the account's number. Next: rove playstation pair <code>");
    Ok(())
}

fn pair(code: &str, address: Option<&str>) -> Result<()> {
    let code = code.parse()?;
    let account = fs::read_to_string(config_path("playstation-account")?)
        .map_err(|_| "sign in first: rove playstation login")?
        .parse()?;
    let values = playstation_values()?;
    let address = match address {
        Some(address) => address.parse()?,
        None => match rove_playstation::discovery::find(Duration::from_secs(3))?.as_slice() {
            [console] => console.address,
            [] => return Err("no PlayStation answered".into()),
            _ => return Err("more than one PlayStation answered: give the address of one".into()),
        },
    };
    let new = rove_playstation::pairing::pair(address, account, code, &values)?;
    let mut all = pairings()?;
    println!("Paired with {}", new.name);
    all.retain(|pairing| pairing.id != new.id);
    all.push(new);
    save_private(config_path("playstation-consoles.json")?, &serde_json::to_vec(&all)?)
}

fn pairings() -> Result<Vec<Pairing>> {
    match fs::read(config_path("playstation-consoles.json")?) {
        Ok(text) => Ok(serde_json::from_slice(&text)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

fn playstation_wake() -> Result<(Console, Pairing)> {
    let pairings = pairings()?;
    if pairings.is_empty() {
        return Err("pair first: rove playstation pair <code>".into());
    }
    let (console, pairing) = rove_playstation::discovery::find(Duration::from_secs(3))?
        .into_iter()
        .find_map(|c| pairings.iter().find(|p| p.id == c.id).map(|p| (c, p.clone())))
        .ok_or("the paired PlayStation didn't answer")?;
    if console.power == Power::On {
        println!("{} is on", console.name);
        return Ok((console, pairing));
    }
    println!("Waking {}", console.name);
    let console = rove_playstation::wake::wake(console.address, &pairing)?;
    println!("{} is on", console.name);
    Ok((console, pairing))
}

fn playstation_check(seconds: u64) -> Result<()> {
    let values = playstation_values()?;
    let (console, pairing) = playstation_wake()?;
    let mut session = session::Session::open(console.address, &pairing, Codec::H264, &values)?;
    println!("Connected");
    let controls = session.controls();
    while let Some(event) = session.next_event()? {
        match event {
            Event::Ready(_) => {
                println!("The session is ready. Closing it in {seconds} seconds");
                let controls = controls.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(seconds));
                    controls.close();
                });
            }
            Event::PinWanted { wrong } => {
                println!("{}", if wrong { "Wrong PIN. Try again:" } else { "The account's PIN:" });
                let controls = controls.clone();
                std::thread::spawn(move || {
                    let mut pin = String::new();
                    if std::io::stdin().read_line(&mut pin).is_ok() {
                        if let Err(e) = controls.answer_pin(pin.trim()) {
                            eprintln!("error: {e}");
                        }
                    }
                });
            }
            Event::Hidden(hidden) => println!("Picture {}", if hidden { "hidden" } else { "shown" }),
        }
    }
    println!("Closed");
    Ok(())
}

fn token_path() -> Result<PathBuf> {
    config_path("xbox-account.json")
}

fn config_path(name: &str) -> Result<PathBuf> {
    let home =
        std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).ok_or("no home directory")?;
    Ok(PathBuf::from(home).join(".config/rove").join(name))
}

fn save(tokens: &Tokens) -> Result<()> {
    save_private(token_path()?, &serde_json::to_vec(tokens)?)
}

fn save_private(path: PathBuf, data: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().unwrap())?;
    let new = path.with_extension("new");
    fs::remove_file(&new).ok();
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&new)?.write_all(data)?;
    Ok(fs::rename(new, path)?)
}

fn login() -> Result<()> {
    let auth = Auth::default();
    let code = auth.start()?;
    println!("Open {} and enter {}", code.verification_uri, code.user_code);
    let mut interval = code.interval();
    loop {
        std::thread::sleep(interval);
        match auth.poll(&code)? {
            Poll::Pending => {}
            Poll::SlowDown => interval += Duration::from_secs(5),
            Poll::SignedIn(tokens) => {
                save(&tokens)?;
                println!("Signed in.");
                return Ok(());
            }
        }
    }
}

fn tokens(auth: &Auth) -> Result<Tokens> {
    let stored = fs::read(token_path()?).map_err(|_| "not signed in: run `rove xbox login`")?;
    let mut tokens: Tokens = serde_json::from_slice(&stored)?;
    if !tokens.is_fresh() {
        tokens = auth.refresh(&tokens)?;
        save(&tokens)?;
    }
    Ok(tokens)
}

fn remote() -> Result<Remote> {
    let auth = Auth::default();
    Ok(Remote::new(Endpoints::default(), auth.live_authorization(&tokens(&auth)?)?))
}

fn games(id: &str) -> Result<()> {
    for game in remote()?.games(id)? {
        let played = game.last_played.as_deref().and_then(|t| t.get(..10)).unwrap_or("-");
        let image = game.image.as_deref().unwrap_or("no picture");
        println!("{}  {:?}  {played:10}  {}  {image}", game.id, game.kind, game.name);
    }
    Ok(())
}

fn friends() -> Result<()> {
    for friend in remote()?.friends()? {
        let state = if friend.online { "online " } else { "offline" };
        let image = friend.image.as_deref().unwrap_or("no picture");
        println!("{state}  {}  {}  {image}", friend.gamertag, friend.activity);
    }
    Ok(())
}

fn sign_in() -> Result<(Auth, Tokens, Client)> {
    let auth = Auth::default();
    let tokens = tokens(&auth)?;
    let client = Client::sign_in(&auth.streaming_token(&tokens)?)?;
    Ok((auth, tokens, client))
}

fn consoles() -> Result<()> {
    let consoles = sign_in()?.2.consoles()?;
    if consoles.is_empty() {
        println!("No consoles. Turn on Settings > Devices & connections > Remote features on the Xbox.");
    }
    for c in consoles {
        println!("{}  {}  {}  {}", c.id, c.name, c.console_type, c.power_state);
    }
    Ok(())
}

fn stream(id: &str, file: Option<&str>) -> Result<()> {
    let (auth, tokens, client) = sign_in()?;
    let mut player = None;
    let mut out: Box<dyn Write> = match file {
        Some(file) => Box::new(fs::File::create(file)?),
        None => {
            let mut child = Command::new("ffplay")
                .args(["-autoexit", "-loglevel", "error", "-fflags", "nobuffer", "-flags", "low_delay"])
                .args(["-probesize", "32768", "-f", "h264", "-i", "-"])
                .stdin(Stdio::piped())
                .spawn()
                .map_err(|e| format!("couldn't start ffplay ({e}); give a file name to save instead"))?;
            let stdin = child.stdin.take().ok_or("ffplay has no input")?;
            player = Some(child);
            Box::new(stdin)
        }
    };
    let (tx, events) = channel();
    let session = Arc::new(XboxSession::start(
        client,
        id.to_owned(),
        StreamConfig::default(),
        Box::new(move || auth.console_transfer_token(&tokens)),
        move |event| {
            tx.send(event).ok();
        },
    )?);
    // Stopping only asks. The loop below runs until the session has ended, because the console
    // stays reserved if we exit before telling it. A second Ctrl-C doesn't wait.
    let interrupted = AtomicBool::new(false);
    let on_interrupt = session.clone();
    ctrlc::set_handler(move || {
        if interrupted.swap(true, Ordering::Relaxed) {
            std::process::exit(130);
        }
        on_interrupt.stop();
    })?;
    let mut result = Ok(());
    for event in events {
        match event {
            StreamEvent::Video(frame) => {
                // The player's window was closed.
                if out.write_all(&frame.data).is_err() {
                    session.stop();
                }
            }
            StreamEvent::State(state) => eprintln!("{state:?}"),
            StreamEvent::VideoSize { width, height } => eprintln!("{width}x{height}"),
            StreamEvent::Stats(s) => eprintln!(
                "{:.0} fps, {:.1} Mbit/s, {} frames held back, {} ms round trip",
                s.fps,
                s.video_kbps / 1000.0,
                s.frames_dropped,
                s.round_trip_ms.map_or("?".into(), |ms| format!("{ms:.0}"))
            ),
            StreamEvent::Ended(EndReason::Failed(message)) => result = Err(message.into()),
            StreamEvent::Ended(reason) => eprintln!("{reason:?}"),
            StreamEvent::Audio(_) | StreamEvent::Rumble(_) => {}
        }
    }
    drop(out);
    if let Some(mut player) = player {
        player.wait()?;
    }
    result
}
