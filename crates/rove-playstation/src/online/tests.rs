use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

use serde_json::json;

use super::limit::{MOST, WINDOW};
use super::*;

const NOW: u64 = 1_800_000_000;

struct Server {
    places: Places,
    seen: Arc<Mutex<Vec<String>>>,
}

fn server(answer: impl Fn(&str) -> (u16, Value) + Send + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let mut client = client.unwrap();
            let (mut text, mut part) = (String::new(), [0; 4096]);
            loop {
                let length = client.read(&mut part).unwrap();
                text += std::str::from_utf8(&part[..length]).unwrap();
                let Some((head, body)) = text.split_once("\r\n\r\n") else { continue };
                let wanted = head
                    .to_lowercase()
                    .split_once("content-length: ")
                    .map_or(0, |(_, rest)| rest.lines().next().unwrap().trim().parse::<usize>().unwrap());
                if body.len() >= wanted {
                    break;
                }
            }
            let (status, body) = answer(&text);
            lock(&log).push(text);
            let body = body.to_string();
            write!(
                client,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nX-RateLimit-Next-Available: {}\r\n\
                 Connection: close\r\n\r\n{body}",
                body.len(),
                NOW + 120
            )
            .unwrap();
        }
    });
    Server { places: Places { accounts: address.clone(), service: address }, seen }
}

fn values() -> Values {
    let app = App {
        client_id: "test-id".into(),
        client_secret: "test-secret".into(),
        redirect: "test.app://done".into(),
    };
    Values { phone_app: Some(app), ..crate::values::made_up() }
}

fn folder() -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("rove-online-{}-{count}", std::process::id()));
    std::fs::remove_dir_all(&path).ok();
    std::fs::create_dir(&path).unwrap();
    path
}

fn online(server: &Server) -> Online {
    online_in(server, &folder())
}

fn online_in(server: &Server, dir: &Path) -> Online {
    let tokens = Tokens { access: "first".into(), access_until: NOW + 3600, refresh: "again".into() };
    Online::new(&values(), server.places.clone(), tokens, dir, Box::new(|_| {})).unwrap()
}

fn requests(server: &Server) -> Vec<String> {
    let first_line = |text: &String| text.split(' ').nth(1).unwrap().to_owned();
    lock(&server.seen).iter().map(first_line).collect()
}

fn answer(request: &str) -> (u16, Value) {
    let path = request.split(' ').nth(1).unwrap();
    let body = if path.contains("/me/friends") {
        json!({ "friends": ["11", "22", "33"] })
    } else if path.contains("/profiles") {
        json!({ "profiles": [
            { "onlineId": "zoe", "avatars": [{ "size": "l", "url": "http://a.example/z.png" }] },
            { "onlineId": "Abe", "avatars": [] },
            { "onlineId": "mia", "avatars": [{ "size": "s", "url": "https://a.example/m.png" }] },
        ] })
    } else if path.contains("/basicPresences") {
        json!({ "basicPresences": [
            {
                "accountId": "11",
                "primaryPlatformInfo": { "onlineStatus": "online" },
                "gameTitleInfoList": [{ "titleName": "A Game" }],
            },
            {
                "accountId": "22",
                "primaryPlatformInfo": {
                    "onlineStatus": "offline", "lastOnlineDate": "2027-01-15T06:00:00.123Z",
                },
            },
        ] })
    } else if path.contains("/catalog/") {
        if path.contains("N_00") {
            return (404, json!({}));
        }
        json!([{ "media": { "images": [
            { "type": "SCREENSHOT", "url": "https://a.example/screen.png" },
            { "type": "MASTER", "url": "https://a.example/square.png" },
        ] } }])
    } else if path.contains("/clients") {
        json!({ "clients": [{
            "device": { "name": "Living room" },
            "systemData": { "installedTitles": { "titles": [
                { "comment": "Video", "npTitleId": "V_00", "displayLocationSpace": "media" },
                { "comment": "Never played", "npTitleId": "N_00", "displayLocationSpace": "game" },
                {
                    "comment": "Newer", "npTitleId": "B5_00", "conceptId": "7",
                    "displayLocationSpace": "game",
                },
                { "comment": "Older", "npTitleId": "A_00", "displayLocationSpace": "game" },
            ] } },
        }] })
    } else {
        json!({ "titles": [
            {
                "titleId": "B4_00", "name": "Newer", "concept": { "id": 7 },
                "imageUrl": "https://a.example/b.png", "lastPlayedDateTime": "2026-12-02T00:00:00Z",
            },
            { "titleId": "A_00", "name": "Older", "lastPlayedDateTime": "2026-12-01T00:00:00Z" },
            { "titleId": "G_00", "name": "Deleted", "lastPlayedDateTime": "2026-12-03T00:00:00Z" },
        ] })
    };
    (200, body)
}

#[test]
fn signs_in() {
    let server = server(|_| (200, json!({ "access_token": "a", "expires_in": 3600, "refresh_token": "r" })));
    let sign_in = OnlineSignIn::new(&values(), server.places.clone()).unwrap();
    assert!(sign_in.page().contains("redirect_uri=test.app%3A%2F%2Fdone&response_type=code"));
    let tokens = sign_in.finish("test.app://done?code=v3.x&cid=1").unwrap();
    assert_eq!((&*tokens.access, &*tokens.refresh), ("a", "r"));
    let request = lock(&server.seen)[0].clone();
    assert!(request.contains("grant_type=authorization_code&code=v3.x"));
    assert!(request.contains(&BASE64_STANDARD.encode("test-id:test-secret")));
}

#[test]
fn lists_friends_and_remembers_them() {
    let server = server(answer);
    let online = online(&server);
    let friends = online.friends_at(NOW).unwrap();
    let shown: Vec<_> = friends.iter().map(|f| (&*f.gamertag, f.online, &*f.activity)).collect();
    assert_eq!(shown, [("zoe", true, "A Game"), ("Abe", false, "Last seen 2 hours ago"), ("mia", false, "")]);
    assert_eq!(friends[0].image.as_deref(), Some("https://a.example/z.png"));
    assert_eq!(requests(&server).len(), 3);
    online.friends_at(NOW + 30).unwrap();
    assert_eq!(requests(&server).len(), 3);
    online.friends_at(NOW + 60).unwrap();
    assert_eq!(requests(&server).len(), 4);
    for second in (90..WINDOW).step_by(30) {
        online.friends_at(NOW + second).unwrap();
    }
    assert!(requests(&server).len() <= 20, "{}", requests(&server).len());
}

#[test]
fn lists_what_is_installed() {
    let server = server(answer);
    let online = online(&server);
    let games = online.games_at("Living room", NOW, GAMES_LAST).unwrap();
    let shown: Vec<_> = games.iter().map(|g| (&*g.name, g.kind, g.image.is_some())).collect();
    assert_eq!(
        shown,
        [
            ("Newer", Kind::Game, true),
            ("Older", Kind::Game, false),
            ("Never played", Kind::Game, false),
            ("Video", Kind::App, false),
        ]
    );
    online.games_at("Living room", NOW + 200, GAMES_LAST).unwrap();
    assert_eq!(requests(&server).len(), 2);
    online.games_at("Living room", NOW + 200, GAMES_LAST_AT_LEAST).unwrap();
    assert_eq!(requests(&server).len(), 4);
}

#[test]
fn keeps_the_lists_until_signing_out() {
    let (server, dir) = (server(answer), folder());
    let first = online_in(&server, &dir);
    let (friends, games) =
        (first.friends_at(NOW).unwrap(), first.games_at("Living room", NOW, GAMES_LAST).unwrap());
    assert_eq!(requests(&server).len(), 5);
    let second = online_in(&server, &dir);
    assert_eq!(second.friends_at(NOW + 120).unwrap(), friends);
    assert_eq!(second.games_at("Living room", NOW + 120, GAMES_LAST).unwrap(), games);
    assert_eq!(requests(&server).len(), 6);
    Online::forget(&dir);
    let third = online_in(&server, &dir);
    third.games_at("Living room", NOW + 120, GAMES_LAST).unwrap();
    assert_eq!(requests(&server).len(), 8);
}

#[test]
fn finds_missing_art_once() {
    let server = server(answer);
    let online = online(&server);
    let pictures = |games: &[Game]| -> Vec<(String, bool)> {
        games.iter().map(|game| (game.name.clone(), game.image.is_some())).collect()
    };
    let games = online.find_art_at("Living room", NOW).unwrap();
    let wanted = [("Newer", true), ("Older", true), ("Never played", false), ("Video", true)];
    assert_eq!(pictures(&games), wanted.map(|(name, found)| (name.to_owned(), found)));
    assert_eq!(games[1].image.as_deref(), Some("https://a.example/square.png"));
    assert_eq!(requests(&server).len(), 5);
    assert_eq!(online.find_art_at("Living room", NOW + 10).unwrap(), games);
    assert_eq!(requests(&server).len(), 5);
}

#[test]
fn leaves_requests_for_the_rest() {
    let server = server(answer);
    let online = online(&server);
    for _ in 0..MOST - LEFT_FOR_OTHERS {
        online.get("x", NOW).unwrap();
    }
    online.find_art_at("Living room", NOW).unwrap();
    assert_eq!(requests(&server).len(), MOST - LEFT_FOR_OTHERS + 2);
}

#[test]
fn never_asks_more_than_the_limit() {
    let server = server(answer);
    let online = online(&server);
    for i in 0..MOST {
        online.get("x", NOW + i as u64).unwrap();
    }
    let later = NOW + MOST as u64;
    assert!(matches!(online.get("x", later), Err(Error::TooOften { minutes: 14 })));
    assert_eq!(requests(&server).len(), MOST);
    let restarted = Limit::new(online.limit.path.clone());
    assert!(restarted.take(later).is_err());
    assert!(restarted.take(NOW + WINDOW).is_ok());
    assert!(restarted.take(NOW + WINDOW).is_err());
}

#[test]
fn waits_when_the_service_says_so() {
    let server = server(|_| (429, json!({})));
    let online = online(&server);
    assert!(matches!(online.get("x", NOW), Err(Error::TooOften { minutes: 2 })));
    assert!(matches!(online.get("x", NOW + 100), Err(Error::TooOften { minutes: 1 })));
    assert_eq!(requests(&server).len(), 1);
    assert!(online.get("x", NOW + 121).is_err());
    assert_eq!(requests(&server).len(), 2);
}

#[test]
fn renews_its_access() {
    let server = server(|request| {
        if request.starts_with("POST") {
            (200, json!({ "access_token": "second", "expires_in": 3600 }))
        } else if request.contains("Bearer second") {
            (200, json!({ "fine": true }))
        } else {
            (401, json!({}))
        }
    });
    let kept = Arc::new(Mutex::new(Vec::new()));
    let keeping = kept.clone();
    let mut online = online(&server);
    online.keep =
        Box::new(move |tokens| lock(&keeping).push((tokens.access.clone(), tokens.refresh.clone())));
    assert_eq!(online.get("x", NOW).unwrap()["fine"], true);
    assert_eq!(*lock(&kept), [("second".to_owned(), "again".to_owned())]);
    online.close();
    assert!(matches!(online.get("x", NOW), Err(Error::Stopped)));
}

#[test]
fn notices_when_the_sign_in_ended() {
    let server = server(|request| (if request.starts_with("POST") { 400 } else { 401 }, json!({})));
    assert!(matches!(online(&server).get("x", NOW), Err(Error::SignedOut)));
}

#[test]
fn reads_times() {
    assert_eq!(seconds_of("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(seconds_of("2024-02-29T12:30:15.5Z"), Some(1_709_209_815));
    assert_eq!(seconds_of("2027-01-15T08:00:00Z"), Some(NOW));
    assert_eq!(seconds_of("soon"), None);
    assert_eq!(last_seen(59), "Last seen just now");
    assert_eq!(last_seen(3600), "Last seen 1 hour ago");
    assert_eq!(last_seen(200_000), "Last seen 2 days ago");
}
