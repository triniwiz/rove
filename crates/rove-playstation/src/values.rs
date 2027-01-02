use std::io::ErrorKind;
use std::path::Path;

use serde::Deserialize;
use serde_json::{from_slice, from_str, from_value, Map, Value};

use crate::{hex, Error, Result};

const BUILT_IN: &str = include_str!("values.json");

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Values {
    pub(crate) sign_in: crate::account::App,
    pub(crate) phone_app: crate::account::App,
    pub(crate) client_type: String,
    #[serde(with = "hex")]
    pub(crate) vector_key: [u8; 16],
    #[serde(with = "hex")]
    pub(crate) register_key: [u8; 512],
    #[serde(with = "hex")]
    pub(crate) register_nonce: [u8; 512],
    #[serde(with = "hex")]
    pub(crate) session_key: [u8; 512],
    #[serde(with = "hex")]
    pub(crate) session_nonce: [u8; 512],
}

impl Values {
    pub fn load(changes: &Path) -> Result<Self> {
        let fail = |e: &dyn std::fmt::Display| Error::Values(format!("{}: {e}", changes.display()));
        let mut values: Map<String, Value> = from_str(BUILT_IN).expect("the built-in values are JSON");
        match std::fs::read(changes) {
            Ok(text) => values.extend(from_slice::<Map<String, Value>>(&text).map_err(|e| fail(&e))?),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(fail(&e)),
        }
        from_value(values.into()).map_err(|e| fail(&e))
    }
}

#[cfg(test)]
pub(crate) fn made_up() -> Values {
    let table = |step: usize, wrap: usize| std::array::from_fn(|i| (i * step % wrap) as u8);
    let app = crate::account::App {
        client_id: "id".into(),
        client_secret: "secret".into(),
        redirect: "app://redirect".into(),
    };
    Values {
        sign_in: app.clone(),
        phone_app: app,
        client_type: "test-client".into(),
        vector_key: [7; 16],
        register_key: table(31, 251),
        register_nonce: table(17, 241),
        session_key: table(13, 239),
        session_nonce: table(23, 233),
    }
}

#[cfg(test)]
mod tests;
