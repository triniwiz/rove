use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{file, secure, text_of};

const ASK_AGAIN: u64 = 7 * 24 * 60 * 60;

#[derive(Serialize, Deserialize)]
struct Found {
    image: Option<String>,
    at: u64,
}

pub struct Art {
    path: PathBuf,
    found: HashMap<String, Found>,
}

impl Art {
    pub fn new(path: PathBuf) -> Self {
        Self { found: file::read(&path), path }
    }

    pub fn of(&self, id: &str) -> Option<String> {
        self.found.get(id)?.image.clone()
    }

    pub fn is_known(&self, id: &str, now: u64) -> bool {
        self.found.get(id).is_some_and(|found| found.image.is_some() || now < found.at + ASK_AGAIN)
    }

    pub fn add(&mut self, id: &str, image: Option<String>, now: u64) {
        self.found.insert(id.into(), Found { image, at: now });
        file::write(&self.path, &self.found);
    }
}

pub fn picture(answer: &Value) -> Option<String> {
    let concepts = answer.as_array().map_or(std::slice::from_ref(answer), |concepts| &concepts[..]);
    let images: Vec<&Value> =
        concepts.iter().filter_map(|concept| concept["media"]["images"].as_array()).flatten().collect();
    let of_kind = |kind: &str| images.iter().find(|image| image["type"] == kind);
    ["MASTER", "GAMEHUB_COVER_ART"]
        .iter()
        .find_map(|kind| text_of(&of_kind(kind)?["url"]))
        .or_else(|| text_of(&images.first()?["url"]))
        .map(secure)
}
