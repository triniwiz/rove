//! Where the account's tokens are kept: the keychain on Apple platforms, and elsewhere a file in
//! the app's private directory that only the user can read.

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::Failure;

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct Item {
    service: &'static str,
    account: &'static str,
    file: &'static str,
}

pub const XBOX: Item = Item { service: "rove.xbox", account: "microsoft-account", file: "xbox-account.json" };
pub const PLAYSTATION: Item =
    Item { service: "rove.playstation", account: "consoles", file: "playstation-account.json" };
pub const PLAYSTATION_ONLINE: Item =
    Item { service: "rove.playstation", account: "online", file: "playstation-online.json" };

#[cfg(all(target_vendor = "apple", not(target_abi = "macabi")))]
use keychain as imp;

#[cfg(not(target_vendor = "apple"))]
use file as imp;

/// macOS keeps the keychain from apps signed ad hoc, as local builds are. Those use the file.
#[cfg(target_abi = "macabi")]
mod imp {
    use super::{file, keychain, Item};

    pub fn read(dir: &str, item: Item) -> Option<Vec<u8>> {
        keychain::read(dir, item).or_else(|| file::read(dir, item))
    }

    pub fn write(dir: &str, item: Item, data: &[u8]) -> Result<(), String> {
        const MISSING_ENTITLEMENT: i32 = -34018;
        // Only saving tells: reading says that there's no such item.
        match keychain::save(item, data) {
            Err(e) if e.code() == MISSING_ENTITLEMENT => file::write(dir, item, data),
            result => {
                file::clear(dir, item);
                result.map_err(|e| e.to_string())
            }
        }
    }

    pub fn clear(dir: &str, item: Item) {
        keychain::clear(dir, item);
        file::clear(dir, item);
    }
}

#[cfg(target_vendor = "apple")]
mod keychain {
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    use super::Item;

    pub fn read(_dir: &str, item: Item) -> Option<Vec<u8>> {
        get_generic_password(item.service, item.account).ok()
    }

    pub fn save(item: Item, data: &[u8]) -> security_framework::base::Result<()> {
        set_generic_password(item.service, item.account, data)
    }

    #[cfg(not(target_abi = "macabi"))]
    pub fn write(_dir: &str, item: Item, data: &[u8]) -> Result<(), String> {
        save(item, data).map_err(|e| e.to_string())
    }

    pub fn clear(_dir: &str, item: Item) {
        delete_generic_password(item.service, item.account).ok();
    }
}

#[cfg(any(not(target_vendor = "apple"), target_abi = "macabi"))]
mod file {
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use super::Item;

    fn path(dir: &str, item: Item) -> PathBuf {
        Path::new(dir).join(item.file)
    }

    pub fn read(dir: &str, item: Item) -> Option<Vec<u8>> {
        std::fs::read(path(dir, item)).ok()
    }

    pub fn write(dir: &str, item: Item, data: &[u8]) -> Result<(), String> {
        let write = || {
            std::fs::create_dir_all(dir)?;
            // Written beside the old file and swapped in, so a crash can't lose the sign-in.
            let new = path(dir, item).with_extension("new");
            std::fs::remove_file(&new).ok();
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options.open(&new)?.write_all(data)?;
            std::fs::rename(new, path(dir, item))
        };
        write().map_err(|e: std::io::Error| e.to_string())
    }

    pub fn clear(dir: &str, item: Item) {
        std::fs::remove_file(path(dir, item)).ok();
    }
}

pub fn read<T: DeserializeOwned>(dir: &str, item: Item) -> Option<T> {
    serde_json::from_slice(&imp::read(dir, item)?).ok()
}

pub fn write(dir: &str, item: Item, value: &impl Serialize) -> Result<(), Failure> {
    let data = serde_json::to_vec(value)?;
    imp::write(dir, item, &data).map_err(|e| Failure::new(format!("couldn't save the sign-in: {e}")))
}

pub fn clear(dir: &str, item: Item) {
    imp::clear(dir, item)
}

/// Run with `cargo test -p rove-bridge --target aarch64-apple-ios-macabi`: test programs are signed
/// ad hoc too. Elsewhere on Apple platforms this would replace the user's own sign-in.
#[cfg(all(test, target_abi = "macabi"))]
#[test]
fn without_the_keychain() {
    let dir = std::env::temp_dir().join(format!("rove-store-{}", std::process::id()));
    let dir = dir.to_str().unwrap();
    assert_eq!(imp::read(dir, XBOX), None);
    imp::write(dir, XBOX, b"first").unwrap();
    imp::write(dir, XBOX, b"second").unwrap();
    assert_eq!(imp::read(dir, XBOX).as_deref(), Some(&b"second"[..]));
    imp::clear(dir, XBOX);
    assert_eq!(imp::read(dir, XBOX), None);
    std::fs::remove_dir(dir).unwrap();
}
