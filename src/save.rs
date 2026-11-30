//! Persistent storage for player data (currently just saved decks).
//!
//! Native builds keep a text file in the platform's data directory:
//!
//! - Linux and other Unix: `$XDG_DATA_HOME/card-game/` or `~/.local/share/card-game/`
//! - macOS: `~/Library/Application Support/card-game/`
//! - Windows: `%APPDATA%\card-game\`
//!
//! `CARD_GAME_DATA_DIR` overrides the directory (handy for tests and for
//! keeping dev data separate). Web builds use the browser's `localStorage`.

/// Name of the saved-decks entry (file name on native, key on the web).
const DECKS: &str = "decks.txt";

/// Reads the saved-decks text. `Ok(None)` means nothing has been saved yet.
pub fn load_decks() -> Result<Option<String>, String> {
    imp::load(DECKS)
}

/// Replaces the saved-decks text.
pub fn save_decks(text: &str) -> Result<(), String> {
    imp::save(DECKS, text)
}

/// Where native saves live, for messages and docs.
#[cfg(not(target_family = "wasm"))]
pub fn location() -> String {
    imp::dir().map_or_else(
        || "(no data directory)".to_string(),
        |d| d.display().to_string(),
    )
}

/// Where web saves live, for messages and docs.
#[cfg(target_family = "wasm")]
pub fn location() -> String {
    "browser local storage".to_string()
}

#[cfg(not(target_family = "wasm"))]
mod imp {
    use std::{fs, io, path::PathBuf};

    pub fn dir() -> Option<PathBuf> {
        if let Some(dir) = std::env::var_os("CARD_GAME_DATA_DIR") {
            return Some(PathBuf::from(dir));
        }
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
        let base = if cfg!(target_os = "windows") {
            env("APPDATA")
        } else if cfg!(target_os = "macos") {
            env("HOME").map(|h| h.join("Library/Application Support"))
        } else {
            env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
        };
        base.map(|b| b.join("card-game"))
    }

    pub fn load(name: &str) -> Result<Option<String>, String> {
        let path = dir().ok_or("No data directory.")?.join(name);
        match fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Couldn't read {}: {e}", path.display())),
        }
    }

    pub fn save(name: &str, text: &str) -> Result<(), String> {
        let dir = dir().ok_or("No data directory.")?;
        fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
        let path = dir.join(name);
        // Write then rename, so a crash mid-write can't corrupt the old file.
        let tmp = dir.join(format!("{name}.tmp"));
        fs::write(&tmp, text).map_err(|e| format!("Couldn't write {}: {e}", tmp.display()))?;
        fs::rename(&tmp, &path).map_err(|e| format!("Couldn't save {}: {e}", path.display()))
    }
}

#[cfg(target_family = "wasm")]
mod imp {
    fn storage() -> Result<web_sys::Storage, String> {
        web_sys::window()
            .ok_or("No browser window.")?
            .local_storage()
            .ok()
            .flatten()
            .ok_or_else(|| "Local storage is unavailable.".to_string())
    }

    fn key(name: &str) -> String {
        format!("card-game/{name}")
    }

    pub fn load(name: &str) -> Result<Option<String>, String> {
        storage()?
            .get_item(&key(name))
            .map_err(|_| "Couldn't read local storage.".to_string())
    }

    pub fn save(name: &str, text: &str) -> Result<(), String> {
        storage()?
            .set_item(&key(name), text)
            .map_err(|_| "Couldn't write local storage (is it full?).".to_string())
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    #[test]
    fn save_then_load_roundtrips() {
        let dir = std::env::temp_dir().join(format!("card-game-save-test-{}", std::process::id()));
        // SAFETY: tests in this crate don't read this variable concurrently
        // except through this module, and this is the only test that sets it.
        unsafe { std::env::set_var("CARD_GAME_DATA_DIR", &dir) };
        assert_eq!(super::load_decks(), Ok(None));
        super::save_decks("deck: A\n1 emberkit\n").unwrap();
        assert_eq!(
            super::load_decks(),
            Ok(Some("deck: A\n1 emberkit\n".to_string()))
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
