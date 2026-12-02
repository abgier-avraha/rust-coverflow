//! Finding the games in the folders `settings.json` names.
//!
//! Walks each library folder — top level only, or down into its own folders when
//! `library.nested` says so — keeps the files whose extension is one the folder's
//! platform accepts, and reads each one's title id out of the image. Nothing here
//! puts a case on the shelf yet: the row is still built from `library.rs`'s list;
//! this is what that list is going to be built from.
//!
//! TODO: the compressed images are not scanned yet — Dolphin's `.rvz`, `.ciso` and
//! MAME's `.chd`. Each is seekable by block (RVZ's group table, CISO's block table,
//! CHD's hunk map), so a chunk-based decompressor could read just the blocks the
//! title id lives in — the first blocks for a GameCube disc header, the volume
//! descriptor, root directory and `SYSTEM.CNF` sectors for a PlayStation 2 one — and
//! hand the recovered bytes to the same readers below. That is the piece
//! `Platform::extensions` is waiting on before the compressed extensions can join
//! the lists.

use bevy::prelude::*;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::library::{Platform, Shelf, ShelfGame, CONSOLES};
use crate::settings::{LibraryFolder, Settings};

/// One game found in a library folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScannedGame {
    /// The image itself.
    pub(crate) path: PathBuf,
    /// The console it is for, from the folder it was found in.
    pub(crate) platform: Platform,
    /// The disc's own title id, when it could be read: `GALE01` for a GameCube
    /// image, `SLUS-20413` for a PlayStation 2 one.
    pub(crate) title_id: Option<String>,
}

/// Everything the scan found, for the app to log — and, in time, to put on the
/// shelf.
#[derive(Resource, Debug)]
pub(crate) struct ScannedLibrary(pub(crate) Vec<ScannedGame>);

impl ScannedLibrary {
    /// The scan as shelves: each image under the console its folder named, with the
    /// title id as its title and a blank cover.
    ///
    /// There is no artwork or metadata yet, so the words under the title and the
    /// paragraph in the detail view are empty, and the case draws [`blank_cover_texture`].
    /// An image whose title id could not be read is labelled with its file's own name,
    /// which is at least the name it has on disk.
    pub(crate) fn shelf(&self) -> Shelf {
        let mut shelves: Vec<Vec<ShelfGame>> = CONSOLES.iter().map(|_| Vec::new()).collect();
        for game in &self.0 {
            let title = game.title_id.clone().unwrap_or_else(|| {
                game.path
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "?".to_string())
            });
            shelves[game.platform.console()].push(ShelfGame {
                title,
                meta: String::new(),
                blurb: String::new(),
                sleeve: None,
                slug: None,
            });
        }
        Shelf(shelves)
    }
}

/// Scan every folder in `settings`, in the order they were written.
pub(crate) fn scan_library(settings: &Settings, settings_file: &Path) -> ScannedLibrary {
    let mut games = Vec::new();
    for folder in settings.library_folders(settings_file) {
        scan_folder(&folder, settings.library.nested, &mut games);
    }

    // Two folders that overlap, or the same folder listed twice, must not put the
    // same image on the shelf twice.
    games.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then_with(|| a.platform.slug().cmp(b.platform.slug()))
    });
    games.dedup_by(|a, b| a.path == b.path && a.platform == b.platform);

    ScannedLibrary(games)
}

/// One library folder's images, walking down into it when `nested` says so.
fn scan_folder(folder: &LibraryFolder, nested: bool, games: &mut Vec<ScannedGame>) {
    if !folder.path.is_dir() {
        warn!(
            "library folder {} for {} is not a folder",
            folder.path.display(),
            folder.platform.slug()
        );
        return;
    }

    // A stack rather than recursion: a ROM folder can be deep, and this keeps the
    // depth off the call stack.
    let mut pending = vec![folder.path.clone()];
    while let Some(directory) = pending.pop() {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                warn!("could not read {}: {error}", directory.display());
                continue;
            }
        };

        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .collect();
        // Read in name order, so scanning the same folder twice reads the same way.
        paths.sort();

        for path in paths {
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) => {
                    warn!("could not look at {}: {error}", path.display());
                    continue;
                }
            };

            // A linked folder can lead back round into one already walked, so links
            // are left out entirely: a ROM library is made of real folders.
            if metadata.file_type().is_symlink() {
                continue;
            }

            if metadata.is_dir() {
                if nested {
                    pending.push(path);
                }
                continue;
            }
            if !metadata.is_file() || !accepted(folder.platform, &path) {
                continue;
            }

            games.push(ScannedGame {
                title_id: read_title_id(folder.platform, &path),
                path,
                platform: folder.platform,
            });
        }
    }
}

/// Whether a file's extension is one its platform accepts.
fn accepted(platform: Platform, path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            platform
                .extensions()
                .iter()
                .any(|accepted| accepted.eq_ignore_ascii_case(extension))
        })
}

/// Where a GameCube disc image keeps its title id: the six bytes at offset `0x0000`
/// of the disc header — the four-character game code and the two-character maker
/// code, `GALE01` for *Star Fox Adventures*.
pub(crate) const GAMECUBE_TITLE_ID_OFFSET: u64 = 0x0000;
/// The length of that id, in bytes.
pub(crate) const GAMECUBE_TITLE_ID_LENGTH: usize = 6;

/// Read a game's title id, the way its platform writes it down.
///
/// A GameCube image carries it in the disc header at a fixed offset, so it is a read
/// of six bytes. A PlayStation 2 image carries no title id in the image itself: it
/// is in `SYSTEM.CNF` on the disc's ISO 9660 filesystem — `BOOT2 =
/// cdrom0:\SLUS_204.13;1` — so it is read out of the filesystem instead.
///
/// TODO: both readers below expect the raw layout of a disc image. A compressed
/// container is a wrapper around that layout, so the same offsets only become valid
/// after its chunks have been decompressed — see the module docs.
pub(crate) fn read_title_id(platform: Platform, path: &Path) -> Option<String> {
    match platform {
        Platform::GameCube => read_gamecube_title_id(path),
        Platform::Ps2 => read_ps2_title_id(path),
    }
}

/// The six bytes at offset `0x0000` of a GameCube disc header.
///
/// TODO: on a `.rvz` this offset is inside the first decompressed group rather than
/// in the file, so this reader cannot see it until the group table has been followed
/// and that group decoded.
fn read_gamecube_title_id(path: &Path) -> Option<String> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) => {
            warn!("could not open {}: {error}", path.display());
            return None;
        }
    };

    let mut id = [0u8; GAMECUBE_TITLE_ID_LENGTH];
    if let Err(error) = file
        .seek(SeekFrom::Start(GAMECUBE_TITLE_ID_OFFSET))
        .and_then(|_| file.read_exact(&mut id))
    {
        warn!(
            "could not read the disc header of {}: {error}",
            path.display()
        );
        return None;
    }

    // The id is ASCII: a game code of letters and digits and a maker code of digits.
    // Anything else is not a disc image's header, so there is nothing to report.
    if !id.iter().all(u8::is_ascii_graphic) {
        warn!(
            "{} has no GameCube title id at 0x{GAMECUBE_TITLE_ID_OFFSET:04X}",
            path.display()
        );
        return None;
    }

    String::from_utf8(id.to_vec()).ok()
}

/// The sector size of the ISO 9660 filesystems a PlayStation 2 disc uses.
const ISO_SECTOR: u64 = 2048;
/// The Primary Volume Descriptor is the first descriptor, at sector 16.
const ISO_PVD_LBA: u64 = 16;
/// Where the root directory's record begins inside the volume descriptor.
const ISO_ROOT_RECORD: usize = 156;
/// The fixed part of a directory record, plus its one-byte name.
const ISO_RECORD_MIN: usize = 34;
/// The largest root directory, and the largest `SYSTEM.CNF`, worth reading: past
/// these the file is not a disc image this understands.
const ISO_ROOT_LIMIT: usize = 16 * 1024 * 1024;
const ISO_CNF_LIMIT: usize = 64 * 1024;

/// A PlayStation 2 title id, out of `SYSTEM.CNF` on the disc.
///
/// There is no byte offset to read: the id lives in a file, and finding that file
/// means walking the image's ISO 9660 root directory — the Primary Volume Descriptor
/// at sector 16, its root record, then the directory's own records.
///
/// TODO: on a `.ciso` or `.chd` these sectors are compressed blocks. The block table
/// or hunk map has to be followed to the block holding sector 16, then to the blocks
/// holding the root directory and `SYSTEM.CNF`, and only those decoded; the ISO 9660
/// parsing above the sectors does not change.
fn read_ps2_title_id(path: &Path) -> Option<String> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) => {
            warn!("could not open {}: {error}", path.display());
            return None;
        }
    };

    let mut pvd = [0u8; ISO_SECTOR as usize];
    if let Err(error) = file
        .seek(SeekFrom::Start(ISO_PVD_LBA * ISO_SECTOR))
        .and_then(|_| file.read_exact(&mut pvd))
    {
        warn!(
            "could not read the volume descriptor of {}: {error}",
            path.display()
        );
        return None;
    }

    if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
        warn!(
            "{} is not an ISO 9660 image: no primary volume descriptor at sector {}",
            path.display(),
            ISO_PVD_LBA
        );
        return None;
    }

    let root = &pvd[ISO_ROOT_RECORD..];
    if (root[0] as usize) < ISO_RECORD_MIN {
        warn!("{} has no root directory record", path.display());
        return None;
    }
    let extent = u32::from_le_bytes(root[2..6].try_into().ok()?) as u64;
    let size = u32::from_le_bytes(root[10..14].try_into().ok()?) as u64;

    let Some((cnf, length)) = find_system_cnf(&mut file, extent, size) else {
        warn!("{} has no SYSTEM.CNF in its root directory", path.display());
        return None;
    };
    read_boot2(&mut file, cnf, length)
}

/// Find `SYSTEM.CNF` in the root directory: its extent and its size in bytes.
fn find_system_cnf(file: &mut File, extent: u64, size: u64) -> Option<(u64, u64)> {
    let size = usize::try_from(size).ok()?;
    if size == 0 || size > ISO_ROOT_LIMIT {
        return None;
    }

    let mut directory = vec![0u8; size];
    file.seek(SeekFrom::Start(extent.checked_mul(ISO_SECTOR)?))
        .ok()?;
    file.read_exact(&mut directory).ok()?;

    let mut offset = 0;
    while offset + ISO_RECORD_MIN <= directory.len() {
        let record_length = directory[offset] as usize;
        if record_length == 0 {
            // The rest of this sector is padding: records resume at the next one.
            offset = (offset / ISO_SECTOR as usize + 1) * ISO_SECTOR as usize;
            continue;
        }
        if record_length < ISO_RECORD_MIN || offset + record_length > directory.len() {
            return None;
        }

        let record = &directory[offset..offset + record_length];
        let name_length = record[32] as usize;
        if 33 + name_length <= record.len() {
            let name = &record[33..33 + name_length];
            if name.eq_ignore_ascii_case(b"SYSTEM.CNF;1") {
                let extent = u32::from_le_bytes(record[2..6].try_into().ok()?) as u64;
                let length = u32::from_le_bytes(record[10..14].try_into().ok()?) as u64;
                return Some((extent, length));
            }
        }

        offset += record_length;
    }

    None
}

/// Read `SYSTEM.CNF` and take the game's id out of its `BOOT2` line.
fn read_boot2(file: &mut File, extent: u64, size: u64) -> Option<String> {
    let size = usize::try_from(size).ok()?;
    if size == 0 || size > ISO_CNF_LIMIT {
        return None;
    }

    let mut text = vec![0u8; size];
    file.seek(SeekFrom::Start(extent.checked_mul(ISO_SECTOR)?))
        .ok()?;
    file.read_exact(&mut text).ok()?;
    parse_boot2(&String::from_utf8_lossy(&text))
}

/// The title id in a `SYSTEM.CNF`, normalised to the usual form: the last path
/// element of the `BOOT2` line (`BOOT` on some discs), without its `;1` version, and
/// written `SLUS-20413` rather than `SLUS_204.13`.
pub(crate) fn parse_boot2(text: &str) -> Option<String> {
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if !key.trim().eq_ignore_ascii_case("BOOT2") && !key.trim().eq_ignore_ascii_case("BOOT") {
            continue;
        }

        let file = value.trim().rsplit(['\\', '/']).next()?;
        let id = file.split(';').next()?.trim();
        if id.is_empty() {
            return None;
        }
        return Some(normalise_title_id(id));
    }

    None
}

/// `SLUS_204.13` -> `SLUS-20413`: the alphanumerics alone, with the serial's letter
/// prefix set off by a hyphen.
fn normalise_title_id(id: &str) -> String {
    let clean: String = id
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase();

    match clean.find(|character: char| character.is_ascii_digit()) {
        Some(prefix) if prefix > 0 && prefix < clean.len() => {
            format!("{}-{}", &clean[..prefix], &clean[prefix..])
        }
        _ => clean,
    }
}

/// Say what the scan found, for the log. A folder of thousands of images is cut
/// short rather than printing every one of them.
pub(crate) fn report_scanned(games: &ScannedLibrary) {
    if games.0.is_empty() {
        info!("library: no game images found");
        return;
    }

    info!(
        "library: {} game{} found",
        games.0.len(),
        if games.0.len() == 1 { "" } else { "s" }
    );

    const SHOWN: usize = 50;
    for game in games.0.iter().take(SHOWN) {
        info!(
            "  {:<10} {} ({})",
            game.title_id.as_deref().unwrap_or("?"),
            game.path.display(),
            game.platform.slug()
        );
    }
    if games.0.len() > SHOWN {
        info!("  ... and {} more", games.0.len() - SHOWN);
    }
}
