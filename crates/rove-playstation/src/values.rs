use std::path::Path;

use serde::Deserialize;

use crate::{hex, Error, Result};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Values {
    pub(crate) sign_in: Option<crate::account::App>,
    pub(crate) phone_app: Option<crate::account::App>,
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
    pub fn has_phone_app(&self) -> bool {
        self.phone_app.is_some()
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read(path).map_err(|e| Error::Values(format!("{}: {e}", path.display())))?;
        serde_json::from_slice(&text).map_err(|e| Error::Values(format!("{}: {e}", path.display())))
    }
}

#[cfg(test)]
pub(crate) fn made_up() -> Values {
    let table = |step: usize, wrap: usize| std::array::from_fn(|i| (i * step % wrap) as u8);
    Values {
        sign_in: None,
        phone_app: None,
        client_type: "test-client".into(),
        vector_key: [7; 16],
        register_key: table(31, 251),
        register_nonce: table(17, 241),
        session_key: table(13, 239),
        session_nonce: table(23, 233),
    }
}
