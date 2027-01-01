mod limit;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::prelude::{Engine, BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ureq::http::Response;

use crate::account::{code_in, escape, App};
use crate::{Error, Result, Values};
use limit::Limit;

const ACCOUNTS: &str = "https://ca.account.sony.com/api/authz/v3/oauth";
const SERVICE: &str = "https://m.np.playstation.com/api";
const SCOPE: &str = "psn:mobile.v2.core psn:clientapp";
const BATCH: usize = 100;
const MOST_FRIENDS: usize = 1000;
const MOST_GAMES: usize = 200;
const PRESENCE_LASTS: u64 = 55;
const FRIENDS_LAST: u64 = 15 * 60;
const PROFILES_LAST: u64 = 24 * 60 * 60;
const GAMES_LAST: u64 = 5 * 60;
const EARLY: u64 = 60;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Friend {
    pub id: String,
    pub gamertag: String,
    pub online: bool,
    pub favorite: bool,
    pub activity: String,
    pub image: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Game,
    App,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub last_played: Option<String>,
    pub image: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    access: String,
    access_until: u64,
    refresh: String,
}

#[derive(Clone)]
pub struct Places {
    accounts: String,
    service: String,
}

impl Default for Places {
    fn default() -> Self {
        Self { accounts: ACCOUNTS.into(), service: SERVICE.into() }
    }
}

pub struct OnlineSignIn {
    app: App,
    places: Places,
}

impl OnlineSignIn {
    pub fn new(values: &Values, places: Places) -> Result<Self> {
        Ok(Self { app: app_of(values)?, places })
    }

    pub fn page(&self) -> String {
        let fields = [
            ("access_type", "offline"),
            ("client_id", &self.app.client_id),
            ("redirect_uri", &self.app.redirect),
            ("response_type", "code"),
            ("scope", SCOPE),
        ];
        let query: Vec<String> =
            fields.iter().map(|(name, value)| format!("{name}={}", escape(value))).collect();
        format!("{}/authorize?{}", self.places.accounts, query.join("&"))
    }

    pub fn redirect(&self) -> &str {
        &self.app.redirect
    }

    pub fn finish(&self, landed_on: &str) -> Result<Tokens> {
        let code = code_in(landed_on).ok_or(Error::SignInAddress)?;
        let form = [
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("redirect_uri", &self.app.redirect),
            ("token_format", "jwt"),
        ];
        ask_for_tokens(&agent(), &self.places, &self.app, &form, None)
    }
}

#[derive(Default)]
struct Memory {
    friends: Option<(u64, Vec<String>)>,
    profiles: HashMap<String, (u64, Profile)>,
    shown: Option<(u64, Vec<Friend>)>,
    library: Option<(u64, Library)>,
}

#[derive(Clone)]
struct Profile {
    name: String,
    image: Option<String>,
}

#[derive(Clone)]
struct Library {
    consoles: Vec<Installed>,
    played: Vec<Played>,
}

#[derive(Clone)]
struct Installed {
    name: String,
    titles: Vec<Title>,
}

#[derive(Clone)]
struct Title {
    id: String,
    name: String,
    concept: Option<String>,
    kind: Kind,
}

#[derive(Clone)]
struct Played {
    id: String,
    name: String,
    concept: Option<String>,
    last: Option<String>,
    image: Option<String>,
}

type Keep = Box<dyn Fn(&Tokens) + Send + Sync>;

pub struct Online {
    app: App,
    places: Places,
    agent: ureq::Agent,
    tokens: Mutex<Tokens>,
    limit: Limit,
    memory: Mutex<Memory>,
    keep: Keep,
    closed: AtomicBool,
}

impl Online {
    pub fn new(values: &Values, places: Places, tokens: Tokens, log: PathBuf, keep: Keep) -> Result<Self> {
        Ok(Self {
            app: app_of(values)?,
            places,
            agent: agent(),
            tokens: Mutex::new(tokens),
            limit: Limit::new(log),
            memory: Mutex::default(),
            keep,
            closed: AtomicBool::new(false),
        })
    }

    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }

    pub fn friends(&self) -> Result<Vec<Friend>> {
        self.friends_at(now())
    }

    fn friends_at(&self, now: u64) -> Result<Vec<Friend>> {
        let mut memory = lock(&self.memory);
        if let Some((at, friends)) = &memory.shown {
            let batches = friends.len().div_ceil(BATCH).max(1) as u64;
            if now < at + PRESENCE_LASTS * batches {
                return Ok(friends.clone());
            }
        }
        match self.look_for_friends(&mut memory, now) {
            Ok(friends) => {
                memory.shown = Some((now, friends.clone()));
                Ok(friends)
            }
            Err(Error::TooOften { minutes }) => match &memory.shown {
                Some((_, friends)) => Ok(friends.clone()),
                None => Err(Error::TooOften { minutes }),
            },
            Err(e) => Err(e),
        }
    }

    fn look_for_friends(&self, memory: &mut Memory, now: u64) -> Result<Vec<Friend>> {
        let ids = match &memory.friends {
            Some((at, ids)) if now < at + FRIENDS_LAST => ids.clone(),
            _ => {
                let path = format!("userProfile/v1/internal/users/me/friends?limit={MOST_FRIENDS}");
                let answer = self.get(&path, now)?;
                let ids: Vec<String> = list(&answer, "friends")?.iter().filter_map(text_of).collect();
                memory.friends = Some((now, ids.clone()));
                ids
            }
        };
        memory.profiles.retain(|_, (at, _)| now < *at + PROFILES_LAST);
        let unknown: Vec<&String> = ids.iter().filter(|id| !memory.profiles.contains_key(*id)).collect();
        for batch in unknown.chunks(BATCH) {
            let path = format!("userProfile/v1/internal/users/profiles?accountIds={}", joined(batch));
            let answer = self.get(&path, now)?;
            let profiles = list(&answer, "profiles")?;
            let in_order = profiles.len() == batch.len();
            for (i, profile) in profiles.iter().enumerate() {
                let id = text_of(&profile["accountId"]).or_else(|| in_order.then(|| batch[i].clone()));
                let (Some(id), Some(name)) = (id, text_of(&profile["onlineId"])) else { continue };
                memory.profiles.insert(id, (now, Profile { name, image: picture(profile) }));
            }
        }
        let known: Vec<&String> = ids.iter().filter(|id| memory.profiles.contains_key(*id)).collect();
        let mut friends = Vec::new();
        for batch in known.chunks(BATCH) {
            let path = format!(
                "userProfile/v2/internal/users/basicPresences?type=primary&accountIds={}",
                joined(batch)
            );
            let answer = self.get(&path, now)?;
            let presences: HashMap<String, &Value> = list(&answer, "basicPresences")?
                .iter()
                .filter_map(|presence| Some((text_of(&presence["accountId"])?, presence)))
                .collect();
            for id in batch {
                let Profile { name, image } = memory.profiles[*id].1.clone();
                let presence = presences.get(*id).copied().unwrap_or(&Value::Null);
                let online = presence["primaryPlatformInfo"]["onlineStatus"] == "online";
                friends.push(Friend {
                    id: (*id).clone(),
                    gamertag: name,
                    online,
                    favorite: false,
                    activity: activity(presence, online, now),
                    image,
                });
            }
        }
        friends.sort_by_key(|friend| (!friend.online, friend.gamertag.to_lowercase()));
        Ok(friends)
    }

    pub fn games(&self, console: &str) -> Result<Vec<Game>> {
        self.games_at(console, now())
    }

    fn games_at(&self, console: &str, now: u64) -> Result<Vec<Game>> {
        let mut memory = lock(&self.memory);
        let old = memory.library.as_ref().filter(|(at, _)| now < at + GAMES_LAST);
        let library = match old {
            Some((_, library)) => library.clone(),
            None => match self.look_for_games(now) {
                Ok(library) => {
                    memory.library = Some((now, library.clone()));
                    library
                }
                Err(Error::TooOften { minutes }) => match &memory.library {
                    Some((_, library)) => library.clone(),
                    None => return Err(Error::TooOften { minutes }),
                },
                Err(e) => return Err(e),
            },
        };
        Ok(library.of(console))
    }

    fn look_for_games(&self, now: u64) -> Result<Library> {
        let path = "cloudAssistedNavigation/v2/users/me/clients?includeFields=device,systemData&platform=PS5";
        let answer = self.get(path, now)?;
        let consoles = list(&answer, "clients")?
            .iter()
            .filter_map(|client| {
                let titles = client["systemData"]["installedTitles"]["titles"].as_array()?;
                let titles: Vec<Title> = titles.iter().filter_map(title).collect();
                let name = text_of(&client["device"]["name"]).unwrap_or_default();
                (!titles.is_empty()).then_some(Installed { name, titles })
            })
            .collect();
        let path = format!(
            "gamelist/v2/users/me/titles?categories=ps4_game,ps5_native_game&limit={MOST_GAMES}&offset=0"
        );
        let played = list(&self.get(&path, now)?, "titles")?.iter().filter_map(played).collect();
        Ok(Library { consoles, played })
    }

    fn get(&self, path: &str, now: u64) -> Result<Value> {
        let mut token = self.token(now, None)?;
        for last in [false, true] {
            self.limit.take(now)?;
            let response = self
                .agent
                .get(format!("{}/{path}", self.places.service))
                .header("Authorization", format!("Bearer {token}"))
                .header("Accept-Language", "en-US")
                .call()
                .map_err(|e| Error::Online(e.to_string()))?;
            match response.status().as_u16() {
                200 => return read(response),
                401 if !last => token = self.token(now, Some(&token))?,
                429 => return Err(self.limit.pause(now, next_time(&response))),
                403 => return Err(Error::Online("this account isn't allowed to see that".into())),
                status => return Err(Error::Online(format!("status {status}"))),
            }
        }
        Err(Error::SignedOut)
    }

    fn token(&self, now: u64, refused: Option<&str>) -> Result<String> {
        let mut tokens = lock(&self.tokens);
        if self.closed.load(Ordering::Relaxed) {
            return Err(Error::Stopped);
        }
        let refused = refused.is_some_and(|refused| refused == tokens.access);
        if !refused && now + EARLY < tokens.access_until {
            return Ok(tokens.access.clone());
        }
        self.limit.take(now)?;
        let form = [
            ("grant_type", "refresh_token"),
            ("refresh_token", &tokens.refresh),
            ("scope", SCOPE),
            ("token_format", "jwt"),
        ];
        *tokens = ask_for_tokens(&self.agent, &self.places, &self.app, &form, Some(&tokens.refresh))?;
        if self.closed.load(Ordering::Relaxed) {
            return Err(Error::Stopped);
        }
        (self.keep)(&tokens);
        Ok(tokens.access.clone())
    }
}

impl Library {
    fn of(&self, console: &str) -> Vec<Game> {
        let same_name: Vec<_> = self.consoles.iter().filter(|installed| installed.name == console).collect();
        let installed = match (&same_name[..], &self.consoles[..]) {
            ([only], _) => Some(*only),
            (_, [only]) => Some(only),
            _ => None,
        };
        let mut games: Vec<Game> = match installed {
            Some(installed) => installed.titles.iter().map(|title| self.game(title)).collect(),
            None => self.played.iter().map(Played::game).collect(),
        };
        games.sort_by(|a, b| {
            (a.kind.cmp(&b.kind))
                .then_with(|| b.last_played.cmp(&a.last_played))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        games
    }

    fn game(&self, title: &Title) -> Game {
        let same_title = self.played.iter().find(|played| played.id == title.id);
        let same_concept =
            || self.played.iter().find(|played| title.concept.is_some() && played.concept == title.concept);
        let played = same_title.or_else(same_concept);
        Game {
            id: title.id.clone(),
            name: title.name.clone(),
            kind: title.kind,
            last_played: played.and_then(|played| played.last.clone()),
            image: played.and_then(|played| played.image.clone()),
        }
    }
}

impl Played {
    fn game(&self) -> Game {
        Game {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: Kind::Game,
            last_played: self.last.clone(),
            image: self.image.clone(),
        }
    }
}

fn title(item: &Value) -> Option<Title> {
    Some(Title {
        id: text_of(&item["npTitleId"]).or_else(|| text_of(&item["titleId"]))?,
        name: text_of(&item["comment"])?,
        concept: text_of(&item["conceptId"]),
        kind: if item["displayLocationSpace"] == "game" { Kind::Game } else { Kind::App },
    })
}

fn played(item: &Value) -> Option<Played> {
    Some(Played {
        id: text_of(&item["titleId"])?,
        name: text_of(&item["localizedName"]).or_else(|| text_of(&item["name"]))?,
        concept: text_of(&item["concept"]["id"]),
        last: text_of(&item["lastPlayedDateTime"]),
        image: text_of(&item["localizedImageUrl"]).or_else(|| text_of(&item["imageUrl"])).map(secure),
    })
}

fn picture(profile: &Value) -> Option<String> {
    let of_size = |pictures: &Value| {
        ["l", "xl", "m", "s"].iter().find_map(|size| {
            let picture = pictures.as_array()?.iter().find(|picture| picture["size"] == *size)?;
            text_of(&picture["url"])
        })
    };
    of_size(&profile["personalDetail"]["profilePictures"])
        .or_else(|| of_size(&profile["avatars"]))
        .map(secure)
}

fn secure(address: String) -> String {
    match address.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}"),
        None => address,
    }
}

fn activity(presence: &Value, online: bool, now: u64) -> String {
    if online {
        return text_of(&presence["gameTitleInfoList"][0]["titleName"]).unwrap_or_default();
    }
    let seen = text_of(&presence["primaryPlatformInfo"]["lastOnlineDate"])
        .or_else(|| text_of(&presence["lastAvailableDate"]));
    seen.and_then(|seen| seconds_of(&seen))
        .map(|seen| last_seen(now.saturating_sub(seen)))
        .unwrap_or_default()
}

fn last_seen(ago: u64) -> String {
    let (count, unit) = match ago / 60 {
        0 => return "Last seen just now".into(),
        minutes @ 1..60 => (minutes, "minute"),
        minutes @ 60..1440 => (minutes / 60, "hour"),
        minutes => (minutes / 1440, "day"),
    };
    format!("Last seen {count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

fn seconds_of(time: &str) -> Option<u64> {
    let part = |from: usize, to: usize| time.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let (hour, minute, second) = (part(11, 13)?, part(14, 16)?, part(17, 19)?);
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day - 1 - 719_468;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
}

fn joined(ids: &[&String]) -> String {
    ids.iter().map(|id| escape(id)).collect::<Vec<_>>().join(",")
}

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn list<'a>(answer: &'a Value, name: &str) -> Result<&'a Vec<Value>> {
    answer[name].as_array().ok_or_else(|| Error::Online(format!("no {name} in the answer")))
}

fn read(mut response: Response<ureq::Body>) -> Result<Value> {
    response.body_mut().read_json().map_err(|e| Error::Online(e.to_string()))
}

fn next_time(response: &Response<ureq::Body>) -> Option<u64> {
    response.headers().get("x-ratelimit-next-available")?.to_str().ok()?.trim().parse().ok()
}

fn ask_for_tokens(
    agent: &ureq::Agent,
    places: &Places,
    app: &App,
    form: &[(&str, &str)],
    refresh: Option<&str>,
) -> Result<Tokens> {
    #[derive(Deserialize)]
    struct Answer {
        access_token: String,
        expires_in: u64,
        refresh_token: Option<String>,
    }
    let credentials = BASE64_STANDARD.encode(format!("{}:{}", app.client_id, app.client_secret));
    let mut response = agent
        .post(format!("{}/token", places.accounts))
        .header("Authorization", format!("Basic {credentials}"))
        .send_form(form.iter().copied())
        .map_err(|e| Error::Online(e.to_string()))?;
    match response.status().as_u16() {
        200 => {}
        400 | 401 if refresh.is_some() => return Err(Error::SignedOut),
        status => return Err(Error::SignIn(format!("status {status}"))),
    }
    let answer: Answer = response.body_mut().read_json().map_err(|e| Error::Online(e.to_string()))?;
    Ok(Tokens {
        access: answer.access_token,
        access_until: now() + answer.expires_in,
        refresh: answer
            .refresh_token
            .or_else(|| refresh.map(Into::into))
            .ok_or(Error::SignIn("no lasting access".into()))?,
    })
}

fn app_of(values: &Values) -> Result<App> {
    values.phone_app.clone().ok_or_else(|| Error::Values("phoneApp is missing".into()))
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .build()
        .into()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
