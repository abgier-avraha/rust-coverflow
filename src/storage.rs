//! Where the app keeps what is not source: the user's data directory.
//!
//! Covers and the scanned library are the user's, not the repository's: they are
//! written under the platform's data directory rather than under `assets/`, which is a
//! source folder and may be read-only — a packaged build's assets sit beside the exe,
//! and the app should not be writing into them.
//!
//! * Windows — `%LOCALAPPDATA%\rust-coverflow`, or `%APPDATA%` where that is unset.
//! * macOS — `~/Library/Application Support/rust-coverflow`.
//! * Everywhere else — `$XDG_DATA_HOME/rust-coverflow`, or `~/.local/share/rust-coverflow`.
//!
//! Desktop only: a browser has no directory to keep one in, and on Android the app
//! reads the demo shelf out of the APK and fetches nothing.

use bevy::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};

/// The directory, under the platform's data directory, the app keeps its own things in.
const APP_DIR: &str = "rust-coverflow";
/// The asset source the user data directory is registered as, so a cover can be loaded
/// by the asset server from outside `assets/`: `user://covers/gametdb/...`.
pub(crate) const USER_SOURCE: &str = "user";

/// The user's data directory for this app, or `None` when the platform gives no base.
pub(crate) fn user_root() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from);

    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join("Library/Application Support"));

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")));

    base.map(|base| base.join(APP_DIR))
}

/// Write bytes to a file through a `.tmp` beside it and a rename into place, so a write
/// cut off halfway cannot leave half a file where the next start would trust it.
pub(crate) fn write_atomic(file: &Path, bytes: &[u8]) -> bool {
    if let Some(dir) = file.parent() {
        if let Err(error) = fs::create_dir_all(dir) {
            warn!("could not make {}: {error}", dir.display());
            return false;
        }
    }

    let temporary = file.with_extension("tmp");
    if let Err(error) = fs::write(&temporary, bytes) {
        warn!("could not write {}: {error}", temporary.display());
        return false;
    }
    match fs::rename(&temporary, file) {
        Ok(()) => true,
        Err(error) => {
            warn!("could not move {} into place: {error}", file.display());
            let _ = fs::remove_file(&temporary);
            false
        }
    }
}
