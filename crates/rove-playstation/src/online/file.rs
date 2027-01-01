use std::io::Write;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Serialize;

pub fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default()
}

pub fn write(path: &Path, value: &impl Serialize) {
    let write = || {
        let data = serde_json::to_vec(value)?;
        let new = path.with_extension("new");
        std::fs::remove_file(&new).ok();
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&new)?.write_all(&data)?;
        std::fs::rename(new, path)
    };
    if let Err(e) = write() {
        log::warn!("{}: {e}", path.display());
    }
}
