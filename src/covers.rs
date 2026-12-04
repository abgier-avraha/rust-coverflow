//! GameTDB covers: fetching a disc's printed sleeve, and keeping it on disk.
//!
//! `https://www.gametdb.com/Wii/{GAMEID}` is the game's page — for GameCube discs as
//! well as Wii ones, since that is the route GameTDB uses for both — and it links the
//! flattened case at
//! `https://art.gametdb.com/wii/coverfullHQ/US/{GAMEID}.png`: back, spine and front
//! side by side, the shape `scripts/fetch_test_art.sh` builds for the demo sleeves.
//! That art URL is what is fetched: the page is HTML, and names the disc rather than
//! being the picture.
//!
//! Nothing here fetches for its own sake: a cover already in `assets/covers/gametdb/`
//! is read from there and no request is made, so the network is touched once per game
//! and never again. Covers are fetched in batches of [`FETCH_BATCH`], and the art is
//! third-party copyrighted material like the test sleeves, so the cache is gitignored
//! rather than committed.
//!
//! Each cover says where it stands as it goes: whether it was already cached, whether
//! it needs downloading, where it downloaded to, and what went wrong when it could not
//! be written, read, or had no art on GameTDB.
//!
//! TODO: the folder is Wii and GameCube only — GameTDB publishes no PlayStation 2
//! art, so a PS2 image keeps its blank cover — and the regions are fixed at `US` then
//! `EN`. A region setting beside `library.folders` would choose them per folder, and a
//! PS2 provider (`ScreenScraper`, `TheGamesDB`) would fill the same cache by the same
//! key.

use bevy::prelude::*;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::library::{Platform, CONSOLES};
use crate::libretro::{self, ThumbnailsFetched};
use crate::storage::{self, USER_SOURCE};

/// Where GameTDB's pages live: what names a disc and links its art.
const GAMETDB_SITE: &str = "https://www.gametdb.com";
/// Where GameTDB serves its covers.
const GAMETDB_ROOT: &str = "https://art.gametdb.com";
/// The media type: the whole flattened case, back | spine | front.
const GAMETDB_COVER: &str = "coverfullHQ";
/// The regions a cover is looked for, in order: the American release first, then the
/// English one. A title id does not say which region a disc is, so the first that has
/// art wins; a region setting beside `library.folders` would choose the order later.
pub(crate) const GAMETDB_REGIONS: [&str; 2] = ["US", "EN"];
/// The route GameTDB uses for a game's page, and the art host's folder for a console's
/// art. Both Wii and GameCube discs go through `wii` on the art host: there is no `gc`
/// folder there, and `www.gametdb.com/GC/{id}` only redirects to this one.
const GAMETDB_CONSOLES: &str = "Wii";
/// Under the user's data directory, where a fetched cover is kept: keyed by console,
/// region and id. Not under `assets/`, which is a source folder and may be read-only.
pub(crate) const CACHE_DIR: &str = "covers/gametdb";
/// The PNG signature, so an error page served as a 200 is not kept as a cover.
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// How long one request is given: long enough for a slow link, short enough that a
/// dead one is noticed before a folder of covers has each waited it out.
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
/// The most covers one start will fetch, so a folder of thousands does not hold
/// the first launch up behind a queue of requests. A later start picks up the rest.
const MAX_FETCHES_PER_RUN: usize = 100;
/// How many covers are in flight at once: enough that a slow link stays busy, few
/// enough that GameTDB does not see a burst. Each batch is joined before the next
/// starts, so a failure stops the run rather than racing on behind it.
pub(crate) const FETCH_BATCH: usize = 10;

/// A console GameTDB publishes covers for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GameTdb {
    GameCube,
    /// No Wii console in [`crate::library::CONSOLES`] yet, so nothing names this
    /// variant outside a test — the folder and its URL are ready for the console
    /// that will.
    #[allow(dead_code)]
    Wii,
}

impl GameTdb {
    /// The folder the console's covers live under, in the local cache.
    pub(crate) fn slug(self) -> &'static str {
        match self {
            GameTdb::GameCube => "gc",
            GameTdb::Wii => "wii",
        }
    }

    /// The game's page on the site, or `None` for an id that could not be a title id.
    ///
    /// Both consoles go through the `Wii` route: GameTDB serves GameCube discs there
    /// too, and `www.gametdb.com/GC/{id}` only redirects to it.
    pub(crate) fn page_url(self, id: &str) -> Option<String> {
        id_is_a_title_id(id).then(|| format!("{GAMETDB_SITE}/{GAMETDB_CONSOLES}/{id}"))
    }

    /// The cover's own URL, for an id that could be a title id.
    ///
    /// The art host keeps both consoles under `wii`; the page's own HQ link is this
    /// URL, and `gc` is not a folder there at all.
    pub(crate) fn cover_url(self, region: &str, id: &str) -> Option<String> {
        id_is_a_title_id(id).then(|| {
            format!(
                "{GAMETDB_ROOT}/{}/{GAMETDB_COVER}/{region}/{id}.png",
                GAMETDB_CONSOLES.to_ascii_lowercase()
            )
        })
    }
}

/// Whether a string could be a disc's title id: six or fewer ASCII alphanumerics.
///
/// Six is what GameCube and Wii discs carry — `GALE01`, `RZDE01` — and what the
/// scanner reads. Anything else is a file name, not an id, and is not put in a URL.
pub(crate) fn id_is_a_title_id(id: &str) -> bool {
    (4..=6).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Which GameTDB console, if any, a platform's covers come from.
pub(crate) fn console_for(platform: Platform) -> Option<GameTdb> {
    match platform {
        Platform::GameCube => Some(GameTdb::GameCube),
        // GameTDB publishes no PlayStation 2 art, so a PS2 image keeps its blank cover.
        Platform::Ps2 => None,
    }
}

/// Where a cover lives, relative to the user data directory: what the asset server
/// loads, through the `user` source registered beside `assets`.
pub(crate) fn cover_asset(console: GameTdb, region: &str, id: &str) -> Option<String> {
    id_is_a_title_id(id).then(|| {
        format!(
            "{USER_SOURCE}://{CACHE_DIR}/{}/{region}/{id}.png",
            console.slug()
        )
    })
}

/// Where a cover lives on disk, under the user data directory.
fn cover_file(user_root: &Path, console: GameTdb, region: &str, id: &str) -> Option<PathBuf> {
    cover_asset(console, region, id).map(|asset| {
        let asset = asset
            .strip_prefix(USER_SOURCE)
            .and_then(|rest| rest.strip_prefix("://"))
            .unwrap_or(&asset);
        user_root.join(asset)
    })
}

/// A cover that is already on disk, as the asset path the sleeve can be loaded from.
///
/// No request is made: this is the whole of what a start costs once the cache is
/// filled. The regions are tried in [`GAMETDB_REGIONS`] order, so a cover fetched
/// under the secondary region is found again without asking for the primary one.
pub(crate) fn cached(user_root: &Path, platform: Platform, id: &str) -> Option<String> {
    let console = console_for(platform)?;
    GAMETDB_REGIONS.iter().find_map(|region| {
        cover_file(user_root, console, region, id)
            .is_some_and(|file| file.is_file())
            .then(|| cover_asset(console, region, id))
            .flatten()
    })
}

/// What one cover's fetch did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fetched {
    /// On disk — either already there, or fetched now — as the sleeve's asset path.
    OnDisk(String),
    /// No source has a cover for this disc.
    Missing,
    /// The request or the write could not be made: the network or the disk is out.
    Failed,
}

/// Fetch one cover into the cache, unless it is already there.
///
/// GameTDB first for the consoles it publishes — GameCube and Wii — then
/// libretro-thumbnails by name, which is the only source a PlayStation 2 disc has. A
/// name that could not be read is left to GameTDB alone, since that is the only source
/// that takes a title id.
pub(crate) fn fetch(
    user_root: &Path,
    platform: Platform,
    id: &str,
    title: Option<&str>,
) -> Fetched {
    if let Some(asset) = cached(user_root, platform, id) {
        info!("cover: {id} already cached at {asset}");
        return Fetched::OnDisk(asset);
    }

    let gametdb = fetch_gametdb(user_root, platform, id);
    if !matches!(gametdb, Fetched::Missing) {
        return gametdb;
    }

    match libretro::fetch(user_root, platform, title) {
        ThumbnailsFetched::OnDisk(asset) => Fetched::OnDisk(asset),
        ThumbnailsFetched::Missing => Fetched::Missing,
        ThumbnailsFetched::Failed => Fetched::Failed,
    }
}

/// One cover as GameTDB has it: the primary region, then the secondary.
fn fetch_gametdb(user_root: &Path, platform: Platform, id: &str) -> Fetched {
    let Some(console) = console_for(platform) else {
        return Fetched::Missing;
    };

    if let Some(page) = console.page_url(id) {
        info!("cover: {id} is named at {page}");
    }

    // A disc whose American art is missing often has English art, and a 404 costs one
    // request to learn.
    for region in GAMETDB_REGIONS {
        let (Some(url), Some(asset), Some(file)) = (
            console.cover_url(region, id),
            cover_asset(console, region, id),
            cover_file(user_root, console, region, id),
        ) else {
            return Fetched::Missing;
        };

        info!("cover: {id} needs downloading from {url}");
        let response = match ureq::get(&url).timeout(FETCH_TIMEOUT).call() {
            Ok(response) => response,
            Err(ureq::Error::Status(404, _)) => {
                // Not an error worth a warning: GameTDB simply has no art in this
                // region, so the next one is tried.
                info!("cover: {id} has no {region} art, trying the next region");
                continue;
            }
            Err(error) => {
                warn!("cover: {id} could not be downloaded from {url}: {error}");
                return Fetched::Failed;
            }
        };

        let mut bytes = Vec::new();
        if let Err(error) = response.into_reader().read_to_end(&mut bytes) {
            warn!("cover: {id} could not be read from {url}: {error}");
            return Fetched::Failed;
        }

        if store(&file, &bytes) {
            info!("cover: {id} downloaded to {}", file.display());
            return Fetched::OnDisk(asset);
        }
        return Fetched::Failed;
    }

    info!("cover: {id} is not on GameTDB");
    Fetched::Missing
}

/// Write cover bytes to disk, if they really are a PNG.
///
/// Written through [`storage::write_atomic`], so a fetch cut off halfway cannot leave
/// half an image where the next start would find it and never try again. Public within
/// the crate so a test can fill the cache without a request.
pub(crate) fn store(file: &Path, bytes: &[u8]) -> bool {
    if !bytes.starts_with(&PNG_MAGIC) {
        warn!("the cover at {} is not a PNG: not kept", file.display());
        return false;
    }

    storage::write_atomic(file, bytes)
}

/// What a start's cover run did, for the scan to say in one line.
#[derive(Default)]
pub(crate) struct CoverRun {
    pub(crate) fetched: usize,
    pub(crate) cached: usize,
    pub(crate) missing: usize,
    pub(crate) skipped: usize,
    /// Whether the run stopped early: the network failed, or [`MAX_FETCHES_PER_RUN`]
    /// was reached. The rest are fetched by a later start.
    pub(crate) stopped: bool,
}

/// Fill the cache for every game that has a title id, or a name a source can search by.
///
/// `on_cover` is called for each cover fetched now, with the console and the game's
/// position in that console's row — what the app needs to swap the picture in while
/// the row is already standing.
pub(crate) fn cache(
    user_root: &Path,
    games: &[crate::scanner::ScannedGame],
    mut on_cover: impl FnMut(usize, usize, usize, &str),
) -> CoverRun {
    let mut run = CoverRun::default();
    // Each console's games keep shelf order, so a game's position in its row is how
    // many of that console came before it.
    let mut next = vec![0usize; CONSOLES.len()];
    let mut jobs: Vec<(usize, usize, usize, Platform, String, Option<String>)> = Vec::new();

    for (game_index, game) in games.iter().enumerate() {
        let console = game.platform.console();
        let index = next[console];
        next[console] += 1;

        let Some(id) = game.title_id.as_deref() else {
            run.skipped += 1;
            continue;
        };
        let title = game
            .title
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty());
        // GameTDB takes a title id; libretro-thumbnails takes a name. A game with neither
        // a GameTDB console nor a name has nothing to ask anything with.
        let askable = console_for(game.platform).is_some()
            || (libretro::repo_for(game.platform).is_some() && title.is_some());
        if !askable {
            run.skipped += 1;
            continue;
        }
        let already = cached(user_root, game.platform, id)
            .or_else(|| title.and_then(|title| libretro::cached(user_root, game.platform, title)));
        // Wide art the index has a sharp version of is not done: it is fetched again, and
        // the case is handed the sharper picture when it lands.
        let outdated =
            title.is_some_and(|title| libretro::wants_fetch(user_root, game.platform, title));
        if already.is_some() && !outdated {
            run.cached += 1;
            info!("cover: {id} already cached");
            continue;
        }
        if jobs.len() >= MAX_FETCHES_PER_RUN {
            run.skipped += 1;
            run.stopped = true;
            continue;
        }

        jobs.push((
            game_index,
            console,
            index,
            game.platform,
            id.to_string(),
            title.map(str::to_string),
        ));
    }

    // The index is one answer for the whole folder rather than one per game, so it is
    // read here, once, before any of the batch asks the site by name.
    let mut warmed = [false; CONSOLES.len()];
    for (_, _, _, platform, _, title) in &jobs {
        if title.is_some() && libretro::repo_for(*platform).is_some() && !warmed[platform.console()]
        {
            warmed[platform.console()] = true;
            libretro::warm_index(user_root, *platform);
        }
    }

    // Ten at a time, and each batch joined before the next: a slow link stays busy, a
    // failure stops the run rather than racing on behind it, and the sources see no more
    // than `FETCH_BATCH` requests at once.
    for batch in jobs.chunks(FETCH_BATCH) {
        let fetched: Vec<Fetched> = std::thread::scope(|scope| {
            let handles: Vec<_> = batch
                .iter()
                .map(|(_, _, _, platform, id, title)| {
                    scope.spawn(move || fetch(user_root, *platform, id, title.as_deref()))
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap_or(Fetched::Failed))
                .collect()
        });

        for ((game_index, console, index, _, _, _), outcome) in batch.iter().zip(fetched) {
            match outcome {
                Fetched::OnDisk(asset) => {
                    run.fetched += 1;
                    on_cover(*game_index, *console, *index, &asset);
                }
                Fetched::Missing => run.missing += 1,
                Fetched::Failed => run.stopped = true,
            }
        }
        if run.stopped {
            break;
        }
    }

    run
}
