use std::time::Duration;

use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Error, Result};

/// A small JSON client. Requests carry account tokens, so nothing here logs headers or bodies.
#[derive(Clone)]
pub struct Http(ureq::Agent);

pub struct Response {
    service: &'static str,
    pub status: u16,
    pub body: String,
}

impl Http {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build();
        Self(config.into())
    }

    pub fn form(&self, service: &'static str, url: &str, fields: &[(&str, &str)]) -> Result<Response> {
        finish(service, self.0.post(url).send_form(fields.iter().copied()))
    }

    pub fn post(
        &self,
        service: &'static str,
        url: &str,
        headers: &[(&str, &str)],
        body: &Value,
    ) -> Result<Response> {
        let mut request = self.0.post(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        finish(service, request.send_json(body))
    }

    pub fn get(&self, service: &'static str, url: &str, headers: &[(&str, &str)]) -> Result<Response> {
        let mut request = self.0.get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        finish(service, request.call())
    }

    pub fn delete(&self, service: &'static str, url: &str, headers: &[(&str, &str)]) -> Result<Response> {
        let mut request = self.0.delete(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        finish(service, request.call())
    }
}

fn finish(
    service: &'static str,
    result: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<Response> {
    let mut response = result?;
    let status = response.status().as_u16();
    let body = response.body_mut().read_to_string()?;
    log::debug!("{service}: {status}, {} bytes", body.len());
    Ok(Response { service, status, body })
}

impl Response {
    pub fn ok(self) -> Result<Self> {
        if (200..300).contains(&self.status) {
            return Ok(self);
        }
        Err(self.into_error())
    }

    pub fn into_error(self) -> Error {
        if self.status == 401 {
            return Error::SignedOut;
        }
        Error::Service { service: self.service, status: self.status, message: self.summary() }
    }

    pub fn json<T: DeserializeOwned>(&self) -> Result<T> {
        // serde's message can quote the input, which may hold a token: report only the position.
        serde_json::from_str(&self.body).map_err(|e| Error::Protocol {
            service: self.service,
            message: format!("{:?} error at line {}, column {}", e.classify(), e.line(), e.column()),
        })
    }

    /// The error code and description of a failed request, in the shapes these services use.
    fn summary(&self) -> String {
        let value: Value = serde_json::from_str(&self.body).unwrap_or_default();
        let pick = |names: &[&str]| {
            names.iter().find_map(|n| value.get(n)).and_then(|v| v.as_str()).unwrap_or_default().to_owned()
        };
        let code = pick(&["error", "code", "Code"]);
        let text = pick(&["error_description", "message", "Message"]);
        match (code.is_empty(), text.is_empty()) {
            (true, true) => "no details".into(),
            (false, true) => code,
            (true, false) => text,
            (false, false) => format!("{code}: {text}"),
        }
    }
}
