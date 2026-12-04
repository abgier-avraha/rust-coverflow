//! libretro-thumbnails: the PlayStation 2 box art, and the index that names it.
//!
//! GameTDB publishes no PlayStation 2 art, so this is the second source:
//! `https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_2/master/Named_Boxarts/{NAME}.png`
//! is a flattened case, one per game, and needs no key, no cookie and no challenge.
//!
//! The names cannot be guessed from a title. They are No-Intro's own — `Final Fantasy X
//! (USA, Canada).png`, `Ratchet _ Clank (Europe) (En,Fr,De,Es,It) (v1.00).png` — so an
//! ampersand is written `_`, and the region, languages and version are all tags after
//! the title. The repository's own tree is therefore the index: two requests — the
//! branch's tree, then the `Named_Boxarts` subtree, which names every file — answered in
//! one go and kept under the user's data directory, so a start reads it rather than
//! asking again. It is read afresh once a month, since the pile only grows, and it is
//! held in memory once per run, so a folder of games parses it once.
//!
//! The tags then decide: the first region in [`REGIONS`] wins, a beta, demo or prototype
//! is never taken, and the shortest name breaks a tie, so the plain release beats a
//! re-release. A title with no file under any of that is not on the site, and the game
//! keeps its blank cover until another source finds one.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::library::Platform;
use crate::storage::{self, USER_SOURCE};

/// Where the box art is served from.
const RAW_ROOT: &str = "https://raw.githubusercontent.com/libretro-thumbnails";
/// Where a repository's own tree is asked for, to name every file in it.
const API_ROOT: &str = "https://api.github.com/repos/libretro-thumbnails";
/// The branch the box art is on.
const BRANCH: &str = "master";
/// The folders inside each repository that hold box art, sharpest first.
///
/// The 1024-wide set is a partial one — 115 of the PlayStation 2's 8,508 titles — so a
/// game is looked for in it first and falls back to the 512-wide scans for the rest.
const BOXART_FOLDERS: [&str; 2] = ["Named_Boxarts_1024", "Named_Boxarts"];
/// The shape of the index's own entries, so a cache written by a build that did not
/// name the folder — every entry a bare file name — is read again rather than taken for
/// the sharp set.
const INDEX_VERSION: u32 = 2;
/// The regions a cover is looked for, in order: the American release first, then the
/// English one, then the Japanese one. A title has several names with the same start, so
/// the first tag that matches is how one is chosen over another.
pub(crate) const REGIONS: [&str; 3] = ["(USA", "(Europe", "(Japan"];
/// The tags that mark something other than a release: never taken.
const NOT_A_RELEASE: [&str; 6] = ["(Beta", "(Demo", "(Proto", "(Unl", "(Sample", "(Test"];
/// How long a read index is kept before it is read again.
const INDEX_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// How long one request is given: the subtree is a few megabytes.
const FETCH_TIMEOUT: Duration = Duration::from_secs(60);
/// The PNG signature, so an error page served as a 200 is not kept as a cover.
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Under the user's data directory, where a fetched front cover is kept: the folder
/// [`crate::library::is_front_cover`] recognises, so the artwork's shape follows its
/// path.
pub(crate) const CACHE_DIR: &str = crate::library::FRONT_COVER_DIR;
pub(crate) const INDEX_DIR: &str = "covers/libretro/index";

/// What one fetch did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ThumbnailsFetched {
    /// On disk — already there, or fetched now — as the sleeve's asset path.
    OnDisk(String),
    /// No such title in the index, or no index to look one up in.
    Missing,
    /// The request or the write could not be made.
    Failed,
}

/// A title as the index's own key: lowercase ASCII alphanumerics alone.
///
/// `Ratchet & Clank` and `Ratchet _ Clank` are the same game however the two sides
/// punctuate it, and neither the ampersand nor the underscore survives here.
pub(crate) fn key(title: &str) -> String {
    title
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// The first entry that is the title's release, by [`REGIONS`] order and then by how
/// sharp it is.
///
/// An entry is the folder and the file name — `Named_Boxarts_1024/Ico (USA).png` — and a
/// file's name is its title, then its tags. The title alone is its key; the tags are then
/// read in order: a beta, demo, prototype or test is never a release, and of what is left
/// the earliest region in [`REGIONS`] wins, then the folder nearest the front of
/// [`BOXART_FOLDERS`], with the shorter name — the plain release rather than a re-release
/// — breaking a tie. The entry is returned exactly as the index has it, since the URL is
/// served case for case.
pub(crate) fn pick<'a>(files: &'a [String], title: &str) -> Option<&'a str> {
    let wanted = key(title);
    if wanted.is_empty() {
        return None;
    }

    files
        .iter()
        .filter_map(|entry| {
            let (folder, file) = entry.split_once('/')?;
            let stem = file.strip_suffix(".png")?;
            let name = stem.split(" (").next()?;
            if key(name) != wanted || NOT_A_RELEASE.iter().any(|tag| stem.contains(tag)) {
                return None;
            }

            let region = REGIONS
                .iter()
                .position(|region| stem.contains(region))
                .unwrap_or(REGIONS.len());
            let sharpness = BOXART_FOLDERS
                .iter()
                .position(|folder_at| *folder_at == folder)
                .unwrap_or(BOXART_FOLDERS.len());
            Some((region, sharpness, stem.len(), stem, entry.as_str()))
        })
        .min()
        .map(|(_, _, _, _, entry)| entry)
}

/// Where a cover is fetched from, for the folder and file the index has.
pub(crate) fn cover_url(repo: &str, entry: &str) -> String {
    format!("{RAW_ROOT}/{repo}/{BRANCH}/{}", encode_path(entry))
}

/// A path as a browser would send it: the separator kept, each segment escaped.
fn encode_path(path: &str) -> String {
    path.split('/').map(encode).collect::<Vec<_>>().join("/")
}

/// What a browser would send in a path: everything but the unreserved characters escaped.
fn encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            byte => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Where a cover lives, relative to the user data directory: what the asset server loads.
///
/// The sharp set's covers are kept beside the wide ones rather than over them — `-1024`
/// on the name — so a sharp cover arriving after the row was built is a *different*
/// asset, and the picture is swapped in that frame rather than being the wide image the
/// asset server already decoded.
pub(crate) fn cover_asset(platform: Platform, title: &str, sharp: bool) -> Option<String> {
    let key = key(title);
    if key.is_empty() {
        return None;
    }
    let suffix = if sharp { "-1024" } else { "" };
    Some(format!(
        "{USER_SOURCE}://{CACHE_DIR}/{}/{key}{suffix}.png",
        platform.slug()
    ))
}

/// Whether an index entry comes from the sharp set.
fn is_sharp(entry: &str) -> bool {
    entry.starts_with(&format!("{}/", BOXART_FOLDERS[0]))
}

/// Where a cover lives on disk, under the user data directory.
fn cache_file(user_root: &Path, asset: &str) -> Option<PathBuf> {
    let rest = asset
        .strip_prefix(USER_SOURCE)
        .and_then(|rest| rest.strip_prefix("://"))?;
    Some(user_root.join(rest))
}

/// A cover already fetched, as the asset path the sleeve can load.
///
/// Only a console with a repository here can have one, so a GameCube disc's sleeve is
/// never looked for in the front covers' folder.
pub(crate) fn cached(user_root: &Path, platform: Platform, title: &str) -> Option<String> {
    repo_for(platform)?;
    [true, false].into_iter().find_map(|sharp| {
        let asset = cover_asset(platform, title, sharp)?;
        cache_file(user_root, &asset)
            .filter(|file| file.is_file())
            .map(|_| asset)
    })
}

/// Whether a title's cover wants fetching: none on disk, or wide art where the index has a
/// sharp one to put in its place.
///
/// The index is read here, not fetched — a start with the network down keeps the wide
/// covers it already has rather than blanking them trying to do better.
pub(crate) fn wants_fetch(user_root: &Path, platform: Platform, title: &str) -> bool {
    let Some(repo) = repo_for(platform) else {
        return false;
    };
    let (Some(sharp), Some(wide)) = (
        cover_asset(platform, title, true),
        cover_asset(platform, title, false),
    ) else {
        return false;
    };
    if cache_file(user_root, &sharp).is_some_and(|file| file.is_file()) {
        return false;
    }
    if !cache_file(user_root, &wide).is_some_and(|file| file.is_file()) {
        return true;
    }
    index(user_root, repo)
        .and_then(|files| pick(files.as_slice(), title).map(is_sharp))
        .unwrap_or(false)
}

/// The repository a console's box art lives in, when libretro-thumbnails has one.
///
/// GameCube keeps to GameTDB, which has its American and English art by title id rather
/// than by name; the PlayStation 2 has no GameTDB art at all, so it comes from here.
pub(crate) fn repo_for(platform: Platform) -> Option<&'static str> {
    match platform {
        Platform::Ps2 => Some("Sony_-_PlayStation_2"),
        Platform::GameCube => None,
    }
}

/// A repository's own index: every box art it has, and when it was read.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Index {
    /// Which shape of entry this index holds: see [`INDEX_VERSION`].
    #[serde(default)]
    pub(crate) version: u32,
    /// When it was read, in seconds since the epoch.
    pub(crate) fetched: u64,
    /// Every box art, as the folder and the file name — `Named_Boxarts/Ico (USA).png`.
    pub(crate) files: Vec<String>,
}

/// The index of each repository this run has already read, so a folder of games reads
/// the file once rather than once per case.
static INDEXES: LazyLock<Mutex<HashMap<String, Arc<Vec<String>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

impl Index {
    /// Whether an index this old may be read rather than fetched again.
    pub(crate) fn fresh(&self, now: u64) -> bool {
        // An index from a build that wrote a different shape of entry says nothing about
        // where the sharp set is, so it is read again rather than trusted.
        if self.version != INDEX_VERSION {
            return false;
        }
        // A clock that has gone backwards is not a reason to throw the index away.
        now < self.fetched || now - self.fetched < INDEX_TTL.as_secs()
    }
}

/// Forget every index read so far: for a test that rewrites one and wants the next read to
/// see the rewrite. The app has no reason to.
#[cfg(test)]
pub(crate) fn forget_indexes() {
    if let Ok(mut indexes) = INDEXES.lock() {
        indexes.clear();
    }
}

/// The seconds since the epoch, as the index records them.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

/// Where a repository's index is kept, under the user data directory.
fn index_file(user_root: &Path, repo: &str) -> PathBuf {
    user_root.join(INDEX_DIR).join(format!("{repo}.json"))
}

/// Read a repository's index, fetching it when there is none or it has gone stale.
///
/// A fetch that fails falls back to the index from last time, so a start with the network
/// down still has the names it had before rather than a shelf of blank PlayStation 2 cases.
pub(crate) fn index(user_root: &Path, repo: &str) -> Option<Arc<Vec<String>>> {
    if let Some(files) = INDEXES
        .lock()
        .ok()
        .and_then(|indexes| indexes.get(repo).cloned())
    {
        return Some(files);
    }

    let path = index_file(user_root, repo);
    let read = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Index>(&text).ok())
        .map(|mut index| {
            // An index from a build that wrote a bare file name for every entry was all
            // wide art, so an offline start can still use it rather than blanking the row.
            for file in &mut index.files {
                if !file.contains('/') {
                    *file = format!("{}/{file}", BOXART_FOLDERS[1]);
                }
            }
            index
        });
    let files = match read {
        Some(index) if index.fresh(now()) => index.files,
        read => match fetch_index(repo) {
            Some(files) => {
                let index = Index {
                    version: INDEX_VERSION,
                    fetched: now(),
                    files,
                };
                let text = serde_json::to_string(&index).ok()?;
                if storage::write_atomic(&path, text.as_bytes()) {
                    info!(
                        "cover: {} libretro-thumbnails names for {repo} at {}",
                        index.files.len(),
                        path.display()
                    );
                }
                index.files
            }
            None => read.map(|index| index.files)?,
        },
    };

    let files = Arc::new(files);
    if let Ok(mut indexes) = INDEXES.lock() {
        indexes.insert(repo.to_string(), Arc::clone(&files));
    }
    Some(files)
}

/// Fetch one cover into the cache, unless the right one is already there.
///
/// The index is what a title is looked up in, so a game whose name was never read — a
/// PlayStation 2 disc not in the title database — is left alone rather than searched for
/// by its serial, which is not what the site files covers under.
///
/// Wide art already on disk is kept when the index has nothing sharper, and replaced when
/// it does: the sharp cover is written under its own name, so the sleeve is handed a new
/// asset path and the picture swaps in rather than waiting for the next start.
pub(crate) fn fetch(
    user_root: &Path,
    platform: Platform,
    title: Option<&str>,
) -> ThumbnailsFetched {
    let Some(title) = title.map(str::trim).filter(|title| !title.is_empty()) else {
        return ThumbnailsFetched::Missing;
    };
    let Some(repo) = repo_for(platform) else {
        return ThumbnailsFetched::Missing;
    };
    let (Some(sharp_asset), Some(wide_asset)) = (
        cover_asset(platform, title, true),
        cover_asset(platform, title, false),
    ) else {
        return ThumbnailsFetched::Missing;
    };
    let (Some(sharp_file), Some(wide_file)) = (
        cache_file(user_root, &sharp_asset),
        cache_file(user_root, &wide_asset),
    ) else {
        return ThumbnailsFetched::Missing;
    };
    if sharp_file.is_file() {
        info!("cover: {title} already cached at {}", sharp_file.display());
        return ThumbnailsFetched::OnDisk(sharp_asset);
    }

    // The wide cover, for when the index has nothing to put in its place.
    let wide = || {
        if wide_file.is_file() {
            info!("cover: {title} already cached at {}", wide_file.display());
            Some(ThumbnailsFetched::OnDisk(wide_asset.clone()))
        } else {
            None
        }
    };

    let Some(index) = index(user_root, repo) else {
        warn!("cover: no libretro-thumbnails index for {repo}");
        return wide().unwrap_or(ThumbnailsFetched::Missing);
    };
    let Some(name) = pick(index.as_slice(), title) else {
        info!("cover: {title} is not on libretro-thumbnails");
        return wide().unwrap_or(ThumbnailsFetched::Missing);
    };

    let sharp = is_sharp(name);
    let (asset, file) = if sharp {
        (sharp_asset, sharp_file)
    } else {
        (wide_asset, wide_file)
    };
    if file.is_file() {
        info!("cover: {title} already cached at {}", file.display());
        return ThumbnailsFetched::OnDisk(asset);
    }

    let url = cover_url(repo, name);
    info!("cover: {title} needs downloading from {url}");
    let bytes = match get_bytes(&url) {
        Ok(bytes) => bytes,
        Err(outcome) => return outcome,
    };
    if !bytes.starts_with(&PNG_MAGIC) {
        warn!("cover: {title} is not a PNG: not kept");
        return ThumbnailsFetched::Failed;
    }
    if !storage::write_atomic(&file, &bytes) {
        return ThumbnailsFetched::Failed;
    }
    if sharp {
        // The wide copy is no longer the sleeve for this title, and keeping it would only
        // be a second image of the same box.
        if let Some(old) =
            cover_asset(platform, title, false).and_then(|asset| cache_file(user_root, &asset))
        {
            let _ = std::fs::remove_file(old);
        }
    }
    info!("cover: {title} downloaded to {}", file.display());
    ThumbnailsFetched::OnDisk(asset)
}

/// One picture, or `Missing` when the file the index named is not served.
fn get_bytes(url: &str) -> Result<Vec<u8>, ThumbnailsFetched> {
    let response = match ureq::get(url)
        .timeout(FETCH_TIMEOUT)
        .set("User-Agent", "rust-coverflow")
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::Status(404, _)) => return Err(ThumbnailsFetched::Missing),
        Err(error) => {
            warn!("cover: could not reach {url}: {error}");
            return Err(ThumbnailsFetched::Failed);
        }
    };

    let mut bytes = Vec::new();
    if response.into_reader().read_to_end(&mut bytes).is_err() {
        return Err(ThumbnailsFetched::Failed);
    }
    Ok(bytes)
}

/// Read a repository's index once, so the batch behind it finds it already there.
pub(crate) fn warm_index(user_root: &Path, platform: Platform) {
    if let Some(repo) = repo_for(platform) {
        if let Some(files) = index(user_root, repo) {
            info!("cover: {} box arts indexed for {repo}", files.len());
        }
    }
}

/// Ask GitHub for a repository's tree: the branch, then each box art folder inside it —
/// the sharp one where it has the title, the wide one for everything else.
fn fetch_index(repo: &str) -> Option<Vec<String>> {
    let branch = get_json(&format!("{API_ROOT}/{repo}/git/trees/{BRANCH}"))?;
    let entries = branch["tree"].as_array()?;

    let mut files = Vec::new();
    for folder in BOXART_FOLDERS {
        let Some(sha) = entries
            .iter()
            .find(|entry| entry["path"] == folder)
            .and_then(|entry| entry["sha"].as_str())
        else {
            // A repository with no sharp set at all is not a failure: its wide one is
            // still the box art.
            continue;
        };
        let Some(subtree) = get_json(&format!("{API_ROOT}/{repo}/git/trees/{sha}?recursive=1"))
        else {
            continue;
        };
        let Some(tree) = subtree["tree"].as_array() else {
            continue;
        };

        files.extend(
            tree.iter()
                .filter_map(|entry| entry["path"].as_str())
                .filter(|path| path.ends_with(".png"))
                .map(|path| format!("{folder}/{path}")),
        );
    }

    (!files.is_empty()).then_some(files)
}

/// One JSON answer from the API.
fn get_json(url: &str) -> Option<serde_json::Value> {
    let response = match ureq::get(url)
        .timeout(FETCH_TIMEOUT)
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", "rust-coverflow")
        .call()
    {
        Ok(response) => response,
        Err(error) => {
            warn!("cover: could not read {url}: {error}");
            return None;
        }
    };

    let mut text = String::new();
    if response.into_reader().read_to_string(&mut text).is_err() {
        return None;
    }
    match serde_json::from_str(&text) {
        Ok(value) => Some(value),
        Err(error) => {
            warn!("cover: {url} did not answer with JSON: {error}");
            None
        }
    }
}
