use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

use super::file;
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
        Self { log: Mutex::new(file::read(&path)), path }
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
        file::write(&self.path, &*log);
        Ok(())
    }

    pub fn left(&self, now: u64) -> usize {
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        MOST - log.times.iter().filter(|&&at| now < at + WINDOW).count().min(MOST)
    }

    pub fn pause(&self, now: u64, until: Option<u64>) -> Error {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.paused_until = until.filter(|&until| now < until).unwrap_or(now + WINDOW);
        file::write(&self.path, &*log);
        too_often(log.paused_until - now)
    }
}

fn too_often(seconds: u64) -> Error {
    Error::TooOften { minutes: seconds.div_ceil(60) }
}
