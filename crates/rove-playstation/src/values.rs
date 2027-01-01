use std::path::Path;

use serde::Deserialize;

use crate::{hex, Error, Result};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Values {
    pub(crate) sign_in: Option<crate::account::App>,
    pub(crate) client_type: String,
    #[serde(with = "hex")]
    pub(crate) vector_key: [u8; 16],
    #[serde(with = "hex")]
    pub(crate) register_key: [u8; 512],
    #[serde(with = "hex")]
    pub(crate) register_nonce: [u8; 512],
}

impl Values {
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read(path).map_err(|e| Error::Values(format!("{}: {e}", path.display())))?;
        serde_json::from_slice(&text).map_err(|e| Error::Values(format!("{}: {e}", path.display())))
    }
}
