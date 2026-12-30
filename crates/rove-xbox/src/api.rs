//! The streaming service: consoles, sessions and signalling.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::http::{Http, Response};
use crate::util::uuid;
use crate::{Error, Result};

const SERVICE: &str = "Xbox streaming";
pub const DEFAULT_LOGIN_URL: &str = "https://xhome.gssv-play-prod.xboxlive.com/v2/login/user";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Console {
    #[serde(rename = "serverId")]
    pub id: String,
    #[serde(rename = "deviceName", default)]
    pub name: String,
    /// `XboxSeriesX`, `XboxSeriesS`, `XboxOne`, ...
    #[serde(default)]
    pub console_type: String,
    /// `On`, `ConnectedStandby`, `Off`, ...
    #[serde(default)]
    pub power_state: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlayState {
    Waiting,
    /// The console wants the transfer token.
    ReadyToConnect,
    Provisioned,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginResponse {
    gs_token: String,
    offering_settings: OfferingSettings,
}

#[derive(Deserialize)]
struct OfferingSettings {
    regions: Vec<Region>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Region {
    base_uri: String,
    #[serde(default)]
    is_default: bool,
}

/// Signed in to the streaming service.
#[derive(Clone)]
pub struct Client {
    http: Http,
    base: String,
    authorization: String,
    os: &'static str,
}

impl Client {
    /// `streaming_token` comes from [`crate::auth::Auth::streaming_token`].
    pub fn sign_in(streaming_token: &str) -> Result<Self> {
        Self::sign_in_at(DEFAULT_LOGIN_URL, streaming_token)
    }

    pub fn sign_in_at(login_url: &str, streaming_token: &str) -> Result<Self> {
        let http = Http::new();
        let login: LoginResponse = http
            .post(
                SERVICE,
                login_url,
                &[("x-gssv-client", "XboxComBrowser")],
                &json!({ "token": streaming_token, "offeringId": "xhome" }),
            )?
            .ok()?
            .json()?;
        let regions = login.offering_settings.regions;
        let region = regions
            .iter()
            .find(|r| r.is_default)
            .or(regions.first())
            .ok_or(Error::Protocol { service: SERVICE, message: "no regions".into() })?;
        Ok(Self {
            http,
            base: region.base_uri.trim_end_matches('/').to_owned(),
            authorization: format!("Bearer {}", login.gs_token),
            os: LARGE_PICTURE_OS,
        })
    }

    /// The same client, but consoles send it 720p.
    pub(crate) fn with_small_picture(&self) -> Self {
        Self { os: SMALL_PICTURE_OS, ..self.clone() }
    }

    pub fn consoles(&self) -> Result<Vec<Console>> {
        #[derive(Deserialize)]
        struct Servers {
            #[serde(default)]
            results: Vec<Console>,
        }
        Ok(self.get("/v6/servers/home?mr=50")?.ok()?.json::<Servers>()?.results)
    }

    /// Asks the console to get a session ready, waking it up when it's in standby.
    pub(crate) fn play(&self, console_id: &str, locale: &str) -> Result<PlaySession> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Play {
            session_path: String,
        }
        let body = json!({
            "clientSessionId": uuid(),
            "titleId": "",
            "systemUpdateGroup": "",
            "settings": {
                "nanoVersion": "V3;WebrtcTransport.dll",
                "enableTextToSpeech": false,
                "highContrast": 0,
                "locale": locale,
                "useIceConnection": false,
                "timezoneOffsetMinutes": 0,
                "sdkType": "web",
                "osName": self.os,
            },
            "serverId": console_id,
            "fallbackRegionNames": [],
        });
        let play: Play = self.post("/v5/sessions/home/play", &body)?.ok()?.json()?;
        let path = format!("/{}", play.session_path.trim_matches('/'));
        Ok(PlaySession { client: self.clone(), path })
    }

    fn get(&self, path: &str) -> Result<Response> {
        self.http.get(SERVICE, &format!("{}{path}", self.base), &self.headers(&device_info(self.os)))
    }

    fn post(&self, path: &str, body: &Value) -> Result<Response> {
        self.http.post(SERVICE, &format!("{}{path}", self.base), &self.headers(&device_info(self.os)), body)
    }

    fn headers<'a>(&'a self, device_info: &'a str) -> [(&'a str, &'a str); 2] {
        [("Authorization", &self.authorization), ("X-MS-Device-Info", device_info)]
    }
}

/// Consoles pick the size of the picture by the client's system: 1440p for computers, 720p for phones.
/// They ignore the size of its display.
const LARGE_PICTURE_OS: &str = "windows";
const SMALL_PICTURE_OS: &str = "android";

fn device_info(os: &str) -> String {
    DEVICE_INFO.replace("$OS", os)
}

/// Describes the client to the service, which picks stream settings from it.
const DEVICE_INFO: &str = r#"{"appInfo":{"env":{"clientAppId":"play.xbox.com","clientAppType":"browser","clientAppVersion":"26.1.97","clientSdkVersion":"10.3.7","httpEnvironment":"prod","sdkInstallId":""}},"dev":{"hw":{"make":"Microsoft","model":"unknown","sdktype":"web"},"os":{"name":"$OS","ver":"10.0"},"displayInfo":{"dimensions":{"widthInPixels":1920,"heightInPixels":1080},"pixelDensity":{"dpiX":1,"dpiY":1}},"browser":{"browserName":"edge","browserVersion":"140.0"}}}"#;

#[derive(Clone)]
pub(crate) struct PlaySession {
    client: Client,
    path: String,
}

impl PlaySession {
    pub fn state(&self) -> Result<PlayState> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct State {
            state: String,
            error_details: Option<ErrorDetails>,
        }
        #[derive(Deserialize)]
        struct ErrorDetails {
            #[serde(default)]
            code: Option<String>,
            #[serde(default)]
            message: Option<String>,
        }
        let state: State = self.get("state")?.ok()?.json()?;
        match state.state.as_str() {
            "Provisioned" => Ok(PlayState::Provisioned),
            "ReadyToConnect" => Ok(PlayState::ReadyToConnect),
            "Failed" => {
                let details = state.error_details;
                let text = details.and_then(|d| match (d.code, d.message) {
                    (Some(c), Some(m)) => Some(format!("{c}: {m}")),
                    (c, m) => c.or(m),
                });
                Err(Error::Console(text.unwrap_or_else(|| "no details".into())))
            }
            other => {
                log::debug!("session state: {other}");
                Ok(PlayState::Waiting)
            }
        }
    }

    pub fn connect(&self, transfer_token: &str) -> Result<()> {
        self.post("connect", &json!({ "userToken": transfer_token }))?.ok().map(drop)
    }

    pub fn send_offer(&self, sdp: &str) -> Result<()> {
        let body = json!({
            "messageType": "offer",
            "sdp": sdp,
            "requestId": 1,
            "configuration": {
                "chatConfiguration": {
                    "bytesPerSample": 2,
                    "expectedClipDurationMs": 20,
                    "format": { "codec": "opus", "container": "webm" },
                    "numChannels": 1,
                    "sampleFrequencyHz": 24000,
                },
                "chat": { "minVersion": 1, "maxVersion": 1 },
                "control": { "minVersion": 1, "maxVersion": 3 },
                "input": { "minVersion": 1, "maxVersion": crate::input::VERSION },
                "message": { "minVersion": 1, "maxVersion": 1 },
            },
        });
        self.post("sdp", &body)?.ok().map(drop)
    }

    /// The console's SDP answer, or `None` while it isn't ready.
    pub fn answer(&self) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Answer {
            sdp: Option<String>,
        }
        let Some(exchange) = self.exchange("sdp")? else { return Ok(None) };
        let answer: Answer = parse_exchange(&exchange)?;
        answer.sdp.map(Some).ok_or(Error::Console("it didn't accept the video and audio formats".into()))
    }

    /// `candidates` are `candidate:...` strings.
    pub fn send_candidates(&self, candidates: &[String], ufrag: &str) -> Result<()> {
        self.post("ice", &ice_body(candidates, ufrag))?.ok().map(drop)
    }

    /// The console's candidates as `candidate:...` strings, or `None` while they aren't ready.
    pub fn candidates(&self) -> Result<Option<Vec<String>>> {
        let Some(exchange) = self.exchange("ice")? else { return Ok(None) };
        let entries: Vec<Value> = parse_exchange(&exchange)?;
        Ok(Some(
            entries
                .iter()
                .filter_map(|e| e["candidate"].as_str())
                .map(|c| c.trim().trim_start_matches("a=").to_owned())
                .filter(|c| c.starts_with("candidate:"))
                .collect(),
        ))
    }

    pub fn keep_alive(&self) -> Result<()> {
        self.post("keepalive", &json!({}))?.ok().map(drop)
    }

    pub fn end(&self) -> Result<()> {
        let url = format!("{}{}", self.client.base, self.path);
        self.client
            .http
            .delete(SERVICE, &url, &self.client.headers(&device_info(self.client.os)))?
            .ok()
            .map(drop)
    }

    /// Signalling answers are JSON inside a JSON string, and an empty `204` until they're ready.
    fn exchange(&self, what: &str) -> Result<Option<String>> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Exchange {
            exchange_response: Option<String>,
        }
        let response = self.get(what)?.ok()?;
        if response.status == 204 || response.body.is_empty() {
            return Ok(None);
        }
        Ok(response.json::<Exchange>()?.exchange_response.filter(|r| !r.is_empty()))
    }

    fn get(&self, what: &str) -> Result<Response> {
        self.client.get(&format!("{}/{what}", self.path))
    }

    fn post(&self, what: &str, body: &Value) -> Result<Response> {
        self.client.post(&format!("{}/{what}", self.path), body)
    }
}

fn parse_exchange<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text)
        .map_err(|e| Error::Protocol { service: SERVICE, message: format!("signalling: {e}") })
}

/// Each candidate is a JSON string inside the JSON body. The service accepts other shapes too, but
/// then doesn't pass the candidates on to the console.
fn ice_body(candidates: &[String], ufrag: &str) -> Value {
    let mut entries: Vec<String> = candidates
        .iter()
        .map(|c| {
            json!({ "candidate": c, "sdpMid": "0", "sdpMLineIndex": 0, "usernameFragment": ufrag })
                .to_string()
        })
        .collect();
    entries.push("a=end-of-candidates".into());
    json!({ "candidates": entries })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_are_json_strings_with_an_end_marker() {
        let body = ice_body(&["candidate:1 1 udp 1 10.0.0.2 5000 typ host".into()], "abcd");
        let entries = body["candidates"].as_array().unwrap();
        assert_eq!(entries.len(), 2);
        let first: Value = serde_json::from_str(entries[0].as_str().unwrap()).unwrap();
        assert_eq!(first["candidate"], "candidate:1 1 udp 1 10.0.0.2 5000 typ host");
        assert_eq!(first["usernameFragment"], "abcd");
        assert_eq!(entries[1], "a=end-of-candidates");
    }

    #[test]
    fn device_info_is_valid_json() {
        for os in [LARGE_PICTURE_OS, SMALL_PICTURE_OS] {
            let info: Value = serde_json::from_str(&device_info(os)).unwrap();
            assert_eq!(info["dev"]["os"]["name"], os);
        }
    }
}
