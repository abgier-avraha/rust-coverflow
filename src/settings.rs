//! The settings file: where the games are, and how far down to look.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.
//!
//! `settings.json` sits in the user's data directory — beside the covers and the
//! scanned shelf rather than in `assets/`, which is a source folder and may be
//! read-only — and is created with the defaults the first time the app starts without
//! one. It is meant to be edited by hand, so nothing here rewrites a file that already
//! exists: one that cannot be parsed is reported and left exactly as it was found. A
//! file an older build left beside `assets/` is moved over on the first start; see
//! [`crate::storage::migrate`].
//!
//! The schema for it is written beside it — `settings.schema.json` — so an editor can
//! check a hand edit as it is made. Its platform literals are the consoles themselves,
//! so the file can only name a console the app knows how to draw.
//!
//! The folders it names are what the shelf is built from: see [`crate::scanner`].

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use serde_json::json;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use std::path::Path;

use crate::library::Platform;

/// The name of the settings file, under the assets root.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) const SETTINGS_FILE: &str = "settings.json";
/// The name of the schema written beside the settings file.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) const SETTINGS_SCHEMA_FILE: &str = "settings.schema.json";
/// The `$schema` pointer the settings file carries: the schema beside it.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
const SETTINGS_SCHEMA_POINTER: &str = "./settings.schema.json";

/// Everything `settings.json` holds.
///
/// A field that is missing from the file falls back to its default, so a file
/// holding only what someone chose to change is still a whole file.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    /// Where the games are.
    pub(crate) library: LibrarySettings,
}

/// One folder of games, and which console they are for.
///
/// Both fields are required: a folder with no platform is a question these settings
/// cannot answer, and the schema beside the file says so. A file missing either is
/// left alone and the app runs on the defaults, as it does for any parse error.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct LibraryFolder {
    /// The folder holding the games. A relative path is taken from the settings
    /// file's own folder rather than from wherever the app happens to have been
    /// started, so `"games"` means the folder beside `settings.json`.
    pub(crate) path: PathBuf,
    /// The console the games in the folder are for: one of [`Platform`]'s literals.
    pub(crate) platform: Platform,
}

/// The library: which folders to scan, and whether to search inside them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LibrarySettings {
    /// The folders holding the games, each with the console it is for. Empty until
    /// one is added.
    ///
    /// Any number can be listed, and they are scanned in the order they are written.
    /// See [`Settings::library_folders`].
    pub(crate) folders: Vec<LibraryFolder>,
    /// Whether folders inside each library folder are searched as well.
    ///
    /// On by default: the folders a game sits in are usually a console or a letter,
    /// and the games themselves are a level or two below the folder someone picks.
    pub(crate) nested: bool,
}

impl Default for LibrarySettings {
    fn default() -> Self {
        Self {
            folders: Vec::new(),
            nested: true,
        }
    }
}

impl Settings {
    /// The folders to scan, in the order they were written, with a relative path
    /// resolved from the settings file's own folder.
    ///
    /// Entries with an empty path are skipped, so a list someone is partway through
    /// editing is still usable. An empty list means no folder has been set yet.
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    pub(crate) fn library_folders(&self, settings_file: &Path) -> Vec<LibraryFolder> {
        // An empty parent — a bare `settings.json` with no directory on it — joins
        // to the same relative folder, which is what was written.
        let beside = settings_file.parent().unwrap_or(Path::new(""));
        self.library
            .folders
            .iter()
            .filter(|folder| !folder.path.as_os_str().is_empty())
            .map(|folder| LibraryFolder {
                path: if folder.path.is_absolute() {
                    folder.path.clone()
                } else {
                    beside.join(&folder.path)
                },
                platform: folder.platform,
            })
            .collect()
    }

    /// The file's text: pretty-printed and ending in a newline, because this is
    /// written to be read and edited by hand.
    ///
    /// `$schema` is not part of [`Settings`], only of the file: it is what points an
    /// editor at the schema written beside it. It sorts before everything else, so
    /// it lands at the top where an editor expects to find it.
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    pub(crate) fn to_json(&self) -> Result<String, serde_json::Error> {
        let mut value = serde_json::to_value(self)?;
        if let Some(object) = value.as_object_mut() {
            object.insert(
                "$schema".to_string(),
                serde_json::Value::from(SETTINGS_SCHEMA_POINTER),
            );
        }
        let mut json = serde_json::to_string_pretty(&value)?;
        json.push('\n');
        Ok(json)
    }
}

/// Where `settings.json` lives: under the user's data directory, beside the covers and
/// the scanned shelf rather than in `assets/`, which is a source folder and may be
/// read-only. [`crate::storage::migrate`] moves a file left beside `assets/` by an older
/// build over here on the first start.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn settings_path(user_root: &Path) -> PathBuf {
    user_root.join(SETTINGS_FILE)
}

/// The JSON Schema for `settings.json`.
///
/// Built rather than written down, so the platform literals are the consoles
/// themselves: a console added to `library.rs` appears in the schema — and so in an
/// editor's completion list — without a second edit here. The schema names `nested`
/// and the two fields of a folder entry as they are on [`Settings`], and holds the
/// file to them with `additionalProperties: false`, which turns a misspelled key into
/// a warning in the editor rather than a setting that silently does nothing.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn settings_schema() -> serde_json::Value {
    let platforms: Vec<&str> = Platform::ALL
        .iter()
        .map(|platform| platform.slug())
        .collect();
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "rust-coverflow settings",
        "description": "Which folders the games are in, and which console each is for.",
        "type": "object",
        "properties": {
            "$schema": {
                "type": "string",
                "description": "The schema this file is checked against."
            },
            "library": {
                "type": "object",
                "description": "Where the games are, and how far down each folder is searched.",
                "properties": {
                    "folders": {
                        "type": "array",
                        "description": "The folders to scan, in the order they are scanned.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": {
                                    "type": "string",
                                    "description": "A folder holding games. A relative path is taken from beside settings.json."
                                },
                                "platform": {
                                    "enum": platforms,
                                    "description": "The console the games in the folder are for."
                                }
                            },
                            "required": ["path", "platform"],
                            "additionalProperties": false
                        }
                    },
                    "nested": {
                        "type": "boolean",
                        "default": true,
                        "description": "Whether the folders inside each library folder are searched as well."
                    }
                },
                "additionalProperties": false
            }
        },
        "additionalProperties": false
    })
}

/// Write the schema beside the settings file, so an editor can check a hand edit as
/// it is made and offer the platforms as completions.
///
/// Written only when it differs from what is already there, so a normal start reads
/// one file and writes nothing.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn write_settings_schema(settings_file: &Path) {
    let path = settings_file.with_file_name(SETTINGS_SCHEMA_FILE);
    let mut text = match serde_json::to_string_pretty(&settings_schema()) {
        Ok(text) => text,
        Err(error) => {
            warn!("could not write the settings schema: {error}");
            return;
        }
    };
    text.push('\n');

    if std::fs::read_to_string(&path).is_ok_and(|existing| existing == text) {
        return;
    }

    match std::fs::write(&path, text) {
        Ok(()) => info!("settings schema: {}", path.display()),
        Err(error) => warn!("could not write {}: {error}", path.display()),
    }
}

/// Read the settings, creating the file with the defaults if it is not there.
///
/// Only an absent file is written. One that exists but cannot be read or parsed is
/// left exactly as it was: it is someone's own edit, and rewriting it to "fix" it
/// would throw that edit away. The app runs on the defaults for that start and says
/// what was wrong with the file.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn load_settings(path: &Path) -> Settings {
    match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(settings) => settings,
            Err(error) => {
                warn!(
                    "could not read the settings in {}: {error}; using the defaults",
                    path.display()
                );
                Settings::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let settings = Settings::default();
            create_settings(path, &settings);
            settings
        }
        Err(error) => {
            warn!(
                "could not open {}: {error}; using the defaults",
                path.display()
            );
            Settings::default()
        }
    }
}

/// Write the defaults to a settings file that was not there.
///
/// A failure is reported and the app carries on: the settings file is a
/// convenience, and none of the interface is waiting on one.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
fn create_settings(path: &Path, settings: &Settings) {
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        if let Err(error) = std::fs::create_dir_all(dir) {
            warn!("could not make {}: {error}", dir.display());
            return;
        }
    }

    let json = match settings.to_json() {
        Ok(json) => json,
        Err(error) => {
            warn!("could not write {}: {error}", path.display());
            return;
        }
    };

    match std::fs::write(path, json) {
        Ok(()) => info!(
            "no settings file yet: wrote the defaults to {}",
            path.display()
        ),
        Err(error) => warn!("could not write {}: {error}", path.display()),
    }
}

/// Say where the settings were found and what they say, so a hand edit that went
/// wrong is noticed rather than silently ignored.
///
/// Not on the web or on Android, where there is no settings file to have read —
/// the page has no writable directory beside it and the app reads its assets out
/// of the APK — so both run on the defaults.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn report_settings(settings: &Settings, path: &Path) {
    info!("settings: {}", path.display());
    let folders = settings.library_folders(path);
    if folders.is_empty() {
        info!(
            "library: no folders set yet - edit {} and add some to library.folders",
            path.display()
        );
        return;
    }

    info!(
        "library: {} folder{}, {}",
        folders.len(),
        if folders.len() == 1 { "" } else { "s" },
        if settings.library.nested {
            "searching subfolders"
        } else {
            "top level only"
        }
    );
    for folder in folders {
        info!("  {} ({})", folder.path.display(), folder.platform.slug());
    }
}
