//! The files of the app: settings, history, presets. Files on Android and the desktop; the local storage of the
//! browser in the browser version (one key for each path, one character for each byte).

use std::io;
use std::path::Path;

#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
mod imp {
    use super::*;

    pub fn read(path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, data)
    }

    pub fn remove(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    pub fn list(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    }
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod imp {
    use super::*;

    fn storage() -> io::Result<web_sys::Storage> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .ok_or_else(|| io::Error::other("the browser has no local storage"))
    }

    fn key(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    pub fn read(path: &Path) -> io::Result<Vec<u8>> {
        let text = storage()?
            .get_item(&key(path))
            .ok()
            .flatten()
            .ok_or(io::ErrorKind::NotFound)?;
        text.chars()
            .map(|c| u8::try_from(c).map_err(|_| io::Error::from(io::ErrorKind::InvalidData)))
            .collect()
    }

    pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
        let text: String = data.iter().map(|&b| char::from(b)).collect();
        storage()?
            .set_item(&key(path), &text)
            .map_err(|_| io::Error::other("the storage of the browser is full"))
    }

    pub fn remove(path: &Path) {
        if let Ok(s) = storage() {
            let _ = s.remove_item(&key(path));
        }
    }

    pub fn list(dir: &Path) -> Vec<String> {
        let Ok(s) = storage() else { return Vec::new() };
        let prefix = format!("{}/", key(dir));
        (0..s.length().unwrap_or(0))
            .filter_map(|i| s.key(i).ok().flatten())
            .filter_map(|k| k.strip_prefix(&prefix).filter(|n| !n.contains('/')).map(String::from))
            .collect()
    }
}

/// The bytes of a file.
pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    imp::read(path)
}

/// Writes a file; makes its folder when necessary.
pub fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    imp::write(path, data)
}

pub fn remove(path: &Path) {
    imp::remove(path)
}

/// The names of the files in a folder.
pub fn list(dir: &Path) -> Vec<String> {
    imp::list(dir)
}
