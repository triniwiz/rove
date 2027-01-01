use std::time::Duration;

use base64::prelude::{Engine, BASE64_STANDARD};
use serde::Deserialize;
use serde_json::Value;
use ureq::http::Response;

use crate::pairing::AccountId;
use crate::{Error, Result, Values};

const SONY: &str = "https://auth.api.sonyentertainmentnetwork.com/2.0/oauth";

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct App {
    pub client_id: String,
    pub client_secret: String,
    pub redirect: String,
}

pub struct SignIn {
    app: App,
    server: String,
}

impl SignIn {
    pub fn new(values: &Values) -> Result<Self> {
        Self::at(SONY, values)
    }

    pub fn at(server: &str, values: &Values) -> Result<Self> {
        let app = values.sign_in.clone().ok_or_else(|| Error::Values("signIn is missing".into()))?;
        Ok(Self { app, server: server.into() })
    }

    pub fn page(&self) -> String {
        let fields = [
            ("service_entity", "urn:service-entity:psn"),
            ("response_type", "code"),
            ("client_id", &self.app.client_id),
            ("redirect_uri", &self.app.redirect),
            ("scope", "psn:clientapp"),
            ("request_locale", "en_US"),
            ("ui", "pr"),
            ("service_logo", "ps"),
            ("layout_type", "popup"),
            ("smcid", "remoteplay"),
            ("prompt", "always"),
            ("PlatformPrivacyWs1", "minimal"),
        ];
        let query: Vec<String> =
            fields.iter().map(|(name, value)| format!("{name}={}", escape(value))).collect();
        format!("{}/authorize?{}", self.server, query.join("&"))
    }

    pub fn redirect(&self) -> &str {
        &self.app.redirect
    }

    pub fn finish(&self, landed_on: &str) -> Result<AccountId> {
        let code = code_in(landed_on).ok_or(Error::SignInAddress)?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build()
            .into();
        let credentials = format!("{}:{}", self.app.client_id, self.app.client_secret);
        let app = format!("Basic {}", BASE64_STANDARD.encode(credentials));
        let form =
            [("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &self.app.redirect)];
        let token =
            agent.post(format!("{}/token", self.server)).header("Authorization", &app).send_form(form);
        let token = read(token)?;
        let token = token["access_token"]
            .as_str()
            .filter(|t| t.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~".contains(&b)))
            .ok_or(Error::SignIn("no access".into()))?;
        let owner = agent.get(format!("{}/token/{token}", self.server)).header("Authorization", &app).call();
        let owner = read(owner)?;
        let id = &owner["user_id"];
        id.as_u64()
            .or_else(|| id.as_str()?.parse().ok())
            .map(AccountId)
            .ok_or(Error::SignIn("no account number".into()))
    }
}

fn read(response: std::result::Result<Response<ureq::Body>, ureq::Error>) -> Result<Value> {
    let mut response = response.map_err(|e| Error::SignIn(e.to_string()))?;
    let status = response.status().as_u16();
    let answer: Value = response.body_mut().read_json().unwrap_or_default();
    if status != 200 {
        let reason =
            answer["error_description"].as_str().or(answer["error"].as_str()).unwrap_or("no reason given");
        return Err(Error::SignIn(format!("{reason} (status {status})")));
    }
    Ok(answer)
}

pub(crate) fn code_in(address: &str) -> Option<String> {
    let query = address.trim().split_once('?')?.1.split('#').next()?;
    let value = query.split('&').find_map(|field| field.strip_prefix("code="))?;
    unescape(value).filter(|code| !code.is_empty())
}

pub(crate) fn escape(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn unescape(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        bytes.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        bytes.extend_from_slice(&part.as_bytes()[2..]);
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc::channel;

    use super::*;

    fn sign_in(server: &str) -> SignIn {
        let app = App {
            client_id: "test-id".into(),
            client_secret: "test-secret".into(),
            redirect: "https://example.com/done".into(),
        };
        SignIn { app, server: server.into() }
    }

    fn server(answers: &'static [&'static str]) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (seen, requests) = channel();
        std::thread::spawn(move || {
            for answer in answers {
                let (mut client, _) = listener.accept().unwrap();
                let (mut text, mut part) = (String::new(), [0; 1024]);
                loop {
                    let length = client.read(&mut part).unwrap();
                    text += std::str::from_utf8(&part[..length]).unwrap();
                    if text.starts_with("GET") && text.ends_with("\r\n\r\n") || text.contains("redirect_uri=")
                    {
                        break;
                    }
                }
                seen.send(text).unwrap();
                let (status, body) = answer.split_once(' ').unwrap();
                let length = body.len();
                write!(
                    client,
                    "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
                )
                .unwrap();
            }
        });
        (address, requests)
    }

    #[test]
    fn finds_the_account_number() {
        let (address, requests) =
            server(&[r#"200 {"access_token":"abc-1"}"#, r#"200 {"user_id":"81985529216486895"}"#]);
        let id =
            sign_in(&address).finish("https://example.com/done?a=b&code=v3%2Ex%20y&cid=1#end\n").unwrap();
        assert_eq!(id, AccountId(81985529216486895));
        let token = requests.recv().unwrap();
        assert!(token.starts_with("POST /token "));
        assert!(token.contains("grant_type=authorization_code&code=v3.x"));
        let owner = requests.recv().unwrap();
        assert!(owner.starts_with("GET /token/abc-1 "));
        let expected = format!("Basic {}", BASE64_STANDARD.encode("test-id:test-secret"));
        assert!(token.contains(&expected) && owner.contains(&expected));
    }

    #[test]
    fn passes_on_why_it_failed() {
        let (address, _requests) =
            server(&[r#"400 {"error":"invalid_grant","error_description":"Invalid authorization code"}"#]);
        let error = sign_in(&address).finish("https://example.com/done?code=old").unwrap_err();
        assert!(error.to_string().contains("Invalid authorization code"), "{error}");
    }

    #[test]
    fn wants_the_whole_address() {
        for wrong in ["", "https://example.com/done", "https://example.com/done?code=", "abc", "x?code=%zz"] {
            assert!(
                matches!(sign_in("http://127.0.0.1:1").finish(wrong), Err(Error::SignInAddress)),
                "{wrong}"
            );
        }
    }

    #[test]
    fn makes_the_page_address() {
        let page = sign_in("https://example.com").page();
        assert!(page.starts_with("https://example.com/authorize?service_entity=urn%3Aservice-entity%3Apsn&"));
        assert!(page.contains("&client_id=test-id&redirect_uri=https%3A%2F%2Fexample.com%2Fdone&"));
        assert!(!page.contains("secret"));
    }
}
