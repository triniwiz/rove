//! Microsoft account sign-in.
//!
//! The chain is: device code → Microsoft account token → Xbox Live user token → XSTS token for the
//! streaming service → streaming token ([`crate::api::Client::sign_in`]). Only the Microsoft refresh
//! token has to be kept between launches.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::XstsProblem;
use crate::http::Http;
use crate::util::unix_now;
use crate::{Error, Result};

pub const XBOX_WEB_CLIENT_ID: &str = "1f907974-e22b-4810-a9de-d9647380c97e";
const SCOPE: &str = "xboxlive.signin openid profile offline_access";
const TRANSFER_SCOPE: &str =
    "service::http://Passport.NET/purpose::PURPOSE_XBOX_CLOUD_CONSOLE_TRANSFER_TOKEN";

/// Where the sign-in services live. Tests point these at a local server.
#[derive(Debug, Clone)]
pub struct AuthEndpoints {
    pub device_code: String,
    pub token: String,
    pub live_token: String,
    pub user_auth: String,
    pub xsts: String,
}

impl AuthEndpoints {
    /// All on one server: a stand-in for the real ones, for development.
    pub fn at(base: &str) -> Self {
        let at = |path: &str| format!("{base}/{path}");
        Self {
            device_code: at("devicecode"),
            token: at("token"),
            live_token: at("live"),
            user_auth: at("user"),
            xsts: at("xsts"),
        }
    }
}

impl Default for AuthEndpoints {
    fn default() -> Self {
        Self {
            device_code: "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode".into(),
            token: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token".into(),
            live_token: "https://login.live.com/oauth20_token.srf".into(),
            user_auth: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
        }
    }
}

/// Show `user_code` and `verification_uri` to the user, then call [`Auth::poll`] every `interval`.
#[derive(Debug, Clone, Deserialize)]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    device_code: String,
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
}

fn default_interval() -> u64 {
    5
}

impl DeviceCode {
    pub fn interval(&self) -> Duration {
        Duration::from_secs(self.interval)
    }

    pub fn expires_in(&self) -> Duration {
        Duration::from_secs(self.expires_in)
    }
}

/// Keep this in the platform's secure storage: it signs in to the user's Microsoft account.
#[derive(Clone, Serialize, Deserialize)]
pub struct Tokens {
    access_token: String,
    refresh_token: String,
    /// Unix time, in seconds.
    expires_at: u64,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens").field("expires_at", &self.expires_at).finish_non_exhaustive()
    }
}

impl Tokens {
    pub fn is_fresh(&self) -> bool {
        self.expires_at > unix_now() + 60
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: u64,
}

#[derive(Debug)]
pub enum Poll {
    Pending,
    /// Wait five seconds longer between polls from now on.
    SlowDown,
    SignedIn(Tokens),
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxToken {
    token: String,
    #[serde(default)]
    display_claims: Value,
}

#[derive(Clone)]
pub struct Auth {
    http: Http,
    endpoints: AuthEndpoints,
}

impl Default for Auth {
    fn default() -> Self {
        Self::new(AuthEndpoints::default())
    }
}

impl Auth {
    pub fn new(endpoints: AuthEndpoints) -> Self {
        Self { http: Http::new(), endpoints }
    }

    pub fn start(&self) -> Result<DeviceCode> {
        self.http
            .form(
                "Microsoft sign-in",
                &self.endpoints.device_code,
                &[("client_id", XBOX_WEB_CLIENT_ID), ("scope", SCOPE)],
            )?
            .ok()?
            .json()
    }

    pub fn poll(&self, code: &DeviceCode) -> Result<Poll> {
        let response = self.http.form(
            "Microsoft sign-in",
            &self.endpoints.token,
            &[
                ("client_id", XBOX_WEB_CLIENT_ID),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", &code.device_code),
            ],
        )?;
        if response.status == 200 {
            return Ok(Poll::SignedIn(tokens(response.json()?, None)?));
        }
        let body: Value = response.json().unwrap_or_default();
        match body["error"].as_str() {
            Some("authorization_pending") => Ok(Poll::Pending),
            Some("slow_down") => Ok(Poll::SlowDown),
            Some("expired_token") => Err(Error::CodeExpired),
            Some("authorization_declined" | "access_denied") => Err(Error::Declined),
            _ => Err(response.into_error()),
        }
    }

    /// Trades the refresh token for new tokens. Store the result: the old refresh token may stop
    /// working.
    pub fn refresh(&self, old: &Tokens) -> Result<Tokens> {
        let response = self.http.form(
            "Microsoft sign-in",
            &self.endpoints.token,
            &[
                ("client_id", XBOX_WEB_CLIENT_ID),
                ("grant_type", "refresh_token"),
                ("scope", SCOPE),
                ("refresh_token", &old.refresh_token),
            ],
        )?;
        if response.status == 400 {
            let body: Value = response.json().unwrap_or_default();
            if body["error"] == "invalid_grant" {
                return Err(Error::SignedOut);
            }
        }
        tokens(response.ok()?.json()?, Some(&old.refresh_token))
    }

    /// The XSTS token that the streaming service accepts.
    pub fn streaming_token(&self, tokens: &Tokens) -> Result<String> {
        Ok(self.xsts(tokens, "http://gssv.xboxlive.com/")?.token)
    }

    /// The `Authorization` header for Xbox Live's own services.
    pub fn live_authorization(&self, tokens: &Tokens) -> Result<String> {
        let xsts = self.xsts(tokens, "http://xboxlive.com")?;
        let user = xsts.display_claims["xui"][0]["uhs"]
            .as_str()
            .ok_or(Error::Protocol { service: "Xbox Live", message: "no user".into() })?;
        Ok(format!("XBL3.0 x={user};{}", xsts.token))
    }

    fn xsts(&self, tokens: &Tokens, relying_party: &str) -> Result<XboxToken> {
        let user: XboxToken = self
            .http
            .post(
                "Xbox Live",
                &self.endpoints.user_auth,
                &[("x-xbl-contract-version", "1")],
                &json!({
                    "Properties": {
                        "AuthMethod": "RPS",
                        "RpsTicket": format!("d={}", tokens.access_token),
                        "SiteName": "user.auth.xboxlive.com",
                    },
                    "RelyingParty": "http://auth.xboxlive.com",
                    "TokenType": "JWT",
                }),
            )?
            .ok()?
            .json()?;

        let response = self.http.post(
            "Xbox Live",
            &self.endpoints.xsts,
            &[("x-xbl-contract-version", "1")],
            &json!({
                "Properties": { "SandboxId": "RETAIL", "UserTokens": [user.token] },
                "RelyingParty": relying_party,
                "TokenType": "JWT",
            }),
        )?;
        if response.status == 401 {
            let body: Value = response.json().unwrap_or_default();
            if let Some(code) = body["XErr"].as_u64() {
                return Err(Error::Xsts(XstsProblem::from_code(code)));
            }
        }
        response.ok()?.json()
    }

    /// The token that signs the user in on the console itself, for `ReadyToConnect` sessions.
    pub fn console_transfer_token(&self, tokens: &Tokens) -> Result<String> {
        let response: TokenResponse = self
            .http
            .form(
                "Microsoft sign-in",
                &self.endpoints.live_token,
                &[
                    ("client_id", XBOX_WEB_CLIENT_ID),
                    ("grant_type", "refresh_token"),
                    ("scope", TRANSFER_SCOPE),
                    ("refresh_token", &tokens.refresh_token),
                ],
            )?
            .ok()?
            .json()?;
        Ok(response.access_token)
    }
}

fn tokens(response: TokenResponse, old_refresh_token: Option<&str>) -> Result<Tokens> {
    let refresh_token = response
        .refresh_token
        .or_else(|| old_refresh_token.map(str::to_owned))
        .ok_or(Error::Protocol { service: "Microsoft sign-in", message: "no refresh token".into() })?;
    Ok(Tokens {
        access_token: response.access_token,
        refresh_token,
        expires_at: unix_now() + response.expires_in,
    })
}
