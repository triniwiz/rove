use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub const MOST: usize = 60;
pub const WINDOW: u64 = 15 * 60;

#[derive(Default, Serialize, Deserialize)]
struct Log {
    times: Vec<u64>,
    paused_until: u64,
}

pub struct Limit {
    pub(super) path: PathBuf,
    log: Mutex<Log>,
}

impl Limit {
    pub fn new(path: PathBuf) -> Self {
        let log = std::fs::read(&path).ok().and_then(|log| serde_json::from_slice(&log).ok());
        Self { path, log: Mutex::new(log.unwrap_or_default()) }
    }

    pub fn take(&self, now: u64) -> Result<()> {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.times.retain(|&at| at <= now && now < at + WINDOW);
        let free = if log.times.len() < MOST { 0 } else { log.times[0] + WINDOW };
        let until = free.max(log.paused_until.min(now + 2 * WINDOW));
        if now < until {
            return Err(too_often(until - now));
        }
        log.times.push(now);
        self.write(&log);
        Ok(())
    }

    pub fn pause(&self, now: u64, until: Option<u64>) -> Error {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.paused_until = until.filter(|&until| now < until).unwrap_or(now + WINDOW);
        self.write(&log);
        too_often(log.paused_until - now)
    }

    fn write(&self, log: &Log) {
        let written = serde_json::to_vec(log).map(|log| std::fs::write(&self.path, log));
        if !matches!(written, Ok(Ok(()))) {
            log::warn!("the request log couldn't be saved");
        }
    }
}

fn too_often(seconds: u64) -> Error {
    Error::TooOften { minutes: seconds.div_ceil(60) }
}
