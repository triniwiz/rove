//! Where the account's tokens are kept: the keychain on Apple platforms, and elsewhere a file in
//! the app's private directory that only the user can read.

use rove_xbox::auth::Tokens;

use crate::Failure;

#[cfg(all(target_vendor = "apple", not(target_abi = "macabi")))]
use keychain as imp;

#[cfg(not(target_vendor = "apple"))]
use file as imp;

/// macOS keeps the keychain from apps signed ad hoc, as local builds are. Those use the file.
#[cfg(target_abi = "macabi")]
mod imp {
    use super::{file, keychain};

    pub fn read(dir: &str) -> Option<Vec<u8>> {
        keychain::read(dir).or_else(|| file::read(dir))
    }

    pub fn write(dir: &str, data: &[u8]) -> Result<(), String> {
        const MISSING_ENTITLEMENT: i32 = -34018;
        // Only saving tells: reading says that there's no such item.
        match keychain::save(data) {
            Err(e) if e.code() == MISSING_ENTITLEMENT => file::write(dir, data),
            result => {
                file::clear(dir);
                result.map_err(|e| e.to_string())
            }
        }
    }

    pub fn clear(dir: &str) {
        keychain::clear(dir);
        file::clear(dir);
    }
}

#[cfg(target_vendor = "apple")]
mod keychain {
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    const SERVICE: &str = "rove.xbox";
    const ACCOUNT: &str = "microsoft-account";

    pub fn read(_dir: &str) -> Option<Vec<u8>> {
        get_generic_password(SERVICE, ACCOUNT).ok()
    }

    pub fn save(data: &[u8]) -> security_framework::base::Result<()> {
        set_generic_password(SERVICE, ACCOUNT, data)
    }

    #[cfg(not(target_abi = "macabi"))]
    pub fn write(_dir: &str, data: &[u8]) -> Result<(), String> {
        save(data).map_err(|e| e.to_string())
    }

    pub fn clear(_dir: &str) {
        delete_generic_password(SERVICE, ACCOUNT).ok();
    }
}

#[cfg(any(not(target_vendor = "apple"), target_abi = "macabi"))]
mod file {
    use std::io::Write;
    use std::path::{Path, PathBuf};

    fn path(dir: &str) -> PathBuf {
        Path::new(dir).join("xbox-account.json")
    }

    pub fn read(dir: &str) -> Option<Vec<u8>> {
        std::fs::read(path(dir)).ok()
    }

    pub fn write(dir: &str, data: &[u8]) -> Result<(), String> {
        let write = || {
            std::fs::create_dir_all(dir)?;
            // Written beside the old file and swapped in, so a crash can't lose the sign-in.
            let new = path(dir).with_extension("new");
            std::fs::remove_file(&new).ok();
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options.open(&new)?.write_all(data)?;
            std::fs::rename(new, path(dir))
        };
        write().map_err(|e: std::io::Error| e.to_string())
    }

    pub fn clear(dir: &str) {
        std::fs::remove_file(path(dir)).ok();
    }
}

pub fn read(dir: &str) -> Option<Tokens> {
    serde_json::from_slice(&imp::read(dir)?).ok()
}

pub fn write(dir: &str, tokens: &Tokens) -> Result<(), Failure> {
    let data = serde_json::to_vec(tokens)?;
    imp::write(dir, &data).map_err(|e| Failure::new(format!("couldn't save the sign-in: {e}")))
}

pub fn clear(dir: &str) {
    imp::clear(dir)
}

/// Run with `cargo test -p rove-bridge --target aarch64-apple-ios-macabi`: test programs are signed
/// ad hoc too. Elsewhere on Apple platforms this would replace the user's own sign-in.
#[cfg(all(test, target_abi = "macabi"))]
#[test]
fn without_the_keychain() {
    let dir = std::env::temp_dir().join(format!("rove-store-{}", std::process::id()));
    let dir = dir.to_str().unwrap();
    assert_eq!(imp::read(dir), None);
    imp::write(dir, b"first").unwrap();
    imp::write(dir, b"second").unwrap();
    assert_eq!(imp::read(dir).as_deref(), Some(&b"second"[..]));
    imp::clear(dir);
    assert_eq!(imp::read(dir), None);
    std::fs::remove_dir(dir).unwrap();
}
