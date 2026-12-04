//! Tests for everything above.
//!
//! One module's worth of tests for the whole crate, so that every test can
//! see everything: splitting the code up is about reading it, not hiding it.

use bevy::asset::RenderAssetUsages;
use bevy::input::mouse::MouseScrollUnit;
use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::mesh::{Indices, VertexAttributeValues};
use bevy::render::render_resource::{Extent3d, Face, TextureDimension, TextureFormat};
use std::f32::consts::PI;
use std::path::{Path, PathBuf};

use crate::backdrop::*;
use crate::cli::*;
use crate::libretro;
use crate::libretro::{cover_url, key, pick, repo_for, Index, REGIONS};

use crate::covers::*;
use crate::debug::*;
use crate::detail::*;
use crate::gamecube::*;
use crate::hud::*;
use crate::input::*;
use crate::library::*;
use crate::outline::*;
use crate::pad::*;
use crate::popup::*;
use crate::prompts::*;
use crate::row::*;
use crate::scanner::*;
use crate::scene::*;
use crate::settings::*;
use crate::storage::*;
use crate::theme::*;
use bevy::input::keyboard::{KeyCode, NativeKeyCode};

// Only the layout tests need the case's dimensions: everything else in the
// binary works through `CaseMeshes`.
use crate::gamecube::{CASE_D, CASE_W};

/// Throwaway tree containing the marker file that proves a directory is the
/// assets root: `<root>/assets/textures/gamecube/<first game>/wrap.jpg`.
///
/// Built through `artwork_marker` itself, so the fixture cannot drift out of
/// step with what the lookup actually probes for.
fn scratch_art_tree(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("rust-coverflow-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let sleeve = artwork_marker(&root);
    std::fs::create_dir_all(sleeve.parent().expect("sleeve folder")).expect("create scratch tree");
    std::fs::write(&sleeve, b"stand-in for the scan").expect("write marker");
    root
}

fn scratch_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rust-coverflow-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// A cover's bytes as far as the cache is concerned: the signature is what a store
/// checks, and the tests only ever ask whether the file is there, not whether a
/// picture is in it.
const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\nnot really a picture";

/// A GameCube image with just enough of a disc header to carry a title id.
fn scratch_gamecube_image(root: &Path, name: &str, id: &[u8; 6]) -> PathBuf {
    let path = root.join(name);
    let mut image = vec![0u8; 4096];
    image[..GAMECUBE_TITLE_ID_LENGTH].copy_from_slice(id);
    std::fs::write(&path, image).expect("write a GameCube image");
    path
}

/// Where a `user://` cover asset lives on disk, under a scratch data root.
fn cover_in(root: &Path, asset: &str) -> PathBuf {
    root.join(asset.strip_prefix("user://").expect("a user asset path"))
}

/// The same image with the game's name in its disc header, at `0x0020`.
fn scratch_gamecube_disc(root: &Path, name: &str, id: &[u8; 6], title: &str) -> PathBuf {
    let path = scratch_gamecube_image(root, name, id);
    let mut image = std::fs::read(&path).expect("read the GameCube image");
    let title = title.as_bytes();
    image[GAMECUBE_NAME_OFFSET as usize..GAMECUBE_NAME_OFFSET as usize + title.len()]
        .copy_from_slice(title);
    std::fs::write(&path, image).expect("write the game's name");
    path
}

/// A PlayStation 2 image with just enough of an ISO 9660 filesystem: a primary
/// volume descriptor at sector 16, a root directory at 18 holding `SYSTEM.CNF;1`,
/// and the file at 19. The sector size, the offsets and the 34-byte root record are
/// the ones the scanner reads.
fn scratch_ps2_image(root: &Path, name: &str, cnf: &str) -> PathBuf {
    const SECTOR: usize = 2048;
    const PVD_LBA: usize = 16;
    const ROOT_LBA: usize = 18;
    const CNF_LBA: usize = 19;

    let path = root.join(name);
    let mut image = vec![0u8; SECTOR * 20];

    let pvd = PVD_LBA * SECTOR;
    image[pvd] = 1;
    image[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
    image[pvd + 6] = 1;
    let root_record = pvd + 156;
    image[root_record] = 34;
    image[root_record + 2..root_record + 6].copy_from_slice(&(ROOT_LBA as u32).to_le_bytes());
    image[root_record + 10..root_record + 14].copy_from_slice(&(SECTOR as u32).to_le_bytes());
    image[root_record + 32] = 1;
    image[root_record + 33] = 0;

    let directory = ROOT_LBA * SECTOR;
    let file_name = b"SYSTEM.CNF;1";
    image[directory] = (33 + file_name.len()) as u8;
    image[directory + 2..directory + 6].copy_from_slice(&(CNF_LBA as u32).to_le_bytes());
    image[directory + 10..directory + 14].copy_from_slice(&(cnf.len() as u32).to_le_bytes());
    image[directory + 32] = file_name.len() as u8;
    image[directory + 33..directory + 33 + file_name.len()].copy_from_slice(file_name);

    let data = CNF_LBA * SECTOR;
    image[data..data + cnf.len()].copy_from_slice(cnf.as_bytes());

    std::fs::write(&path, image).expect("write a PlayStation 2 image");
    path
}

/// Scan one folder as if it were the only entry in `settings.json`.
fn scan_one(folder: &Path, platform: Platform, nested: bool) -> ScannedLibrary {
    scan_one_with(None, folder, platform, nested)
}

/// The same, with an assets root to read the PS2 titles from, and a user data
/// directory to find covers in.
fn scan_one_owned(
    asset_root: Option<&Path>,
    user_root: Option<&Path>,
    folder: &Path,
    platform: Platform,
    nested: bool,
) -> ScannedLibrary {
    let settings = Settings {
        library: LibrarySettings {
            folders: vec![LibraryFolder {
                path: folder.to_path_buf(),
                platform,
            }],
            nested,
        },
    };
    let titles = TitleDb::load(asset_root);
    scan_library(&settings, Path::new("settings.json"), user_root, &titles)
}

/// Scan one folder with an assets root beside it and nowhere to look for covers.
fn scan_one_with(
    asset_root: Option<&Path>,
    folder: &Path,
    platform: Platform,
    nested: bool,
) -> ScannedLibrary {
    scan_one_owned(asset_root, None, folder, platform, nested)
}

#[test]
fn asset_root_is_found_beside_the_executable() {
    let root = scratch_art_tree("beside");
    assert_eq!(
        locate_asset_root(None, Some(&root), None, None).as_deref(),
        Some(root.as_path())
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn asset_root_is_found_by_walking_up_from_the_executable() {
    let root = scratch_art_tree("walk");
    // Mimics target/x86_64-pc-windows-gnu/release/rust-coverflow.exe, which
    // is how the exe is reached during development.
    let exe_dir = root
        .join("target")
        .join("x86_64-pc-windows-gnu")
        .join("release");
    std::fs::create_dir_all(&exe_dir).expect("create exe dir");

    assert_eq!(
        locate_asset_root(None, Some(&exe_dir), None, None).as_deref(),
        Some(root.as_path())
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_explicit_assets_path_wins() {
    let root = scratch_art_tree("override");
    let elsewhere = scratch_dir("override-elsewhere");

    // Passing either the root or the `assets` directory itself is accepted.
    for given in [root.clone(), root.join("assets")] {
        let normalised = as_asset_root(given);
        assert_eq!(
            locate_asset_root(Some(&normalised), Some(&elsewhere), None, None).as_deref(),
            Some(root.as_path())
        );
    }

    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&elsewhere);
}

#[test]
fn a_directory_without_art_is_not_mistaken_for_the_root() {
    let bare = scratch_dir("bare");
    assert_eq!(locate_asset_root(None, Some(&bare), None, None), None);
    let _ = std::fs::remove_dir_all(&bare);
}

#[test]
fn settings_are_migrated_from_beside_the_assets() {
    let root = scratch_dir("storage-migrate-settings");
    let asset = root.join("install");
    let user = root.join("data");
    std::fs::create_dir_all(&asset).expect("make the old install");
    let edited = "{\n  \"library\": {\n    \"folders\": []\n  }\n}\n";
    std::fs::write(asset.join(SETTINGS_FILE), edited).expect("write the old settings");
    std::fs::write(asset.join(SETTINGS_SCHEMA_FILE), "{}").expect("write the old schema");

    migrate(&asset, &user);

    assert_eq!(
        std::fs::read_to_string(user.join(SETTINGS_FILE)).expect("read the migrated settings"),
        edited,
        "the file someone edited is moved whole"
    );
    assert!(user.join(SETTINGS_SCHEMA_FILE).is_file());

    // A second start has nothing to move, and never overwrites what is there now.
    std::fs::write(user.join(SETTINGS_FILE), "edited under the new root").expect("edit it");
    migrate(&asset, &user);
    assert_eq!(
        std::fs::read_to_string(user.join(SETTINGS_FILE)).expect("read the settings"),
        "edited under the new root"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn covers_are_migrated_from_assets_into_the_user_data_directory() {
    let root = scratch_dir("storage-migrate-covers");
    let asset = root.join("install");
    let user = root.join("data");
    let old = asset.join("assets/covers/gametdb/gc/US");
    std::fs::create_dir_all(&old).expect("make the old covers");
    std::fs::write(old.join("GALE01.png"), PNG_HEAD).expect("write an old cover");

    migrate(&asset, &user);

    assert_eq!(
        std::fs::read(user.join("covers/gametdb/gc/US/GALE01.png"))
            .expect("read the migrated cover"),
        PNG_HEAD,
        "a cover fetched by an older build is kept"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_settings_file_is_created_with_the_defaults() {
    let root = scratch_dir("settings-create");
    let path = settings_path(&root);

    let settings = load_settings(&path);

    assert_eq!(settings, Settings::default());
    assert_eq!(path, root.join(SETTINGS_FILE));
    assert!(path.is_file(), "the settings file was not created");

    // The file someone edits by hand, exactly as it lands: the schema pointer
    // first, two spaces of indent, and a newline at the end.
    assert_eq!(
        std::fs::read_to_string(&path).expect("read the new settings file"),
        "{\n  \"$schema\": \"./settings.schema.json\",\n  \"library\": {\n    \"folders\": [],\n    \"nested\": true\n  }\n}\n"
    );

    // The folders are unset rather than guessed at, and the search is nested: a
    // folder is someone's to choose, and a game usually sits a level or two inside it.
    assert!(settings.library_folders(&path).is_empty());
    assert!(settings.library.nested);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_settings_file_is_read_as_it_was_edited() {
    let root = scratch_dir("settings-read");
    let path = settings_path(&root);
    // An absolute folder path written into the file as JSON, so that the test does
    // not depend on where the scratch directory is — or on what absolute means.
    let games = root.join("games");
    let folder = serde_json::to_string(games.to_str().expect("a UTF-8 scratch path"))
        .expect("quote the folder");
    std::fs::write(
        &path,
        format!(
            r#"{{ "library": {{ "folders": [
                    {{ "path": {folder}, "platform": "gamecube" }},
                    {{ "path": "roms", "platform": "ps2" }}
                ], "nested": false }} }}"#
        ),
    )
    .expect("write settings");

    let settings = load_settings(&path);

    assert_eq!(
        settings.library.folders,
        vec![
            LibraryFolder {
                path: games.clone(),
                platform: Platform::GameCube,
            },
            LibraryFolder {
                path: PathBuf::from("roms"),
                platform: Platform::Ps2,
            },
        ]
    );
    assert!(!settings.library.nested);
    assert_eq!(
        settings.library_folders(&path),
        vec![
            LibraryFolder {
                path: games,
                platform: Platform::GameCube,
            },
            LibraryFolder {
                path: root.join("roms"),
                platform: Platform::Ps2,
            },
        ]
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_settings_file_missing_a_field_falls_back_to_the_default() {
    let root = scratch_dir("settings-partial");
    let path = settings_path(&root);

    // No `nested`, so the search has to come from the default.
    std::fs::write(&path, r#"{ "library": { "folders": [] } }"#).expect("write settings");
    assert!(
        load_settings(&path).library.nested,
        "the default search is nested"
    );

    // And an empty file is a whole file of defaults rather than an error.
    std::fs::write(&path, "{}").expect("write settings");
    assert_eq!(load_settings(&path), Settings::default());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_settings_file_that_does_not_parse_is_left_alone() {
    let root = scratch_dir("settings-broken");
    let path = settings_path(&root);
    let half_edited = r#"{ "library": { "folders": [ { "path": "#;
    std::fs::write(&path, half_edited).expect("write settings");

    assert_eq!(load_settings(&path), Settings::default());
    assert_eq!(
        std::fs::read_to_string(&path).expect("read settings"),
        half_edited,
        "a file someone is editing must not be rewritten"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_platform_that_is_not_a_console_is_not_a_setting() {
    let root = scratch_dir("settings-platform");
    let path = settings_path(&root);

    // A console the app cannot draw, and a folder that names no console at all:
    // both are parse errors, so the file is reported and left alone.
    for text in [
        r#"{ "library": { "folders": [ { "path": "games", "platform": "snes" } ] } }"#,
        r#"{ "library": { "folders": [ { "path": "games" } ] } }"#,
    ] {
        std::fs::write(&path, text).expect("write settings");
        assert_eq!(load_settings(&path), Settings::default());
        assert_eq!(std::fs::read_to_string(&path).expect("read settings"), text);
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn relative_library_folders_are_taken_from_beside_the_settings_file() {
    let root = scratch_dir("settings-relative");
    let path = settings_path(&root);
    // The blank entry is what an editor leaves behind, and is skipped rather than
    // resolving to the settings file's own folder.
    std::fs::write(
        &path,
        r#"{ "library": { "folders": [
                { "path": "games", "platform": "gamecube" },
                { "path": "", "platform": "ps2" },
                { "path": "roms", "platform": "ps2" }
            ] } }"#,
    )
    .expect("write settings");

    let settings = load_settings(&path);

    assert_eq!(
        settings.library_folders(&path),
        vec![
            LibraryFolder {
                path: root.join("games"),
                platform: Platform::GameCube,
            },
            LibraryFolder {
                path: root.join("roms"),
                platform: Platform::Ps2,
            },
        ]
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_default_settings_are_written_pretty_printed() {
    let json = Settings::default().to_json().expect("serialise settings");

    assert!(json.contains("\"library\""), "no library in {json}");
    assert!(
        json.contains("\"$schema\": \"./settings.schema.json\""),
        "no schema pointer in {json}"
    );
    assert!(json.contains("\"folders\": []"), "no folders in {json}");
    assert!(
        json.contains("\"nested\": true"),
        "no nested search in {json}"
    );
    assert!(json.ends_with('\n'), "the file does not end on a newline");
    assert_eq!(
        serde_json::from_str::<Settings>(&json).expect("parse what was written"),
        Settings::default()
    );
}

#[test]
fn the_settings_schema_lists_every_platform() {
    let schema = settings_schema();
    let entry = &schema["properties"]["library"]["properties"]["folders"]["items"];

    let literals: Vec<&str> = entry["properties"]["platform"]["enum"]
        .as_array()
        .expect("an enum of platforms")
        .iter()
        .map(|literal| literal.as_str().expect("a platform literal"))
        .collect();
    assert_eq!(
        literals,
        Platform::ALL
            .iter()
            .map(|platform| platform.slug())
            .collect::<Vec<_>>()
    );

    // Every literal in the schema is one the settings accept, and every platform the
    // settings accept is a literal in the schema.
    for literal in &literals {
        assert!(
            serde_json::from_value::<Platform>(serde_json::Value::from(*literal)).is_ok(),
            "{literal} is in the schema but is not a Platform"
        );
    }
    for platform in Platform::ALL {
        assert!(
            literals.contains(&platform.slug()),
            "{} is a Platform but is not in the schema",
            platform.slug()
        );
    }

    // A folder entry carries both of its fields, and nothing else.
    assert_eq!(
        entry["required"],
        serde_json::json!(["path", "platform"]),
        "a folder entry must carry a path and a platform"
    );
    assert_eq!(entry["additionalProperties"], serde_json::json!(false));
}

#[test]
fn the_settings_schema_is_written_beside_the_settings_file() {
    let root = scratch_dir("settings-schema");
    let settings_file = settings_path(&root);

    write_settings_schema(&settings_file);

    let schema_file = root.join(SETTINGS_SCHEMA_FILE);
    let text = std::fs::read_to_string(&schema_file).expect("the schema was not written");
    let written: serde_json::Value = serde_json::from_str(&text).expect("the schema is JSON");
    assert_eq!(written, settings_schema());

    // And a second start leaves it alone rather than rewriting it.
    write_settings_schema(&settings_file);
    assert_eq!(
        std::fs::read_to_string(&schema_file).expect("read the schema"),
        text
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_gamecube_title_id_is_at_offset_zero() {
    let root = scratch_dir("scan-gamecube");
    let path = scratch_gamecube_image(&root, "star fox.iso", b"GALE01");

    let found = scan_one(&root, Platform::GameCube, true);

    assert_eq!(found.0.len(), 1, "one image should have been found");
    assert_eq!(found.0[0].path, path);
    assert_eq!(found.0[0].platform, Platform::GameCube);
    assert_eq!(found.0[0].title_id.as_deref(), Some("GALE01"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_ps2_title_id_is_read_from_system_cnf() {
    let root = scratch_dir("scan-ps2");
    let path = scratch_ps2_image(
        &root,
        "game.iso",
        "BOOT2 = cdrom0:\\SLUS_204.13;1\r\nVER = 1.00\r\n",
    );

    let found = scan_one(&root, Platform::Ps2, true);

    assert_eq!(found.0.len(), 1, "one image should have been found");
    assert_eq!(found.0[0].path, path);
    assert_eq!(found.0[0].platform, Platform::Ps2);
    assert_eq!(found.0[0].title_id.as_deref(), Some("SLUS-20413"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn only_a_platforms_accepted_extensions_are_scanned() {
    let root = scratch_dir("scan-extensions");
    scratch_gamecube_image(&root, "one.iso", b"GALE01");
    scratch_gamecube_image(&root, "two.GCM", b"GALE02");
    scratch_gamecube_image(&root, "three.rvz", b"RVZ\x01\x02\x03");
    std::fs::write(root.join("notes.txt"), "not a game").expect("write notes");
    std::fs::write(root.join("no-extension"), "not a game").expect("write a file");

    let found = scan_one(&root, Platform::GameCube, true);

    assert_eq!(found.0.len(), 2, "iso and gcm only: rvz is compressed");
    assert!(found
        .0
        .iter()
        .all(|game| game.platform == Platform::GameCube));
    let _ = std::fs::remove_dir_all(&root);

    // A `.bin` is a 2352-byte-sector dump, not an ISO 9660 image, so a PlayStation 2
    // folder accepts `.iso` alone.
    let root = scratch_dir("scan-extensions-ps2");
    scratch_ps2_image(&root, "one.iso", "BOOT2 = cdrom0:\\SLUS_204.13;1\r\n");
    std::fs::write(root.join("two.bin"), "not a game").expect("write a bin");

    assert_eq!(scan_one(&root, Platform::Ps2, true).0.len(), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_library_folder_is_searched_as_deep_as_the_setting_says() {
    let root = scratch_dir("scan-nested");
    scratch_gamecube_image(&root, "top.iso", b"GALE01");
    let inside = root.join("gamecube");
    std::fs::create_dir_all(&inside).expect("make a folder");
    scratch_gamecube_image(&inside, "deep.iso", b"GALE02");

    assert_eq!(
        scan_one(&root, Platform::GameCube, false).0.len(),
        1,
        "top level only"
    );
    assert_eq!(
        scan_one(&root, Platform::GameCube, true).0.len(),
        2,
        "and down into the folder"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_image_without_a_readable_title_id_is_still_listed() {
    let root = scratch_dir("scan-no-id");
    let path = root.join("unknown.iso");
    std::fs::write(&path, vec![0u8; 4096]).expect("write an image");

    let found = scan_one(&root, Platform::GameCube, true);

    assert_eq!(
        found.0.len(),
        1,
        "an unreadable header does not hide the file"
    );
    assert_eq!(found.0[0].path, path);
    assert_eq!(found.0[0].title_id, None);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_boot2_line_names_the_game_id() {
    assert_eq!(
        parse_boot2("BOOT2 = cdrom0:\\SLUS_204.13;1\r\nVER = 1.00\r\n").as_deref(),
        Some("SLUS-20413")
    );
    assert_eq!(
        parse_boot2("  boot2=cdrom0:/SLES_123.45;1\n").as_deref(),
        Some("SLES-12345")
    );
    assert_eq!(
        parse_boot2("BOOT = cdrom0:\\SCUS_941.00;1").as_deref(),
        Some("SCUS-94100")
    );
    assert_eq!(parse_boot2("VER = 1.00\r\n"), None);
    assert_eq!(parse_boot2(""), None);
}

#[test]
fn the_demo_shelf_is_the_hardcoded_library() {
    let shelf = Shelf::demo();

    for (index, console) in CONSOLES.iter().enumerate() {
        assert_eq!(shelf.count(index), console.count());
        for (game, row) in console.games.iter().zip(shelf.games(index)) {
            assert_eq!(row.title, game.title);
            assert_eq!(row.meta, game.meta);
            assert_eq!(row.blurb, game.blurb);
            assert_eq!(row.slug.as_deref(), Some(game.slug));
            let sleeve = sleeve_asset(console, game);
            assert_eq!(row.sleeve.as_deref(), Some(sleeve.as_str()));
        }
    }
}

#[test]
fn a_scanned_shelf_is_grouped_by_platform_with_a_blank_cover() {
    let scanned = ScannedLibrary(vec![
        ScannedGame {
            path: PathBuf::from("/roms/starfox.iso"),
            platform: Platform::GameCube,
            title_id: Some("GALE01".to_string()),
            title: None,
            sleeve: None,
        },
        ScannedGame {
            path: PathBuf::from("/roms/game.iso"),
            platform: Platform::Ps2,
            title_id: Some("SLUS-20413".to_string()),
            title: None,
            sleeve: None,
        },
        ScannedGame {
            path: PathBuf::from("/roms/unknown.iso"),
            platform: Platform::GameCube,
            title_id: None,
            title: None,
            sleeve: None,
        },
    ]);

    let shelf = scanned.shelf();

    assert_eq!(shelf.count(0), 2, "two GameCube games");
    assert_eq!(shelf.count(1), 1, "one PlayStation 2 game");

    let starfox = shelf.game(0, 0).expect("the first GameCube game");
    assert_eq!(starfox.title, "GALE01");
    assert_eq!(starfox.sleeve, None, "there is no artwork to fetch yet");
    assert_eq!(starfox.slug, None);
    assert_eq!(starfox.meta, "");
    assert_eq!(starfox.blurb, "");
    // A title id that could not be read: the file's own name is the best label there is.
    assert_eq!(
        shelf.game(0, 1).expect("the second GameCube game").title,
        "unknown"
    );
    assert_eq!(
        shelf.game(1, 0).expect("the PlayStation 2 game").title,
        "SLUS-20413"
    );
}

#[test]
fn a_shelf_with_no_games_is_empty_rather_than_a_panic() {
    let shelf = Shelf::default();

    assert_eq!(shelf.count(0), 0);
    assert_eq!(shelf.games(1).len(), 0);
    assert_eq!(shelf.game(5, 0), None);
}

#[test]
fn a_scanned_shelf_wraps_gamecube_art_and_fronts_playstation_2_art() {
    let scanned = ScannedLibrary(vec![
        ScannedGame {
            path: PathBuf::from("/roms/starfox.iso"),
            platform: Platform::GameCube,
            title_id: Some("GALE01".to_string()),
            title: None,
            sleeve: None,
        },
        ScannedGame {
            path: PathBuf::from("/roms/game.iso"),
            platform: Platform::Ps2,
            title_id: Some("SLUS-20413".to_string()),
            title: None,
            sleeve: None,
        },
    ]);

    let layout = load_cover_layout(None, &scanned.shelf());

    assert_eq!(layout.len(), CONSOLES.len());
    // GameTDB serves a flattened case, so a GameCube game wraps even before its cover
    // lands; libretro-thumbnails serves the front alone, so a PlayStation 2 game does not.
    assert_eq!(layout[0][0], Cover::FALLBACK);
    assert_eq!(layout[1][0], Cover::Front);
}

#[test]
fn a_cover_on_disk_says_its_own_shape() {
    let scanned = ScannedLibrary(vec![
        ScannedGame {
            path: PathBuf::from("/roms/starfox.iso"),
            platform: Platform::GameCube,
            title_id: Some("GALE01".to_string()),
            title: None,
            sleeve: Some("user://covers/gametdb/gc/US/GALE01.png".to_string()),
        },
        ScannedGame {
            path: PathBuf::from("/roms/game.iso"),
            platform: Platform::Ps2,
            title_id: Some("SLUS-20413".to_string()),
            title: None,
            sleeve: Some("user://covers/libretro/ps2/ico.png".to_string()),
        },
    ]);

    let layout = load_cover_layout(None, &scanned.shelf());

    assert_eq!(layout[0][0], Cover::FALLBACK);
    assert_eq!(layout[1][0], Cover::Front);
}

#[test]
fn a_libretro_cover_is_the_front_of_the_box_alone() {
    // Its own folder is what says so; everything else wraps.
    assert!(is_front_cover("user://covers/libretro/ps2/ico.png"));
    assert!(!is_front_cover("user://covers/gametdb/gc/US/GALE01.png"));
    assert!(!is_front_cover(
        "textures/gamecube/star-fox-adventures/wrap.jpg"
    ));
    assert!(!is_front_cover("user://covers/libretrowhatever/ico.png"));
}

#[test]
fn the_blank_cover_is_one_solid_grey() {
    let image = blank_cover_texture();

    assert_eq!(image.texture_descriptor.size.width, 64);
    assert_eq!(image.texture_descriptor.size.height, 64);
    let pixels = image.data.as_chunks::<4>().0;
    assert!(
        pixels.iter().all(|pixel| *pixel == [26, 28, 38, 255]),
        "the blank cover is one colour, the dark grey it had for its face"
    );
}

#[test]
fn a_gametdb_cover_url_names_the_console_the_region_and_the_id() {
    // Both consoles are served from `wii` on the art host: `gc` is not a folder there.
    assert_eq!(
        GameTdb::GameCube.cover_url("US", "GALE01").as_deref(),
        Some("https://art.gametdb.com/wii/coverfullHQ/US/GALE01.png")
    );
    assert_eq!(
        GameTdb::Wii.cover_url("US", "RZDE01").as_deref(),
        Some("https://art.gametdb.com/wii/coverfullHQ/US/RZDE01.png")
    );
    // The secondary region, for a disc whose American art is missing.
    assert_eq!(
        GameTdb::GameCube.cover_url("EN", "GALE01").as_deref(),
        Some("https://art.gametdb.com/wii/coverfullHQ/EN/GALE01.png")
    );
    assert_eq!(GAMETDB_REGIONS, ["US", "EN"]);
    // A file name is not a title id, and is not put in a URL.
    assert_eq!(GameTdb::GameCube.cover_url("US", "star fox.iso"), None);
}

#[test]
fn a_gametdb_page_url_names_the_game() {
    // GameTDB routes GameCube discs through `Wii` too.
    assert_eq!(
        GameTdb::GameCube.page_url("GALE01").as_deref(),
        Some("https://www.gametdb.com/Wii/GALE01")
    );
    assert_eq!(
        GameTdb::Wii.page_url("RZDE01").as_deref(),
        Some("https://www.gametdb.com/Wii/RZDE01")
    );
    assert_eq!(GameTdb::GameCube.page_url("star fox.iso"), None);
}

#[test]
fn covers_are_fetched_ten_at_a_time() {
    assert_eq!(FETCH_BATCH, 10);
}

#[test]
fn the_cover_cache_sits_under_the_assets_root() {
    assert_eq!(
        cover_asset(GameTdb::GameCube, "US", "GALE01").as_deref(),
        Some("user://covers/gametdb/gc/US/GALE01.png")
    );
    assert_eq!(
        cover_asset(GameTdb::GameCube, "EN", "GALE01").as_deref(),
        Some("user://covers/gametdb/gc/EN/GALE01.png")
    );
    assert_eq!(cover_asset(GameTdb::GameCube, "US", ""), None);
    assert_eq!(console_for(Platform::GameCube), Some(GameTdb::GameCube));
    // GameTDB publishes no PlayStation 2 art.
    assert_eq!(console_for(Platform::Ps2), None);
}

#[test]
fn a_cover_is_cached_once_and_read_back_without_a_request() {
    let root = scratch_dir("covers-cache");
    let file = cover_in(
        &root,
        &cover_asset(GameTdb::GameCube, "US", "GALE01").expect("an asset path"),
    );
    assert_eq!(cached(&root, Platform::GameCube, "GALE01"), None);

    assert!(store(&file, PNG_HEAD));
    assert_eq!(
        cached(&root, Platform::GameCube, "GALE01").as_deref(),
        Some("user://covers/gametdb/gc/US/GALE01.png")
    );
    assert_eq!(std::fs::read(&file).expect("read the cover"), PNG_HEAD);
    // The `.tmp` the write went through is gone.
    assert!(!file.with_extension("png.tmp").exists());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn what_is_not_a_png_is_not_cached() {
    let root = scratch_dir("covers-not-png");
    let file = cover_in(
        &root,
        &cover_asset(GameTdb::GameCube, "US", "GALE01").expect("an asset path"),
    );

    assert!(!store(&file, b"<html>404</html>"));
    assert!(!file.exists());
    assert_eq!(cached(&root, Platform::GameCube, "GALE01"), None);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_cover_cached_in_the_secondary_region_is_found() {
    let root = scratch_dir("covers-secondary");
    let file = cover_in(
        &root,
        &cover_asset(GameTdb::GameCube, "EN", "GALE01").expect("an asset path"),
    );
    assert!(!file.exists());
    assert!(store(&file, PNG_HEAD));

    assert_eq!(
        cached(&root, Platform::GameCube, "GALE01").as_deref(),
        Some("user://covers/gametdb/gc/EN/GALE01.png"),
        "the English art is found after the American one is missing"
    );

    let scanned = ScannedLibrary(vec![ScannedGame {
        path: PathBuf::from("/roms/starfox.iso"),
        platform: Platform::GameCube,
        title_id: Some("GALE01".to_string()),
        title: None,
        sleeve: None,
    }]);
    let run = cache(&root, &scanned.0, |_, _, _, _| {});
    assert_eq!(
        run.cached, 1,
        "found without asking for the American art again"
    );
    assert_eq!(run.fetched, 0);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn caching_covers_counts_what_it_already_has() {
    let root = scratch_dir("covers-run");
    let file = cover_in(
        &root,
        &cover_asset(GameTdb::GameCube, "US", "GALE01").expect("an asset path"),
    );
    assert!(store(&file, PNG_HEAD));

    let scanned = ScannedLibrary(vec![
        ScannedGame {
            path: PathBuf::from("/roms/starfox.iso"),
            platform: Platform::GameCube,
            title_id: Some("GALE01".to_string()),
            title: None,
            sleeve: None,
        },
        ScannedGame {
            path: PathBuf::from("/roms/game.iso"),
            platform: Platform::Ps2,
            title_id: Some("SLUS-20413".to_string()),
            title: None,
            sleeve: None,
        },
        ScannedGame {
            path: PathBuf::from("/roms/unknown.iso"),
            platform: Platform::GameCube,
            title_id: None,
            title: None,
            sleeve: None,
        },
    ]);

    let run = cache(&root, &scanned.0, |_, _, _, _| {});

    assert_eq!(run.cached, 1, "the one already under assets/covers");
    assert_eq!(run.skipped, 2, "no GameTDB console, and no title id");
    assert_eq!(run.fetched, 0, "a filled cache costs no request");
    assert!(!run.stopped);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scanned_shelf_uses_a_cached_cover() {
    let root = scratch_dir("covers-shelf");
    let file = cover_in(
        &root,
        &cover_asset(GameTdb::GameCube, "US", "GALE01").expect("an asset path"),
    );
    assert!(store(&file, PNG_HEAD));

    let scanned = ScannedLibrary(vec![
        ScannedGame {
            path: PathBuf::from("/roms/starfox.iso"),
            platform: Platform::GameCube,
            title_id: Some("GALE01".to_string()),
            title: None,
            sleeve: Some("user://covers/gametdb/gc/US/GALE01.png".to_string()),
        },
        ScannedGame {
            path: PathBuf::from("/roms/game.iso"),
            platform: Platform::Ps2,
            title_id: Some("SLUS-20413".to_string()),
            title: None,
            sleeve: None,
        },
    ]);

    let shelf = scanned.shelf();

    assert_eq!(
        shelf
            .game(0, 0)
            .expect("the GameCube game")
            .sleeve
            .as_deref(),
        Some("user://covers/gametdb/gc/US/GALE01.png")
    );
    // GameTDB publishes no PS2 art, so a PS2 game keeps the blank cover.
    assert_eq!(
        shelf.game(1, 0).expect("the PlayStation 2 game").sleeve,
        None
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_cover_found_later_is_written_into_the_shelf() {
    let scanned = ScannedLibrary(vec![ScannedGame {
        path: PathBuf::from("/roms/starfox.iso"),
        platform: Platform::GameCube,
        title_id: Some("GALE01".to_string()),
        title: None,
        sleeve: None,
    }]);
    let mut shelf = scanned.shelf();
    assert_eq!(shelf.game(0, 0).expect("the GameCube game").sleeve, None);

    shelf.game_mut(0, 0).expect("the GameCube game").sleeve =
        Some("user://covers/gametdb/gc/US/GALE01.png".to_string());

    assert_eq!(
        shelf
            .game(0, 0)
            .expect("the GameCube game")
            .sleeve
            .as_deref(),
        Some("user://covers/gametdb/gc/US/GALE01.png")
    );
    assert_eq!(shelf.game_mut(5, 0), None);
}

#[test]
fn a_gamecube_game_is_titled_from_offset_0x20() {
    let root = scratch_dir("scan-name");
    let path = scratch_gamecube_disc(&root, "starfox.iso", b"GALE01", "Super Smash Bros. Melee");

    let found = scan_one(&root, Platform::GameCube, true);

    assert_eq!(found.0.len(), 1, "one image should have been found");
    assert_eq!(found.0[0].path, path);
    assert_eq!(
        found.0[0].title_id.as_deref(),
        Some("GALE01"),
        "the id still keys the covers"
    );
    assert_eq!(found.0[0].title.as_deref(), Some("Super Smash Bros. Melee"));

    let shelf = found.shelf();
    assert_eq!(
        shelf.game(0, 0).expect("the GameCube game").title,
        "Super Smash Bros. Melee",
        "the name is what is drawn under the box"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scan_takes_a_cover_cached_under_the_games_name() {
    let root = scratch_dir("scan-libretro-cover");
    let titles_file = root.join("assets").join(PS2_TITLES_FILE);
    std::fs::create_dir_all(titles_file.parent().expect("the title db folder"))
        .expect("make the folder");
    std::fs::write(&titles_file, "GameID;Name\nSLUS-20413;Ico\n").expect("write the title db");
    scratch_ps2_image(
        &root,
        "game.iso",
        "BOOT2 = cdrom0:\\SLUS_204.13;1\r\nVER = 1.00\r\n",
    );

    // A PlayStation 2 cover is filed under the game's name, not its serial: the scan
    // has to look there too, or the case comes up blank with the artwork already
    // downloaded beside it.
    let asset = libretro::cover_asset(Platform::Ps2, "Ico", false).expect("an asset path");
    let sleeve = root.join(asset.trim_start_matches("user://"));
    std::fs::create_dir_all(sleeve.parent().expect("a folder")).expect("create the cover folder");
    std::fs::write(&sleeve, PNG_HEAD).expect("write the cover");

    let found = scan_one_owned(Some(&root), Some(&root), &root, Platform::Ps2, true);

    assert_eq!(found.0.len(), 1, "one image should have been found");
    assert_eq!(found.0[0].title.as_deref(), Some("Ico"));
    assert_eq!(found.0[0].sleeve.as_deref(), Some(asset.as_str()));
    assert_eq!(
        found.shelf().games(1)[0].sleeve.as_deref(),
        Some(asset.as_str()),
        "and it reaches the case the row is built from"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_ps2_titles_csv_is_read_by_serial() {
    let root = scratch_dir("title-db");
    let file = root.join("assets").join(PS2_TITLES_FILE);
    std::fs::create_dir_all(file.parent().expect("the title db folder")).expect("make the folder");
    std::fs::write(
        &file,
        "GameID;Name;Region\nSLUS-20413;Game One;US\nSLES-50000;Game Two;EN\n",
    )
    .expect("write the title db");

    let titles = TitleDb::load(Some(&root));

    assert_eq!(titles.title("SLUS-20413"), Some("Game One"));
    assert_eq!(
        titles.title("SLUS_204.13"),
        Some("Game One"),
        "the serial is normalised the same way the scan normalises it"
    );
    assert_eq!(titles.title("SLES-50000"), Some("Game Two"));
    assert_eq!(titles.title("SLUS-99999"), None);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_ps2_image_is_titled_from_the_csv() {
    let root = scratch_dir("scan-ps2-title");
    let file = root.join("assets").join(PS2_TITLES_FILE);
    std::fs::create_dir_all(file.parent().expect("the title db folder")).expect("make the folder");
    std::fs::write(&file, "GameID;Name\nSLUS-20413;Game One\n").expect("write the title db");
    let path = scratch_ps2_image(
        &root,
        "game.iso",
        "BOOT2 = cdrom0:\\SLUS_204.13;1\r\nVER = 1.00\r\n",
    );

    let found = scan_one_with(Some(&root), &root, Platform::Ps2, true);

    assert_eq!(found.0.len(), 1, "one image should have been found");
    assert_eq!(found.0[0].path, path);
    assert_eq!(found.0[0].title_id.as_deref(), Some("SLUS-20413"));
    assert_eq!(found.0[0].title.as_deref(), Some("Game One"));

    let shelf = found.shelf();
    assert_eq!(
        shelf.game(1, 0).expect("the PlayStation 2 game").title,
        "Game One",
        "the name is what is drawn under the box"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_ps2_image_without_the_title_database_keeps_its_title_id_under_the_box() {
    let root = scratch_dir("scan-name-ps2");
    let path = root.join("game.iso");
    std::fs::write(&path, vec![0u8; 4096]).expect("write a PlayStation 2 image");

    let found = scan_one(&root, Platform::Ps2, true);

    assert_eq!(found.0.len(), 1);
    assert_eq!(found.0[0].title, None, "there is no name to read yet");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_scanned_library_is_alphabetised_by_title() {
    let mut library = ScannedLibrary(vec![
        ScannedGame {
            path: PathBuf::from("/roms/zelda.iso"),
            platform: Platform::GameCube,
            title_id: Some("GZLE01".to_string()),
            title: Some("Zelda".to_string()),
            sleeve: None,
        },
        ScannedGame {
            path: PathBuf::from("/roms/animal-crossing.iso"),
            platform: Platform::GameCube,
            title_id: Some("GAFE01".to_string()),
            title: Some("Animal Crossing".to_string()),
            sleeve: None,
        },
        ScannedGame {
            path: PathBuf::from("/roms/metroid.iso"),
            platform: Platform::GameCube,
            title_id: Some("GM8E01".to_string()),
            title: Some("Metroid Prime".to_string()),
            sleeve: None,
        },
    ]);

    library.sort();

    let titles: Vec<&str> = library
        .0
        .iter()
        .map(|game| game.title.as_deref().expect("a name"))
        .collect();
    assert_eq!(
        titles,
        ["Animal Crossing", "Metroid Prime", "Zelda"],
        "the row is read in title order, not in scan order"
    );

    let shelf = library.shelf();
    assert_eq!(
        shelf.game(0, 0).expect("the first Cube game").title,
        "Animal Crossing"
    );
    assert_eq!(shelf.game(0, 2).expect("the last Cube game").title, "Zelda");
}

#[test]
fn the_scanned_library_is_cached_between_starts() {
    let root = scratch_dir("library-cache");
    let sleeve = cover_in(&root, "user://covers/gametdb/gc/US/GALE01.png");
    assert!(store(&sleeve, PNG_HEAD));
    let mut library = ScannedLibrary(vec![
        ScannedGame {
            path: PathBuf::from("/roms/starfox.iso"),
            platform: Platform::GameCube,
            title_id: Some("GALE01".to_string()),
            title: Some("Star Fox Adventures".to_string()),
            sleeve: Some("user://covers/gametdb/gc/US/GALE01.png".to_string()),
        },
        ScannedGame {
            path: PathBuf::from("/roms/game.iso"),
            platform: Platform::Ps2,
            title_id: Some("SLUS-20413".to_string()),
            title: None,
            sleeve: None,
        },
    ]);
    library.sort();

    save_cached_library(&root, &library);
    let read = load_cached_library(&root);

    assert_eq!(read, library, "the shelf from before the app was closed");
    assert!(
        root.join(LIBRARY_FILE).is_file(),
        "the library is kept under the user data directory"
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_library_cache_that_does_not_parse_is_an_empty_shelf() {
    let root = scratch_dir("library-cache-broken");
    std::fs::write(root.join(LIBRARY_FILE), "{ \"games\": ").expect("write a broken library");

    let read = load_cached_library(&root);

    assert_eq!(read, ScannedLibrary::default());
    assert_eq!(read.shelf().count(0), 0, "the scan fills it behind this");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn parses_the_command_line() {
    assert_eq!(Args::parse(Vec::<String>::new()), Args::default());
    assert_eq!(
        Args::parse(["--capture".to_string()]),
        Args {
            assets: None,
            capture: Some(4.0),
            popup: None,
            console: None,
            detail: false,
        }
    );
    assert_eq!(
        Args::parse(["--capture".to_string(), "2.5".to_string()]),
        Args {
            assets: None,
            capture: Some(2.5),
            popup: None,
            console: None,
            detail: false,
        }
    );
    // And the details can be asked to open at startup, which is how a capture gets a
    // picture of the panel: there is nobody at the keyboard to click a case.
    assert!(Args::parse(["--detail".to_string()]).detail);
    // Unknown flags are ignored rather than fatal.
    assert_eq!(Args::parse(["--nonsense".to_string()]), Args::default());
}

/// `--popup <name>` opens a panel at startup: a capture has nobody at the keyboard to
/// press a function key, and a picture of the overlay is most of what a capture is for.
#[test]
fn the_popup_flag_names_a_panel() {
    assert_eq!(
        Args::parse(["--popup".to_string(), "detail".to_string()]).popup,
        Some("detail".to_string())
    );

    assert_eq!(popup_by_name("detail"), Some(Popup::Detail));
    assert_eq!(popup_by_name("outline"), Some(Popup::Outline));
    assert_eq!(popup_by_name("layout"), Some(Popup::Layout));
    assert_eq!(popup_by_name("DETAIL"), Some(Popup::Detail), "any case");
    assert_eq!(popup_by_name("nonsense"), None);

    // The names are the ones the panels wear in their own titles, so a name that opens a
    // panel is a name that can be read off the panel.
    for (name, popup) in [
        ("detail", Popup::Detail),
        ("outline", Popup::Outline),
        ("layout", Popup::Layout),
    ] {
        assert!(
            popup.title().to_ascii_lowercase().starts_with(name),
            "{} does not start with {name}",
            popup.title()
        );
    }
}

#[test]
fn parses_the_wrap_panel_boundaries() {
    let text = "# where the panels start\n0.474383 0.525617\n";
    assert_eq!(
        parse_wrap_uv(text),
        Some(WrapUv {
            spine_start: 0.474383,
            front_start: 0.525617,
        })
    );

    // Malformed or out-of-order data is rejected rather than trusted.
    assert_eq!(parse_wrap_uv(""), None);
    assert_eq!(parse_wrap_uv("0.6 0.4"), None);
    assert_eq!(parse_wrap_uv("not a number"), None);
}

#[test]
fn every_game_has_a_title_metadata_and_its_own_sleeve() {
    let mut slugs = std::collections::HashSet::new();
    for game in &GAMES {
        assert!(!game.title.is_empty(), "a case with no title");
        assert!(
            game.meta.is_ascii(),
            "the default font needs ASCII: {}",
            game.meta
        );
        assert!(!game.slug.is_empty(), "{} has no sleeve folder", game.title);
        assert!(
            slugs.insert(game.slug),
            "two games would share the sleeve folder {}",
            game.slug
        );
    }
    assert_eq!(slugs.len(), GAMES.len(), "every case needs its own sleeve");
}

#[test]
fn a_sleeve_is_loaded_from_the_games_own_folder() {
    assert_eq!(
        sleeve_asset(&CONSOLES[0], &GAMES[0]),
        "textures/gamecube/star-fox-adventures/wrap.jpg"
    );
    assert!(
        sleeve_uv_path(Path::new("/tmp/root"), &CONSOLES[0], GAMES[3].slug)
            .ends_with("assets/textures/gamecube/donkey-konga-2/wrap.uv")
    );
}

#[test]
fn a_demo_sidecar_still_wraps_a_playstation_2_game() {
    let root = scratch_dir("cover-layout-sidecar");
    let cubic = WrapUv {
        spine_start: 0.474383,
        front_start: 0.525617,
    };
    for spec in &CONSOLES {
        for game in spec.games.iter().take(1) {
            let path = sleeve_uv_path(&root, spec, game.slug);
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("create the folder");
            std::fs::write(&path, "0.474383 0.525617\n").expect("write the sidecar");
        }
    }

    let layout = load_cover_layout(Some(&root), &Shelf::demo());

    assert_eq!(layout[0][0], Cover::Wrap(cubic));
    // The demo sleeves are wrap scans even on the console whose scraped art is the
    // front alone: the sidecar is what says so.
    assert_eq!(layout[1][0], Cover::Wrap(cubic));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn dragging_turns_the_case_and_stops_at_a_half_turn() {
    let mut cover = CoverRotation::default();

    // Half a turn is 210 pixels of travel, and dragging up leans the case back — a
    // negative tilt — which is the same way up as the stick.
    cover.drag_by(Vec2::new(210.0, 0.0));
    assert!((cover.yaw - PI / 2.0).abs() < 1e-5, "got {}", cover.yaw);
    cover.drag_by(Vec2::new(0.0, -300.0));
    assert_eq!(cover.pitch, -DRAG_PITCH_LIMIT);

    // Both axes are clamped, so a wild drag cannot spin the case endlessly
    // past its own back. Down leans it the other way.
    cover.drag_by(Vec2::new(10_000.0, 10_000.0));
    assert_eq!(cover.yaw, PI);
    assert_eq!(cover.pitch, DRAG_PITCH_LIMIT);

    cover.reset();
    assert_eq!((cover.yaw, cover.pitch), (0.0, 0.0));
}

#[test]
fn a_stick_ignores_its_centre_slop_and_scales_what_is_left() {
    // Inside the deadzone is nothing at all, on either side.
    for value in [0.0, 0.2, -0.49, STICK_DEADZONE, -STICK_DEADZONE] {
        assert_eq!(stick_axis(value, STICK_DEADZONE), 0.0, "at {value}");
    }

    // Past it the response starts from zero and only reaches full at the
    // stop, so nothing jumps the moment the stick leaves the deadzone.
    assert!(stick_axis(0.51, STICK_DEADZONE) < 0.05);
    assert!(stick_axis(1.0, STICK_DEADZONE) > 0.99);
    assert!(stick_axis(-1.0, STICK_DEADZONE) < -0.99);

    // A degenerate deadzone cannot divide by zero, or pass anything on.
    assert_eq!(stick_axis(1.0, 1.0), 0.0);
}

#[test]
fn a_stick_only_counts_as_a_push_past_the_deadzone() {
    assert_eq!(stick_direction(0.0, STICK_DEADZONE), 0);
    assert_eq!(stick_direction(0.4, STICK_DEADZONE), 0);
    assert_eq!(stick_direction(-0.4, STICK_DEADZONE), 0);
    assert_eq!(stick_direction(0.9, STICK_DEADZONE), 1);
    assert_eq!(stick_direction(-0.9, STICK_DEADZONE), -1);
}

#[test]
fn dragging_up_leans_the_case_back() {
    // Screen Y grows downwards, so an upward drag arrives as a negative Y delta.
    // Leaning "back" means the top of the cover going away from the viewer, who
    // sits at +Z, so this asks the rotation where the case's own up axis ends up
    // rather than trusting a sign. It is the same way up as the stick: the drag
    // leaned the other way for a while, and it read as the case fighting the hand.
    let mut cover = CoverRotation::default();
    cover.drag_by(Vec2::new(0.0, -40.0));
    let top = cover.rotation() * Vec3::Y;
    assert!(top.z < 0.0, "dragging up sent the top to {top:?}");

    // Dragging down leans it the other way, and the top comes back to the viewer.
    let mut cover = CoverRotation::default();
    cover.drag_by(Vec2::new(0.0, 40.0));
    let top = cover.rotation() * Vec3::Y;
    assert!(top.z > 0.0, "dragging down sent the top to {top:?}");

    // The right stick agrees with it: pushing the stick up leans the case back,
    // the same way a drag up does.
    let (_, stick_pitch) = stick_turn(0.0, 1.0, 0.1);
    assert!(stick_pitch < 0.0, "pushing the stick up gave {stick_pitch}");
    let mut cover = CoverRotation::default();
    cover.turn_by(0.0, stick_pitch);
    let top = cover.rotation() * Vec3::Y;
    assert!(top.z < 0.0, "pushing the stick up sent the top to {top:?}");

    // Sideways is unaffected: dragging right still turns the case's right
    // edge away from the viewer.
    let mut cover = CoverRotation::default();
    cover.drag_by(Vec2::new(40.0, 0.0));
    let right = cover.rotation() * Vec3::X;
    assert!(
        right.z < 0.0,
        "dragging right sent the right edge to {right:?}"
    );
}

#[test]
fn the_right_stick_turns_the_case_and_leans_it_back() {
    // A full push held for a second turns it by the whole rate.
    let (yaw, pitch) = stick_turn(1.0, 1.0, 1.0);
    assert!((yaw - STICK_RATE).abs() < 1e-5, "got {yaw}");
    // Up on the stick leans the case back, so the tilt comes out negative —
    // the same way dragging up does.
    assert!((pitch + STICK_RATE).abs() < 1e-5, "got {pitch}");
    // And the two axes run at the same speed, so a diagonal push feels
    // even rather than turning faster than it tips.
    assert!((yaw.abs() - pitch.abs()).abs() < 1e-6, "axes should match");

    // A light touch is ignored entirely.
    assert_eq!(stick_turn(0.2, -0.2, 1.0), (0.0, 0.0));

    // And what it asks for stops at the same limits the mouse uses.
    let mut cover = CoverRotation::default();
    let (yaw, pitch) = stick_turn(1.0, 1.0, 100.0);
    cover.turn_by(yaw, pitch);
    assert_eq!(cover.yaw, PI);
    assert_eq!(cover.pitch, -DRAG_PITCH_LIMIT);
}

#[test]
fn the_fan_fills_a_wide_window_and_shows_less_in_a_narrow_one() {
    // A case's size in pixels and the spacing between cases both come from
    // the field of view rather than from the window, so the window shows the
    // fan at the same sizes and simply reveals more of it.
    let narrow = visible_cases(4.0 / 3.0, GAMES.len());
    let wide = visible_cases(16.0 / 9.0, GAMES.len());
    assert!(narrow < wide, "4:3 showed {narrow}, 16:9 showed {wide}");

    // Nine in a 16:9 window — the selection and four either side — and five in a
    // 4:3 one, against the seven and five the old, looser arc showed. The whole
    // library is in the row either way; this is how much of it the window shows,
    // which is what "as many as fit" comes to.
    assert_eq!(wide, 9, "16:9 showed {wide} of {}", GAMES.len());
    assert_eq!(narrow, 5, "4:3 showed {narrow} of {}", GAMES.len());

    // The count is decided by the window rather than by the fan's own limit: if
    // the limit fell inside the row it would cap the count, and cases past it
    // only recede and hide behind their neighbours.
    let spread_until = (ARC_MAX_ANGLE / ARC_STEP).floor() as usize;
    assert!(
        visible_cases(16.0 / 9.0, GAMES.len()) < 1 + 2 * spread_until,
        "the fan stops spreading inside the window, at {spread_until} steps"
    );
}

#[test]
fn the_same_time_settles_the_same_amount_at_any_frame_rate() {
    let dt = 0.02;
    let once = smoothing_factor(SETTLE_RATE, dt);
    // Two half-length frames land exactly where one whole frame does: that
    // is what makes the motion frame-rate independent.
    let twice = 1.0 - (1.0 - smoothing_factor(SETTLE_RATE, dt / 2.0)).powi(2);
    assert!((once - twice).abs() < 1e-6, "{once} vs {twice}");

    // A zero-length frame moves nothing; a long one nearly catches up.
    assert_eq!(smoothing_factor(SETTLE_RATE, 0.0), 0.0);
    assert!(smoothing_factor(SETTLE_RATE, 1.0) > 0.99);
    // A case turned by hand settles faster than the fan does, so it keeps up
    // with the cursor without snapping to it.
    assert!(smoothing_factor(DRAG_SETTLE_RATE, dt) > once);
}

#[test]
fn a_turn_becomes_a_rotation_about_the_cases_own_axes() {
    let cover = CoverRotation {
        yaw: 0.4,
        pitch: -0.25,
        ..default()
    };
    let (yaw, pitch, roll) = cover.rotation().to_euler(EulerRot::YXZ);
    assert!((yaw - 0.4).abs() < 1e-5, "got yaw {yaw}");
    assert!((pitch + 0.25).abs() < 1e-5, "got pitch {pitch}");
    assert!(roll.abs() < 1e-5, "the cover must not roll: {roll}");
}

#[test]
fn a_tilted_case_is_mirrored_the_other_way_up() {
    let turned = Quat::from_euler(EulerRot::YXZ, 0.4, 0.5, 0.0);
    let (_, rot, _) = reflect_in_floor((Vec3::ZERO, turned, Vec3::ONE), FLOOR_Y);
    let (yaw, pitch, roll) = rot.to_euler(EulerRot::YXZ);

    // The turn survives and the tilt flips: a case leaning back shows up in
    // the floor leaning forward, the way a real reflection would.
    assert!((yaw - 0.4).abs() < 1e-5, "got yaw {yaw}");
    assert!((pitch + 0.5).abs() < 1e-5, "got pitch {pitch}");
    assert!(roll.abs() < 1e-5, "got roll {roll}");
}

/// The wave's own source. Everything about how the backdrop looks is in there,
/// so these tests are about its text and nothing else.
fn wave_shader() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(WAVE_SHADER);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_wave_shader_is_where_the_material_says_it_is() {
    // A material names its shader by path and Bevy resolves that at runtime, so a
    // typo is a panic on the first frame rather than a compile error.
    let source = wave_shader();

    // The two things the wave reads: the viewport it is painted into, and the
    // clock it drifts on. Both arrive through Bevy's own view bindings, which is
    // what makes `view.viewport` and `globals.time` available to it.
    assert!(
        source.contains("mesh_view_bindings"),
        "the wave has to import the view bindings"
    );
    assert!(
        source.contains("forward_io::VertexOutput"),
        "the fragment entry point takes the mesh's own vertex output"
    );
    assert!(source.contains("fn fragment("), "no fragment entry point");
    assert!(
        source.contains("globals.time"),
        "the wave would stand still"
    );
}

#[test]
fn the_wave_is_measured_in_the_viewport_not_in_a_fixed_resolution() {
    // The shader this came from hardcoded 1920x1080, which would stretch the
    // ribbons on any other window or after a resize. Reading the viewport is what
    // makes it the same wave everywhere, so it is worth a test that it stays the
    // source of the frame's size.
    let source = wave_shader();

    assert!(
        source.contains("view.viewport.zw"),
        "the frame's size should come from the view"
    );
    assert!(
        !source.contains("1920") && !source.contains("1080"),
        "a fixed resolution has crept back in"
    );
}

#[test]
fn a_pad_is_recognised_from_what_the_os_hands_over() {
    // Vendor IDs first: they are the part that does not depend on how a driver
    // spells its own name.
    assert_eq!(
        classify_pad("anything", Some(0x045E), None),
        InputDevice::Xbox
    );
    assert_eq!(
        classify_pad("anything", Some(0x057E), None),
        InputDevice::Switch
    );

    // Sony's two share a vendor ID *and* their name over Bluetooth — a DualSense
    // reports itself as "Wireless Controller", which is what a DualShock 4 calls
    // itself too — so the product ID is what settles them, and the name is the
    // fallback for when the OS reports none.
    assert_eq!(
        classify_pad("Wireless Controller", Some(0x054C), Some(0x0CE6)),
        InputDevice::PlayStation5
    );
    assert_eq!(
        classify_pad("Wireless Controller", Some(0x054C), Some(0x05C4)),
        InputDevice::PlayStation4
    );
    assert_eq!(
        classify_pad("DualSense Wireless Controller", Some(0x054C), None),
        InputDevice::PlayStation5
    );
    assert_eq!(
        classify_pad("Wireless Controller", Some(0x054C), None),
        InputDevice::PlayStation4
    );

    // A pad that arrives with nothing useful still gets a family rather than the
    // keyboard's prompts: "HID-compliant game controller" is what Windows reports
    // for one it has no driver for.
    assert_eq!(
        classify_pad("HID-compliant game controller", None, None),
        InputDevice::Xbox
    );

    // And where a name is all there is, the name is what decides.
    assert_eq!(
        classify_pad("Pro Controller", None, None),
        InputDevice::Switch
    );
    assert_eq!(
        classify_pad("Xbox Wireless Controller", None, None),
        InputDevice::Xbox
    );
}

#[test]
fn the_reflection_fades_from_the_floor_line_to_nothing() {
    // The mirror is what puts a case's *bottom* against the floor, so the ramp runs
    // the other way up the geometry: full at the bottom edge, nothing at the top, and
    // the top of the case is the far end of its reflection.
    let bottom = reflection_alpha(-CASE_H * 0.5);
    let middle = reflection_alpha(0.0);
    let top = reflection_alpha(CASE_H * 0.5);

    assert!((bottom - REFLECTION_NEAR).abs() < 1e-5, "got {bottom}");
    assert!((top - REFLECTION_FAR).abs() < 1e-5, "got {top}");
    assert!(bottom > middle && middle > top, "the ramp runs backwards");

    // And it starts short of solid, which is what makes a reflection read as one
    // rather than as a second case.
    assert!(bottom < 1.0, "the reflection starts opaque: {bottom}");

    // Clamped where the chamfer reaches past the case's own height, rather than
    // going negative or over the top.
    assert!((reflection_alpha(-CASE_H) - REFLECTION_NEAR).abs() < 1e-5);
    assert!(reflection_alpha(CASE_H * 2.0).abs() < 1e-5);
}

#[test]
fn only_the_reflection_meshes_carry_the_fade() {
    // The fade lives in the mesh's vertex colours, so a case and its reflection need
    // meshes of their own. Sharing one would fade the case too, which is the failure
    // this is here to catch.
    let mut meshes = Assets::<Mesh>::default();
    let cases = CaseMeshes::build(&mut meshes, &[]);
    let faded = |handle: &Handle<Mesh>| {
        meshes
            .get(handle)
            .expect("the mesh")
            .attribute(Mesh::ATTRIBUTE_COLOR)
            .is_some()
    };

    assert!(!faded(&cases.shell), "the case's own shell is faded");
    assert!(faded(&cases.reflection_shell), "the reflection is not");
}

#[test]
fn every_action_icon_is_a_file_on_disk() {
    // The row loads these by path now rather than drawing them, so a missing or
    // renamed file is not an error anywhere — it is an icon that never appears. All
    // four are checked, and so are the SVGs they are rasterised from: losing one of
    // those would mean losing the ability to regenerate its PNG.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");

    for (icon, label) in ACTIONS {
        let path = icon_asset(icon);
        assert!(
            root.join(path).is_file(),
            "{label}'s icon is missing: {path}"
        );

        let svg = path.replace(".png", ".svg");
        assert!(
            root.join(&svg).is_file(),
            "{label}'s source SVG is missing: {svg}"
        );
    }
}

#[test]
fn every_face_of_a_case_is_wound_outward() {
    // The cases have to blend to fade, and blending a closed box needs its far faces
    // culled — which only works if the winding says which faces those are. This is
    // that assumption checked directly: from each triangle's winding, the normal
    // should point away from the middle of the case rather than towards it. A face
    // wound the wrong way is invisible once back faces are culled, which is what a
    // case-sized hole in the row looks like.
    fn positions(mesh: &Mesh) -> Vec<[f32; 3]> {
        match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(values)) => values.clone(),
            other => panic!("the mesh has no positions: {other:?}"),
        }
    }
    fn faces(mesh: &Mesh) -> Vec<[u32; 3]> {
        match mesh.indices() {
            Some(Indices::U32(indices)) => indices.as_chunks::<3>().0.to_vec(),
            other => panic!("the mesh is not indexed triangles: {other:?}"),
        }
    }

    let mut meshes = Assets::<Mesh>::default();
    let case = CaseMeshes::build(&mut meshes, &[Cover::FALLBACK]);

    for (name, handles) in [
        ("shell", vec![case.shell.clone()]),
        ("art", case.art.clone()),
    ] {
        for handle in handles {
            let mesh = meshes.get(&handle).expect("a case mesh");
            let points = positions(mesh);
            let centre = points.iter().fold([0.0f32; 3], |sum, point| {
                [sum[0] + point[0], sum[1] + point[1], sum[2] + point[2]]
            });
            let count = points.len() as f32;
            let centre = [centre[0] / count, centre[1] / count, centre[2] / count];

            let mut inward = 0;
            let mut total = 0;
            for [a, b, c] in faces(mesh) {
                let (a, b, c) = (points[a as usize], points[b as usize], points[c as usize]);
                let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let normal = [
                    ab[1] * ac[2] - ab[2] * ac[1],
                    ab[2] * ac[0] - ab[0] * ac[2],
                    ab[0] * ac[1] - ab[1] * ac[0],
                ];
                // From the middle of the face, outwards.
                let out = [
                    (a[0] + b[0] + c[0]) / 3.0 - centre[0],
                    (a[1] + b[1] + c[1]) / 3.0 - centre[1],
                    (a[2] + b[2] + c[2]) / 3.0 - centre[2],
                ];
                let facing = normal[0] * out[0] + normal[1] * out[1] + normal[2] * out[2];
                total += 1;
                if facing < 0.0 {
                    inward += 1;
                }
            }

            assert_eq!(
                inward, 0,
                "{inward} of {total} triangles in the {name} mesh are wound inward, so \
                 culling back faces would drop them"
            );
        }
    }
}

#[test]
fn a_console_remembers_where_its_selection_was() {
    // Coming back to a console lands on the game that was showing, not in the middle
    // of its library.
    assert_eq!(remembered_index(9, 12), 9);
    assert_eq!(remembered_index(0, 12), 0);

    // And inside the library that console actually has, so one whose list is
    // shorter than the index left on it cannot land past its own end.
    assert_eq!(remembered_index(9, 4), 3);
    assert_eq!(remembered_index(0, 0), 0);
}

#[test]
fn a_switch_fades_the_row_out_and_the_next_one_in() {
    // The row leaves at full strength and the next one arrives from nothing: the
    // fade is what makes the two halves of a switch read as one row being replaced
    // rather than as a row sliding off the top of the frame.
    let mut switching = ConsoleSwitch::default();
    assert_eq!(switching.row_alpha(), 1.0);

    switching.start();
    switching.advance(CONSOLE_SWITCH_SECONDS * 0.5);
    let halfway = switching.row_alpha();
    assert!(
        (halfway - 0.5).abs() < 0.001,
        "halfway out the row was at {halfway}"
    );

    // The frame the leaving phase ends is the one the row is rebuilt on, and the new
    // one starts invisible.
    assert!(switching.advance(CONSOLE_SWITCH_SECONDS * 0.5));
    assert_eq!(switching.row_alpha(), 0.0);

    // Then it holds: the library swapped, nothing on screen either side of it.
    switching.advance(CONSOLE_SWITCH_HOLD * 0.5);
    assert_eq!(switching.row_alpha(), 0.0);
    assert_eq!(
        switching.lift(),
        CONSOLE_SWITCH_LIFT,
        "the pause has to be spent clear of the frame, or the swap shows"
    );

    // And then the new row comes down.
    switching.advance(CONSOLE_SWITCH_HOLD);
    assert!(switching.row_alpha() < 0.5, "{}", switching.row_alpha());

    switching.advance(CONSOLE_SWITCH_SECONDS);
    assert_eq!(switching.row_alpha(), 1.0);
    assert_eq!(switching.lift(), 0.0);
}

#[test]
fn a_console_switch_wraps_round_both_ends() {
    // Two consoles, so one step either way reaches the other, and one more comes
    // back: the row goes round rather than stopping at the last console.
    assert_eq!(next_console(0, 2, 1), 1);
    assert_eq!(next_console(1, 2, 1), 0);
    assert_eq!(next_console(0, 2, -1), 1);
    assert_eq!(next_console(1, 2, -1), 0);
    // And with however many consoles the app actually has.
    assert_eq!(next_console(0, CONSOLES.len(), -1), CONSOLES.len() - 1);
}

#[test]
fn every_platform_logo_is_drawn_in_a_box_of_its_own_shape() {
    // A badge gives its logo a width and a height, and a picture drawn into a box
    // of the wrong shape comes out stretched — not an error anywhere, just a logo
    // that looks wrong, and the sort of thing that survives a review. Each file's
    // own size is read out of its PNG header, where a width and a height sit as two
    // big-endian u32s at byte 16, so the two can be held together without pulling in
    // a decoder.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");

    for console in &CONSOLES {
        let Some(Badge {
            path,
            width,
            height,
        }) = console.badge
        else {
            // A console with no artwork draws its name instead, and there is no file
            // for that to have to match.
            continue;
        };
        let file = root.join(path);
        assert!(
            file.is_file(),
            "{}'s badge is missing: {path}",
            console.name
        );

        let bytes = std::fs::read(&file).expect("the badge should be readable");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "{path} is not a PNG");
        let file_width = u32::from_be_bytes(bytes[16..20].try_into().unwrap()) as f32;
        let file_height = u32::from_be_bytes(bytes[20..24].try_into().unwrap()) as f32;

        let box_aspect = width / height;
        let file_aspect = file_width / file_height;
        assert!(
            (box_aspect / file_aspect - 1.0).abs() < 0.01,
            "the badge draws {path} in {width}x{height} px, which is {box_aspect:.2}:1, \
             but the file is {file_width}x{file_height}, which is {file_aspect:.2}:1 — \
             it would come out stretched"
        );

        // And it wants to be a copy between one and two times the box. Smaller and
        // it is magnified and soft; larger and every frame resamples it from full
        // resolution, which is what puts hard, stepped edges on a letterform —
        // Bevy builds no mip chain for a loaded image to sample from instead.
        assert!(
            file_width >= width
                && file_width <= width * 2.0
                && file_height >= height
                && file_height <= height * 2.0,
            "the badge draws {path} ({file_width}x{file_height}) in a {width}x{height} box; \
             it wants a copy between 1x and 2x that size, which \
             `scripts/prepare_badges.py` writes"
        );
    }
}

/// Every console's badge fits the box the two platform prompts stand either side of.
///
/// Both ways round: a box narrower than a badge moves the prompts sideways, and a box shorter
/// than one moves them up or down, because they are centred against it.
#[test]
fn the_badge_box_fits_every_badge() {
    let box_size = badge_box();
    assert!(
        box_size.x > 0.0 && box_size.y > 0.0,
        "a box of nothing would show no badge at all"
    );

    for console in &CONSOLES {
        if let Some(badge) = console.badge.as_ref() {
            assert!(
                badge.width <= box_size.x && badge.height <= box_size.y,
                "{}'s badge is {}x{} and the box is {}x{}: the prompts either side of it would \
                 move when the console changed",
                console.name,
                badge.width,
                badge.height,
                box_size.x,
                box_size.y
            );
        }
    }
}

#[test]
fn every_prompt_path_is_a_file_in_the_icon_set() {
    // A prompt path that does not exist is not an error anywhere — it is a prompt
    // that silently never appears. All twenty are checked against the set itself.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let devices = [
        InputDevice::Keyboard,
        InputDevice::Xbox,
        InputDevice::PlayStation4,
        InputDevice::PlayStation5,
        InputDevice::Switch,
    ];

    for device in devices {
        for action in 0..ACTIONS.len() {
            let path = prompt_path(device, action)
                .unwrap_or_else(|| panic!("{device:?} has no prompt for action {action}"));
            assert!(
                root.join(&path).is_file(),
                "{device:?}'s prompt for action {action} is missing: {path}"
            );
        }
    }
}

/// Both platform prompts exist for every family, and they name the keys that really do it.
#[test]
fn every_platform_prompt_path_is_a_file_in_the_icon_set() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let devices = [
        InputDevice::Keyboard,
        InputDevice::Xbox,
        InputDevice::PlayStation4,
        InputDevice::PlayStation5,
        InputDevice::Switch,
    ];

    for device in devices {
        for step in PlatformStep::BOTH {
            let path = platform_prompt_path(device, step)
                .unwrap_or_else(|| panic!("{device:?} has no prompt for {step:?}"));
            assert!(
                root.join(&path).is_file(),
                "{device:?}'s prompt for {step:?} is missing: {path}"
            );
        }
    }

    // The three tables are read by the same index, and `switch_input` asks the step for its
    // key and its button rather than naming them itself — so what the prompt beside the badge
    // draws is what really changes the console. `KeyQ` is spelled Q in the icon set and
    // nowhere else knows both, which is the one thing holding the two together.
    assert_eq!(PLATFORM_KEYS.len(), PlatformStep::BOTH.len());
    assert_eq!(PLATFORM_BUTTONS.len(), PlatformStep::BOTH.len());
    assert_eq!(PLATFORM_LETTERS.len(), PlatformStep::BOTH.len());
    for (step, letter) in PlatformStep::BOTH.into_iter().zip(PLATFORM_LETTERS) {
        assert_eq!(
            format!("{:?}", step.key()),
            format!("Key{letter}"),
            "{step:?} switches on {:?} but its prompt says {letter}",
            step.key()
        );
    }

    // Back is the first of the two in every table, and it moves the console the other way
    // from forward. The key, the pad's button and a click on the prompt all read this, so
    // there is one direction per step and not three.
    assert_eq!(PlatformStep::Back.key(), PLATFORM_KEYS[0]);
    assert_eq!(PlatformStep::Back.button(), PLATFORM_BUTTONS[0]);
    assert_eq!(PlatformStep::Back.step(), -1);
    assert_eq!(PlatformStep::Forward.step(), 1);
}

/// Every console answers to its own slug, which is what `--console` takes.
#[test]
fn every_console_answers_to_its_slug() {
    for (index, console) in CONSOLES.iter().enumerate() {
        assert_eq!(
            console_by_slug(console.slug),
            Some(index),
            "{}'s own slug should name it",
            console.name
        );
    }
    assert_eq!(console_by_slug("PS2"), Some(1), "any case");
    assert_eq!(console_by_slug("nintendo"), None);

    assert_eq!(
        Args::parse(["--console".to_string(), "ps2".to_string()]).console,
        Some("ps2".to_string())
    );
}

/// Every platform names a console, and every console has a platform: the literals in
/// `settings.json` are the slugs, so a console cannot be added without one.
#[test]
fn every_platform_names_a_console() {
    assert_eq!(Platform::ALL.len(), CONSOLES.len());

    for (platform, console) in Platform::ALL.iter().zip(CONSOLES.iter()) {
        assert_eq!(
            platform.slug(),
            console.slug,
            "{}'s platform should be its slug",
            console.name
        );
        assert_eq!(
            serde_json::to_value(platform).expect("serialise a platform"),
            serde_json::json!(console.slug),
            "{} should be written as its slug",
            console.name
        );
        assert_eq!(
            serde_json::from_value::<Platform>(serde_json::json!(console.slug))
                .expect("parse a slug"),
            *platform,
            "{}'s slug should read back as its platform",
            console.name
        );
    }
}

#[test]
fn every_platform_accepts_lowercase_extensions() {
    for platform in Platform::ALL {
        assert!(
            !platform.extensions().is_empty(),
            "{} has no accepted extensions",
            platform.slug()
        );
        for extension in platform.extensions() {
            assert_eq!(
                *extension,
                extension.to_ascii_lowercase(),
                "{}'s extensions are compared in lowercase",
                platform.slug()
            );
        }
    }
    assert!(Platform::GameCube.extensions().contains(&"iso"));
    assert!(Platform::GameCube.extensions().contains(&"gcm"));
    assert_eq!(Platform::Ps2.extensions(), ["iso"].as_slice());
}

#[test]
fn the_hotkeys_are_the_ones_the_prompts_advertise() {
    // The keyboard's four are the mnemonics the row's own docs promise, and the
    // pad's four are the face buttons in the order the prompts are drawn in —
    // bottom, left, top, right — so one row of prompts reads the same on an Xbox
    // pad and a PlayStation one.
    assert_eq!(KEYS.len(), ACTIONS.len());
    assert_eq!(BUTTONS.len(), ACTIONS.len());
    assert_eq!(KEYS[0], KeyCode::Space);
    assert_eq!(KEYS[3], KeyCode::KeyF);
    assert_eq!(BUTTONS[0], GamepadButton::South);
    assert_eq!(BUTTONS[3], GamepadButton::East);
}

#[test]
fn the_action_row_sits_in_a_box_of_dark_glass() {
    // Three words do all the work in the look — dark, semi-transparent, hairline — and each
    // of them fails in a way that still draws: an opaque fill stops being glass and becomes
    // a bar across the artwork, a fill lighter than the words puts them on a pale ground,
    // and an edge that thickens stops reading as a rim and starts reading as a border. The
    // geometry (radius, padding) is left alone here: it is visible at a glance and tuned by
    // eye, where these three are tuned by accident.
    let luma = |colour: Srgba| 0.2126 * colour.red + 0.7152 * colour.green + 0.0722 * colour.blue;
    let glass = |colour: Srgba| colour.alpha > 0.0 && colour.alpha < 1.0;
    let hairline = |px: f32| (0.0..=1.0).contains(&px);

    assert!(
        luma(ACTION_BOX_INK) < luma(ITEM_INK),
        "the box's fill is lighter than the words it holds"
    );
    for (name, colour) in [("fill", ACTION_BOX_INK), ("edge", ACTION_BOX_EDGE)] {
        assert!(
            glass(colour),
            "the box's {name} is not semi-transparent, so the artwork behind it cannot show"
        );
    }

    assert!(
        hairline(ACTION_BOX_EDGE_PX),
        "the box's edge is not a hairline"
    );
    assert!(
        luma(ACTION_BOX_EDGE) > luma(ACTION_BOX_INK),
        "the box's edge does not read against its own fill"
    );
}

#[test]
fn every_icon_fills_about_the_same_area_and_keeps_its_corners_clear() {
    // Four icons drawn from four different bits of maths, so nothing but a
    // test will notice if one of them comes out as a blob or disappears.
    const SIZE: u32 = 64;
    let areas: Vec<usize> = [Icon::Play, Icon::Details, Icon::Settings, Icon::Favourite]
        .into_iter()
        .map(|icon| {
            let image = icon_texture(icon);
            assert_eq!(image.texture_descriptor.size.width, SIZE);
            assert_eq!(image.texture_descriptor.size.height, SIZE);
            assert_eq!(image.data.len() as u32, SIZE * SIZE * 4);
            let pixels = image.data.as_chunks::<4>().0;
            // White mask, alpha carrying the shape.
            assert!(pixels.iter().all(|pixel| pixel[..3] == [255, 255, 255]));

            // Square corners stay clear, so all four icons occupy the same
            // frame instead of one of them being wider than the others.
            let last = (SIZE - 1) as usize;
            for corner in [0, last, last * SIZE as usize, last * SIZE as usize + last] {
                assert_eq!(pixels[corner][3], 0, "{icon:?} reaches a corner");
            }
            pixels.iter().filter(|pixel| pixel[3] > 0).count()
        })
        .collect();

    let total = (SIZE * SIZE) as usize;
    for area in &areas {
        // At least a tenth of the square and no more than half of it: the
        // icons are 20 px on screen, so anything thinner vanishes and
        // anything fatter closes up.
        assert!(
            *area > total / 10,
            "an icon covers only {area} of {total} pixels: {areas:?}"
        );
        assert!(
            *area < total / 2,
            "an icon covers {area} of {total} pixels: {areas:?}"
        );
    }
    // And they read as a set: no icon is more than twice another's weight.
    let lightest = *areas.iter().min().unwrap() as f32;
    let heaviest = *areas.iter().max().unwrap() as f32;
    assert!(
        heaviest < lightest * 2.0,
        "icon weights are too uneven: {areas:?}"
    );
}

/// WCAG 2.x relative luminance of a colour, for the contrast checks below.
fn relative_luminance(colour: Srgba) -> f32 {
    let channel = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(colour.red) + 0.7152 * channel(colour.green) + 0.0722 * channel(colour.blue)
}

fn contrast_ratio(a: Srgba, b: Srgba) -> f32 {
    let (x, y) = (relative_luminance(a), relative_luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn every_action_state_is_distinguishable_and_legible() {
    let rest = item_look(false, false, false);
    let hovered = item_look(true, false, false);
    let focused = item_look(false, true, false);
    let pressed = item_look(false, false, true);
    let looks = [rest, hovered, focused, pressed];

    // With no fill to change, the ink and the outline round it together have
    // to say what the pointer and the pad are doing, and no two states may
    // look alike.
    for (first, a) in looks.iter().enumerate() {
        for (second, b) in looks.iter().enumerate() {
            assert!(
                first == second || a.ink != b.ink || a.outline != b.outline,
                "states {first} and {second} look the same: {a:?} and {b:?}"
            );
        }
    }

    // Pressing wins over everything, so clicking the item that already has
    // the focus still reads as a press.
    assert_eq!(pressed.ink, ITEM_INK_STRONG);
    assert_eq!(pressed.outline, OUTLINE_INK);
    assert_eq!(item_look(true, true, true).outline, OUTLINE_INK);

    // Nothing at all is drawn round an item at rest, which is what "no bubbles"
    // comes to, and the three states a player needs feedback for are then all
    // more definite than that, in the order a player would expect them.
    assert_eq!(rest.outline.alpha, 0.0);
    assert!(hovered.outline.alpha > 0.0 && hovered.outline.alpha < focused.outline.alpha);
    assert!(pressed.outline.alpha > focused.outline.alpha);

    // And at rest every item is the same as every other one: the row has no
    // favourite, so nothing picks the first action out of the four.
    assert_eq!(rest.ink, ITEM_INK);
    assert_eq!(rest.outline, ITEM_RING.with_alpha(0.0));

    // Legibility: every ink clears AA (4.5:1) against the scrim, which is
    // what a label sits on now that the fills are gone. That is the scrim's
    // own colour — the darkest ground the interface has, and where the
    // reflection behind it is dark. Over the brighter parts of a reflection
    // the scrim is a curtain of about half opacity or more, and the frame
    // measurements in the README are taken over a real one.
    for look in looks {
        let ratio = contrast_ratio(look.ink, SCRIM_INK);
        assert!(
            ratio >= 4.5,
            "{look:?} only reaches {ratio:.2}:1 against the scrim"
        );
    }
}

/// The card's shadow is solid where the words sit and gone at every edge.
#[test]
fn the_scrim_is_solid_in_the_middle_and_fades_at_every_edge() {
    let scrim = hud_scrim_texture();
    let size = scrim.size();
    let data: &[u8] = &scrim.data;
    let pixel = |x: u32, y: u32| {
        let at = ((y * size.x + x) * 4) as usize;
        // Alpha, then red: the ink is near black, so the shadow is only its alpha.
        (data[at + 3], data[at])
    };

    // Where the title, the description and the action row sit, it is at full alpha and
    // the scrim's own dark ink.
    let (alpha, red) = pixel(size.x / 2, size.y / 2);
    assert_eq!(alpha, 255, "the shadow should be solid under the words");
    assert!(red <= 4, "the shadow should be near black, got red {red}");

    // And every edge is clear — bar the odd unit of rounding where a pixel's centre sits a
    // hair inside the boundary — so it has no border of its own to lay over the artwork.
    for (x, y) in [
        (0, size.y / 2),
        (size.x - 1, size.y / 2),
        (size.x / 2, 0),
        (size.x / 2, size.y - 1),
    ] {
        assert!(
            pixel(x, y).0 <= 8,
            "the edge at ({x}, {y}) is not clear: alpha {}",
            pixel(x, y).0
        );
    }

    // The fade away from the middle is a long, even ramp rather than a plateau that gives
    // way to a cliff — that ramp is what "no edge to find" means, and a short one is exactly
    // what a hard edge looks like.
    let middle = size.y / 2;
    let outward: Vec<u8> = (0..=middle)
        .map(|d| pixel(size.x / 2, middle - d).0)
        .collect();
    assert!(
        outward.windows(2).all(|pair| pair[0] >= pair[1]),
        "the fade rises on the way out: {outward:?}"
    );
    assert!(
        outward[(middle * 3 / 4) as usize] > 60,
        "the fade is over too quickly to be soft: {} at three quarters out",
        outward[(middle * 3 / 4) as usize]
    );
    assert_eq!(outward[middle as usize], 0, "the very edge should be clear");
}

#[test]
fn focus_walks_the_row_and_wraps_at_both_ends() {
    assert_eq!(next_focus(0, 4, false), 1);
    assert_eq!(next_focus(3, 4, false), 0);
    assert_eq!(next_focus(0, 4, true), 3);
    assert_eq!(next_focus(2, 4, true), 1);
    // Degenerate: an empty row must not divide by zero or panic.
    assert_eq!(next_focus(0, 0, false), 0);
}

#[test]
fn stepped_index_advances_and_clamps() {
    assert_eq!(stepped_index(0, 1, 20), 1);
    assert_eq!(stepped_index(5, -1, 20), 4);
    // Clamped at the ends rather than wrapping or panicking.
    assert_eq!(stepped_index(0, -1, 20), 0);
    assert_eq!(stepped_index(19, 1, 20), 19);
    assert_eq!(stepped_index(0, 100, 20), 19);
    // Degenerate input must not underflow.
    assert_eq!(stepped_index(0, 1, 0), 0);
}

#[test]
fn selected_case_faces_the_camera_from_in_front_of_the_row() {
    let (pos, rot, scale) = case_layout(0.0);
    // Forward of the arc, facing the viewer, at full size.
    assert_eq!(pos, Vec3::new(0.0, 0.0, SELECT_FORWARD));
    assert_eq!(rot, Quat::IDENTITY);
    assert_eq!(scale, Vec3::splat(CASE_SCALE));

    // Every other case stays on the arc: the row must not shift when the
    // selection moves, only the one case that stands out of it.
    for offset in [-1.0, 1.0, 2.0, -3.0] {
        let (pos, _, _) = case_layout(offset);
        assert!(pos.z < 0.0, "offset {offset} came forward too: {pos:?}");
    }
}

/// Two boxes on the XZ plane, each given as `(centre, half extents, turn
/// about Y)`. The separating axis test: they overlap unless some axis
/// separates them.
fn boxes_overlap(a: (Vec2, Vec2, f32), b: (Vec2, Vec2, f32)) -> bool {
    let radius = |(_, half, turn): (Vec2, Vec2, f32), axis: Vec2| {
        // Local +X maps to (cos, -sin) and local +Z to (sin, cos) under a
        // rotation about Y, which is how the scene turns a case.
        let x_axis = Vec2::new(turn.cos(), -turn.sin());
        let z_axis = Vec2::new(turn.sin(), turn.cos());
        half.x * x_axis.dot(axis).abs() + half.y * z_axis.dot(axis).abs()
    };
    let mut candidates = Vec::new();
    for (_, _, turn) in [a, b] {
        candidates.push(Vec2::new(turn.cos(), -turn.sin()));
        candidates.push(Vec2::new(turn.sin(), turn.cos()));
    }
    candidates
        .iter()
        .all(|axis| (b.0 - a.0).dot(*axis).abs() <= radius(a, *axis) + radius(b, *axis))
}

#[test]
fn a_turned_case_never_cuts_into_its_neighbours() {
    // A case turned by hand sweeps a circle around its centre, and tilting it
    // makes that circle much bigger — a case laid over by the full
    // `DRAG_PITCH_LIMIT` reaches 1.04 m, against the 0.68 m of a case merely
    // turned — so the turn alone is not enough to test. This sweeps both, a
    // degree at a time.
    let (hero, _, hero_scale) = case_layout(0.0);
    let (neighbour, neighbour_rot, neighbour_scale) = case_layout(1.0);
    let neighbour_turn = neighbour_rot.to_euler(EulerRot::YXZ).0;
    let neighbour_half = Vec2::new(CASE_W, CASE_D) * 0.5 * neighbour_scale.x;
    let neighbour_box = (
        Vec2::new(neighbour.x, neighbour.z),
        neighbour_half,
        neighbour_turn,
    );

    for yaw_step in -180..=180 {
        let yaw = yaw_step as f32 * PI / 180.0;
        for pitch_step in -18..=18 {
            let pitch = pitch_step as f32 / 18.0 * DRAG_PITCH_LIMIT;
            // A tilt about a horizontal axis swings the case's height into
            // its depth, so the footprint spreads front-to-back and not
            // sideways.
            let (sin, cos) = pitch.sin_cos();
            let half = Vec2::new(
                CASE_W * 0.5,
                CASE_H * 0.5 * sin.abs() + CASE_D * 0.5 * cos.abs(),
            ) * hero_scale.x;
            let hero_box = (Vec2::new(hero.x, hero.z), half, yaw);

            assert!(
                !boxes_overlap(hero_box, neighbour_box),
                "turned {:+.0} degrees and tilted {:+.0}, the case cuts into its neighbour",
                yaw.to_degrees(),
                pitch.to_degrees()
            );
        }
    }

    // Why that holds at every angle: the selection stands `SELECT_FORWARD` in
    // front of the arc, so the two boxes are a metre apart in depth — far more
    // than the 0.14 m of depth the two of them take up together — and no turn or
    // tilt can close that. It is `SELECT_FORWARD` that buys this, not the
    // spacing: at this arc the neighbours overlap on the X axis by design, the
    // way a coverflow's cases do, and the depth is what keeps them apart.
    let depth_gap = hero.z - neighbour.z;
    assert!(
        depth_gap > 0.9,
        "only {depth_gap:.2} m of clearance in depth between the selection and its neighbour"
    );
}

#[test]
fn the_row_curves_away_symmetrically() {
    let (left_pos, left_rot, left_scale) = case_layout(-1.0);
    let (right_pos, right_rot, right_scale) = case_layout(1.0);

    // Mirrored in X, and both sit behind the selection.
    assert!((right_pos.x + left_pos.x).abs() < 1e-6);
    assert!((right_pos.z - left_pos.z).abs() < 1e-6);
    assert!(right_pos.x > 0.0, "the right neighbour sits to the right");
    assert!(right_pos.z < 0.0, "neighbours curve away from the viewer");

    // Turned to face the viewer along the arc, and then leaned on by the gain the
    // row turns its cases by. Both halves are the row's shape: the arc decides the
    // angle, the gain decides how much of it is used.
    assert_eq!(right_rot, Quat::from_rotation_y(-ARC_STEP * ARC_YAW_GAIN));
    assert_eq!(left_rot, Quat::from_rotation_y(ARC_STEP * ARC_YAW_GAIN));

    assert_eq!(right_scale, left_scale);
    assert!((right_scale.x - (1.0 - SCALE_FALLOFF) * CASE_SCALE).abs() < 1e-6);
}

#[test]
fn the_fan_flattens_out_and_then_recedes() {
    // The limit falls at ARC_MAX_ANGLE / ARC_STEP steps out; take offsets
    // past it in those terms so re-tuning the fan cannot quietly turn this
    // test into a no-op.
    let limit = (ARC_MAX_ANGLE / ARC_STEP).ceil();
    let at_limit = case_layout(limit + 1.0);
    let beyond = case_layout(limit + 6.0);

    // The turn stops at the limit...
    assert_eq!(at_limit.1, Quat::from_rotation_y(-ARC_MAX_ANGLE));
    assert_eq!(beyond.1, Quat::from_rotation_y(-ARC_MAX_ANGLE));

    // ...the sideways offset saturates...
    assert!((at_limit.0.x - beyond.0.x).abs() < 1e-5);

    // ...and everything past that just goes further back, by `ARC_RECEDE` for
    // every step taken past the limit — worked out from the steps rather than
    // assumed, so re-tuning the fan cannot quietly turn this into a no-op.
    let steps_past = 5.0 * ARC_STEP;
    let expected = -steps_past * ARC_RECEDE;
    let receded = beyond.0.z - at_limit.0.z;
    assert!(
        (receded - expected).abs() < 1e-4,
        "expected to recede {expected:.3} m, receded {receded:.3} m"
    );

    // Wherever we are in a long list, we stay behind the selection (which stands
    // `SELECT_FORWARD` in front of the row) and in front of the camera.
    for offset in -6..=6 {
        let (pos, _, scale) = case_layout(offset as f32);
        assert!(
            pos.z <= SELECT_FORWARD,
            "offset {offset} wrapped forward: {pos:?}"
        );
        assert!(pos.x.abs() < ARC_RADIUS);
        assert!(scale.x >= 0.55 * CASE_SCALE);
    }
}

#[test]
fn a_reflection_lands_below_the_floor_and_is_mirrored() {
    let layout = case_layout(2.0);
    let (pos, rot, scale) = reflect_in_floor(layout, FLOOR_Y);

    // Same footprint, dropped to the far side of the floor.
    assert_eq!(pos.x, layout.0.x);
    assert_eq!(pos.z, layout.0.z);
    assert!((pos.y - (2.0 * FLOOR_Y - layout.0.y)).abs() < 1e-6);
    assert!(pos.y < FLOOR_Y, "the reflection must be under the floor");

    // Orientation matches (a pure turn is unaffected by the mirror); the
    // geometry itself is flipped in Y.
    assert!(
        rot.dot(layout.1).abs() > 1.0 - 1e-6,
        "expected {layout:?}, got {rot:?}"
    );
    assert_eq!(scale.x, layout.2.x);
    assert_eq!(scale.y, -layout.2.y);
    assert_eq!(scale.z, layout.2.z);
}

/// Every case's reflection meets its own foot, not only the centred one's.
#[test]
fn every_reflection_meets_its_own_case() {
    // The world-Y gap between a case's foot and the top of its reflection, as the row
    // places them. A case is centred on the origin, so a shrunk one — a step or two off
    // the selection — has its foot higher than a full-size case's; reflecting them all in
    // the one `FLOOR_Y` used to leave the fanned-out reflections hanging well below.
    let gap = |offset: f32| {
        let (position, rotation, scale) = case_layout(offset);
        let (mirror, _, _) =
            reflect_in_floor((position, rotation, scale), reflection_floor(scale.y));
        let foot = position.y - 0.5 * scale.y * CASE_H;
        let reflection_top = mirror.y + 0.5 * scale.y * CASE_H;
        reflection_top - foot
    };

    // The reflection starts the same 0.03 under the foot the centred case's does — the
    // `0.015` the floor sits below a case at `CASE_SCALE`, seen twice, minus a hair.
    let centred = gap(0.0);
    assert!(
        (centred + 0.03).abs() < 1e-4,
        "the centred gap is {centred}, expected -0.03"
    );
    // And every other case's reflection meets its case by the same margin, however far
    // down the fan it has been scaled.
    for offset in [-5.0, -3.0, -2.0, -1.0, 1.0, 2.0, 3.0, 5.0] {
        assert!(
            (gap(offset) - centred).abs() < 1e-4,
            "offset {offset} parts by {}, the centred case by {centred}",
            gap(offset)
        );
    }
}

#[test]
fn debug_text_shows_placeholders_before_measurements_exist() {
    let text = format_debug_text(None, None, None, 0.0, "Fifo", "1280x720");
    assert_eq!(text.lines().count(), 7, "got: {text}");
    assert!(text.contains("---"), "got: {text}");
    assert!(text.contains("Fifo"), "got: {text}");
    assert!(text.contains("1280x720"), "got: {text}");
    // The frame rate, the frame time and the entity count have nothing to show yet. The worst
    // frame is measured here rather than read from the diagnostics store, so it always has a
    // number — zero until the app's second frame.
    assert!(text.contains("Worst"), "got: {text}");
    assert!(text.contains("0.00 ms"), "got: {text}");
}

#[test]
fn debug_text_formats_measurements() {
    let text = format_debug_text(
        Some(59.94),
        Some(16.68),
        Some(27.0),
        33.02,
        "Fifo",
        "2560x1440",
    );
    assert_eq!(text.lines().count(), 7, "got: {text}");
    assert!(text.contains("59.9"), "got: {text}");
    assert!(text.contains("16.68 ms"), "got: {text}");
    assert!(text.contains("27"), "got: {text}");
    // The worst frame of the session is the number that says whether an animation is even.
    assert!(text.contains("33.02 ms"), "got: {text}");
    assert!(text.contains("Fifo"), "got: {text}");
    assert!(text.contains("2560x1440"), "got: {text}");
}

#[test]
fn every_layer_of_the_outline_is_lit_and_faded() {
    for layer in OUTLINE_LAYERS {
        let material = outline_material(layer.fade);

        // Front faces culled, and not double sided: this is what turns a grown
        // shell into a rim, and what keeps it from covering the case it is round.
        assert_eq!(material.cull_mode, Some(Face::Front));
        assert!(!material.double_sided);

        // It carries its own light and nothing else, and that light is the accent
        // turned up far enough for the bloom pass to see once the layers have
        // stacked — which the test below asks about.
        assert_eq!(material.reflectance, 0.0);
        assert_eq!(material.emissive, OUTLINE_EMISSIVE);

        // Laid over the space around the case rather than painted on it, which is
        // what lets the layers stack into a fade rather than a flat band.
        assert_eq!(material.alpha_mode, AlphaMode::Blend);
        assert_eq!(material.base_color, Color::srgba(0.0, 0.0, 0.0, layer.fade));
        assert!(
            material.base_color.alpha() < 1.0,
            "a layer that does not fade is an opaque one"
        );
        assert!(
            layer.of > 0.0 && layer.of <= 1.0,
            "a layer reaches {:.2} of the outline's width",
            layer.of
        );
    }
    // Thinner than the four pixels it was — a metre is 162 px at the depth the
    // selection stands at — but not so thin it disappears between two pixels.
    let px = OUTLINE_METRES * 162.0;
    assert!(
        (2.0..3.0).contains(&px),
        "the stroke is {px:.1} px across, which is not thinner"
    );
}

/// The glow's falloff is smooth: the ink steps by the same small amount at every layer.
///
/// Four layers with fades from 0.18 to 0.55 stepped the total by about a fifth of the accent each,
/// and the stroke is a dozen pixels across where the details put a case — so each of those steps was
/// a ring a few pixels wide. What this holds is the size of the steps: even ones, and small enough
/// that a layer is a shade rather than a band.
#[test]
fn the_outline_falls_off_in_even_steps() {
    let count = OUTLINE_LAYERS.len() as f32;
    let mut previous = 0.0;
    let mut steps = Vec::new();

    // Sampled in the middle of each band, from the stroke's edge inwards: the total the layers
    // reaching that far have put down between them, which piles up towards the case.
    for band in (0..OUTLINE_LAYERS.len()).rev() {
        let across = (2.0 * band as f32 + 1.0) / (2.0 * count);
        let coverage = outline_coverage(across);
        assert!(
            coverage > previous,
            "the total should only grow inwards, and {across:.3} of the way out it does not"
        );
        steps.push(coverage - previous);
        previous = coverage;
    }

    // The whole pile, right at the case, and nothing beyond the widest layer.
    assert!(
        (previous - OUTLINE_INNER_ALPHA).abs() < 1e-4,
        "the layers put down {previous:.3} of the accent at the case, not {OUTLINE_INNER_ALPHA}"
    );
    assert_eq!(
        outline_coverage(1.0),
        0.0,
        "nothing reaches past the stroke"
    );

    let smallest = steps.iter().copied().fold(f32::MAX, f32::min);
    let largest = steps.iter().copied().fold(0.0, f32::max);
    assert!(
        largest - smallest < 1e-4,
        "the steps should be even: {smallest:.3} against {largest:.3}"
    );
    assert!(
        largest < 0.1,
        "the widest step is {largest:.3} of the accent, which is a ring rather than a shade"
    );
}

#[test]
fn the_outline_is_heaviest_at_the_case_and_faintest_at_its_edge() {
    // None of this makes the outline thicker than it was: the widest layer
    // reaches exactly OUTLINE_METRES out and nothing reaches further.
    let farthest = OUTLINE_LAYERS.iter().fold(0.0f32, |far, l| far.max(l.of));
    assert!(
        (farthest - 1.0).abs() < 1e-6,
        "the outline reaches {farthest} of the width it is allowed"
    );

    // And it fades the way round it is meant to: never lighter on the way out.
    // Steps of an eighth, because the layers land on quarters. The first step
    // is measured against 1.0, which the stroke can only ever be lighter than.
    let mut previous = 1.0;
    for step in 0..=8 {
        let across = step as f32 / 8.0;
        let coverage = outline_coverage(across);
        assert!(
            coverage <= previous + 1e-6,
            "the outline lightens at {across:.3} of the way out"
        );
        previous = coverage;
    }

    // Heavy where it meets the case and faint where it lets go of it: an
    // outline that ended as strongly as it started is the flat band this was.
    let at_the_case = outline_coverage(0.0);
    let at_the_edge = outline_coverage(0.99);
    assert!(
        at_the_case > 0.7,
        "the stroke starts at {at_the_case:.2} of the accent, which is thin"
    );
    assert!(
        at_the_edge < 0.3,
        "the stroke ends at {at_the_edge:.2} of the accent, which is not faint"
    );
    assert!(
        at_the_case > at_the_edge * 2.0,
        "the fade is only {:.1} times over the stroke",
        at_the_case / at_the_edge
    );

    // The heavy end still has to clear 1.0 of blue, or the bloom pass never
    // sees the outline at all — which is the brightness the flat stroke had,
    // at the place along it that matters.
    let lit = OUTLINE_EMISSIVE.blue * at_the_case;
    assert!(
        lit > 1.0,
        "the stroke puts only {lit:.2} of blue against the case"
    );
}

#[test]
fn the_outline_is_the_same_width_all_the_way_round() {
    // What the grown shell adds to the case, in metres: it has to come out at
    // twice OUTLINE_METRES — that much on each half extent — on every axis,
    // which is the whole reason the scale is worked out one axis at a time. A
    // single number for all three would lay centimetres of outline across the
    // front and back of a case and millimetres along its edges.
    for scale in [Vec3::splat(CASE_SCALE), Vec3::splat(CASE_SCALE * 0.6)] {
        let grown = scale * outline_scale(scale, OUTLINE_METRES);
        // Each axis in turn: the case's own extent, the scale the fan gave it,
        // and the scale its outline wears.
        for (extent, plain, outlined) in [
            (CASE_W, scale.x, grown.x),
            (CASE_H, scale.y, grown.y),
            (CASE_D, scale.z, grown.z),
        ] {
            let added = extent * outlined - extent * plain;
            assert!(
                (added - 2.0 * OUTLINE_METRES).abs() < 1e-5,
                "the outline is {added:.5} m across, not {}",
                2.0 * OUTLINE_METRES
            );
        }
    }

    // And the three axes are the right way round: the thin one needs the most
    // growth to gain the same millimetres, and the wide one the least.
    let scale = Vec3::splat(CASE_SCALE);
    let grown = scale * outline_scale(scale, OUTLINE_METRES);
    assert!(grown.z > grown.x, "the thin axis should grow the most");
    assert!(grown.x > grown.y, "and the wide one more than the tall one");
}

#[test]
fn an_icon_outline_grows_the_icon_by_its_own_thickness() {
    const SIDE: usize = 64;
    const BOX: f32 = ICON_SIZE + 2.0 * ICON_OUTLINE_PX;
    let fill = icon_texture(Icon::Details);
    let outline = icon_outline_texture(Icon::Details);
    let fill = fill.data.as_chunks::<4>().0;
    let outline = outline.data.as_chunks::<4>().0;

    // How far the shape reaches from the middle of its texture, in texture
    // pixels. Both textures are 64 px across, but they are shown over boxes of
    // different sizes, so the two have to be brought onto the screen before
    // they can be compared: a texture pixel is 32/64 of a screen pixel on the
    // icon and 36/64 on its outline.
    let middle = SIDE as f32 / 2.0;
    let reach = |pixels: &[[u8; 4]]| {
        let mut farthest = 0.0f32;
        for (i, pixel) in pixels.iter().enumerate() {
            if pixel[3] > 8 {
                let (x, y) = (i % SIDE, i / SIDE);
                farthest = farthest
                    .max((x as f32 + 0.5 - middle).abs())
                    .max((y as f32 + 0.5 - middle).abs());
            }
        }
        farthest
    };
    let grown = reach(outline) / SIDE as f32 * BOX - reach(fill) / SIDE as f32 * ICON_SIZE;
    assert!(
        (grown - ICON_OUTLINE_PX).abs() < 0.5,
        "the outline grew the icon by {grown:.2} px, not {ICON_OUTLINE_PX}"
    );

    // Growing a shape can only cover more of it, and the corners stay clear:
    // the grown shape just reaches the edge of its own texture, which is what
    // stops the outline being cropped.
    let covered = |pixels: &[[u8; 4]]| pixels.iter().filter(|pixel| pixel[3] > 128).count();
    assert!(covered(outline) > covered(fill));
    for corner in [0, SIDE - 1, (SIDE - 1) * SIDE, SIDE * SIDE - 1] {
        assert_eq!(outline[corner][3], 0, "the outline reaches a corner");
    }
}

#[test]
fn a_held_direction_waits_then_speeds_up() {
    // Nothing at all for the first moment, so a tap is one case and no more.
    assert_eq!(held_scroll_rate(0.0), 0.0);
    assert_eq!(held_scroll_rate(SCROLL_DELAY - 0.01), 0.0);
    assert_eq!(held_scroll_rate(SCROLL_DELAY), SCROLL_START_RATE);

    // Then it climbs, never dipping, up to the full rate and no further.
    let mut previous = SCROLL_START_RATE;
    for step in 0..=200 {
        let rate = held_scroll_rate(SCROLL_DELAY + SCROLL_RAMP * step as f32 / 100.0);
        assert!(rate >= previous - 1e-6, "the ramp dips at step {step}");
        previous = rate;
    }
    assert_eq!(
        held_scroll_rate(SCROLL_DELAY + SCROLL_RAMP),
        SCROLL_MAX_RATE
    );
    assert_eq!(held_scroll_rate(60.0), SCROLL_MAX_RATE);

    // A direction held for one frame moves nothing through the repeat: the
    // arrow key's own press is what moves that one case.
    let mut state = ScrollRepeat::default();
    assert_eq!(held_scroll_steps(&mut state, 1, 1.0 / 60.0), 0);

    // Held, it moves — and the longer it is held the further it gets, which
    // is the whole point of the ramp.
    let frames = |seconds: f32| {
        let mut state = ScrollRepeat::default();
        let mut moved = 0;
        for _ in 0..(seconds * 60.0) as i32 {
            moved += held_scroll_steps(&mut state, 1, 1.0 / 60.0);
        }
        moved
    };
    let short = frames(0.6);
    let long = frames(2.0);
    assert!(short >= 1, "holding for 0.6 s moved nothing");
    assert!(long > short * 4, "2 s moved {long}, 0.6 s moved {short}");
    // Two seconds crosses a twelve-case library three times over: 0.35 s of
    // nothing, then 1.1 s of ramp averaging 23.5/s, then 0.55 s at 40/s.
    assert!(long >= 36, "two seconds only moved {long} cases");

    // The other way moves the other way, and letting go forgets the timer
    // rather than banking the ramp up for the next press.
    let mut state = ScrollRepeat::default();
    assert!(held_scroll_steps(&mut state, -1, 0.5) < 0);
    assert_eq!(held_scroll_steps(&mut state, 0, 0.5), 0);
    assert_eq!(state.held, 0.0);
    assert_eq!(state.direction, 0);
}

/// The selection moves at most once per interval, whatever asked it to.
#[test]
fn the_selection_moves_at_most_once_per_interval() {
    // The interval is the repeat ramp's own ceiling written as a period, so the two agree:
    // forty cases a second is one about every 25 ms.
    assert_eq!(SCROLL_MAX_RATE, 40.0);
    assert!((SCROLL_MAX_RATE * SCROLL_MIN_INTERVAL - 1.0).abs() < 1e-5);

    // Checked against the interval rather than a number, so the test does not have to be
    // retuned every time the rate moves.
    let interval = SCROLL_MIN_INTERVAL;
    let mut last = None;
    // Nothing has moved yet, so the first step is never made to wait.
    assert!(pace_allows(&mut last, 0.0));
    // Then nothing for the interval, however often a frame asks.
    assert!(!pace_allows(&mut last, interval / 2.0));
    assert!(!pace_allows(&mut last, interval * 0.99));
    assert!(pace_allows(&mut last, interval));
    // And again: a burst cannot bank steps up to spend after the wheel has stopped.
    assert!(!pace_allows(&mut last, interval * 1.5));
    assert!(!pace_allows(&mut last, interval * 1.99));
    assert!(pace_allows(&mut last, interval * 2.0));
}

#[test]
fn the_wheel_moves_one_case_per_notch() {
    // A wheel reports lines: one notch up is 1.0, and it goes back through
    // the library, the way a wheel up does everywhere else.
    let mut carried = 0.0;
    assert_eq!(wheel_steps(&mut carried, 1.0), -1);
    assert_eq!(wheel_steps(&mut carried, -1.0), 1);
    assert_eq!(carried, 0.0);

    // A touchpad's fractions of a notch add up instead of being discarded.
    let mut carried = 0.0;
    assert_eq!(wheel_steps(&mut carried, 0.4), 0);
    assert_eq!(wheel_steps(&mut carried, 0.4), 0);
    assert_eq!(wheel_steps(&mut carried, 0.4), -1);
    assert!(
        carried > 0.0 && carried < WHEEL_STEP,
        "the leftover should be kept: {carried}"
    );

    // However hard the wheel is spun, one frame cannot cross more than a few
    // cases, and nothing is left banked up to keep the row moving after it.
    let mut carried = 0.0;
    assert_eq!(wheel_steps(&mut carried, 500.0), -WHEEL_MAX_STEPS);
    assert_eq!(carried, 0.0);

    // Nonsense from a driver is ignored rather than panicking on the cast.
    let mut carried = 0.0;
    assert_eq!(wheel_steps(&mut carried, f32::NAN), 0);
    assert_eq!(wheel_steps(&mut carried, f32::INFINITY), 0);
    assert_eq!(carried, 0.0);
}

#[test]
fn a_notch_is_a_case_in_either_unit_the_wheel_reports() {
    // A notch is not 1.0 in either unit everywhere: a browser reports the DOM event itself,
    // where a notch is 100 pixels in Chrome and 3 lines in Firefox, and macOS a tenth of a
    // line. Taken for whole notches, as they once were, a Chrome notch asked for three cases
    // at once and `WHEEL_MAX_STEPS` allowed all three. Whatever a notch is worth in the unit
    // that arrived — the constants say — this turns it into exactly one case.
    let mut carried = 0.0;
    let notch = wheel_notches(MouseScrollUnit::Pixel, WHEEL_PIXELS_PER_NOTCH);
    assert_eq!(notch, 1.0);
    assert_eq!(wheel_steps(&mut carried, notch), -1);
    assert_eq!(carried, 0.0);

    // A touchpad reports fractions of a notch in pixels, and they add up the way the
    // desktop's do rather than being thrown away one at a time.
    let mut carried = 0.0;
    let quarter = WHEEL_PIXELS_PER_NOTCH / 4.0;
    for _ in 0..3 {
        assert_eq!(
            wheel_steps(&mut carried, wheel_notches(MouseScrollUnit::Pixel, quarter)),
            0
        );
    }
    assert_eq!(
        wheel_steps(&mut carried, wheel_notches(MouseScrollUnit::Pixel, quarter)),
        -1
    );

    // A line is a whole notch on a desktop wheel, a third of one in a browser and a tenth of
    // one on macOS, which is what the constant is for: however many lines a notch is worth
    // here, this is one case.
    let mut carried = 0.0;
    let lines = WHEEL_LINES_PER_NOTCH;
    assert_eq!(
        wheel_steps(&mut carried, wheel_notches(MouseScrollUnit::Line, lines)),
        -1
    );
    assert_eq!(carried, 0.0);
}

// -------------------------------- the detail view --------------------------------

/// The move starts fast and eases into place, and does the same in both directions.
#[test]
fn the_move_starts_fast_and_eases_into_place() {
    // The curve where it is measured from: nothing at one end, everything at the other, and
    // clamped, so a long frame cannot overshoot either.
    assert_eq!(ease(0.0), 0.0);
    assert_eq!(ease(1.0), 1.0);
    assert_eq!(ease(-1.0), 0.0);
    assert_eq!(ease(2.0), 1.0);

    // A quarter of the way through the time, nearly half the ground is covered. That is what
    // "starts fast" means, and it is the opposite of the smoothstep this used to be.
    assert!(
        (ease(0.25) - 0.4375).abs() < 1e-6,
        "a quarter in should be nearly half way, and is {}",
        ease(0.25)
    );

    // The tenths: the first covers the most ground, the last almost none.
    let first = ease(0.1) - ease(0.0);
    let middle = ease(0.55) - ease(0.45);
    let last = ease(1.0) - ease(0.9);
    assert!(
        first > middle,
        "the move should start fast: {first} against {middle} through the middle"
    );
    assert!(
        last < middle / 3.0,
        "and settle into place: the last tenth is {last}, the middle one {middle}"
    );

    // Both journeys, not only the opening one. Ten per cent of the way through the time the case
    // has covered far more than ten per cent of the ground, whichever way it is going — which is
    // the whole reason the curve is turned the other way up while the view is shutting.
    let opening = DetailView {
        phase: DetailPhase::Opening(0.1),
        ..default()
    };
    let closing = DetailView {
        phase: DetailPhase::Closing(0.9),
        ..default()
    };
    assert!(
        opening.along() > 0.1,
        "opening should be ahead of the clock: {}",
        opening.along()
    );
    assert!(
        closing.along() < 0.1,
        "and closing should be nearly home: {}",
        closing.along()
    );

    // Settled at either end, exactly.
    assert_eq!(
        DetailView {
            phase: DetailPhase::Open,
            ..default()
        }
        .along(),
        1.0
    );
    assert_eq!(DetailView::default().along(), 0.0);
}

/// The case fills the left half of the frame and no more, at any window shape.
#[test]
fn the_brought_forward_case_keeps_to_the_left_half() {
    for aspect in [16.0 / 9.0, 16.0 / 10.0, 4.0 / 3.0, 1.0, 0.8] {
        let (translation, rotation, scale) = detail_pose(aspect, GAMECUBE_CASE);

        // Straight on, less the little turn that shows the spine.
        assert_eq!(rotation, Quat::from_rotation_y(DETAIL_YAW));

        // Brought forward of the row, and standing on the same floor line: only X and
        // Z have moved, so the case's reflection still meets its own foot.
        let depth = CAMERA_Z - translation.z;
        let foot = translation.y - 0.5 * scale.y * CASE_H;
        assert!(
            (foot - (FLOOR_Y + 0.015)).abs() < 1e-4,
            "the case's foot is at {foot} at aspect {aspect}"
        );
        assert!(depth > 0.0, "the case must stand in front of the camera");

        // Its width against the frame's: centred on the middle of the left half, and
        // neither crossing the middle nor reaching the left edge.
        let visible_height = 2.0 * depth * (CAMERA_FOV * 0.5).tan();
        let visible_width = visible_height * aspect;
        let half = 0.5 * scale.x * CASE_W / visible_width;
        let centre = translation.x / visible_width + 0.5;
        assert!(
            centre - half > DETAIL_EDGE - 1e-3,
            "at aspect {aspect} the case reaches the frame's edge: {}",
            centre - half
        );
        assert!(
            centre + half < 0.5,
            "at aspect {aspect} the case crosses the middle: {}",
            centre + half
        );
        assert!(
            (centre - DETAIL_CENTRE).abs() < 1e-4,
            "the case should sit on the middle of the left half, at {centre}"
        );
    }
}

/// A click lands on the case in front, whatever else covers the same point.
#[test]
fn a_click_picks_the_frontmost_case_under_it() {
    let behind = CaseOnScreen {
        index: 3,
        centre: Vec2::new(100.0, 200.0),
        half: Vec2::new(60.0, 90.0),
        depth: 8.0,
    };
    let front = CaseOnScreen {
        index: 4,
        centre: Vec2::new(150.0, 210.0),
        half: Vec2::new(60.0, 90.0),
        depth: 5.0,
    };

    // Where they overlap, the nearer one is what a ray would hit.
    assert_eq!(
        case_at_cursor(Vec2::new(120.0, 205.0), &[behind, front]),
        Some(4)
    );
    // Only the far one covers this point.
    assert_eq!(
        case_at_cursor(Vec2::new(60.0, 150.0), &[behind, front]),
        Some(3)
    );
    // And off both, the background: a click there belongs to nothing.
    assert_eq!(
        case_at_cursor(Vec2::new(600.0, 500.0), &[behind, front]),
        None
    );
    assert_eq!(case_at_cursor(Vec2::new(0.0, 0.0), &[]), None);
}

/// A press and a release in the same place is a click; anywhere else is a drag.
#[test]
fn a_click_is_a_release_where_the_press_was() {
    let at = Vec2::new(400.0, 300.0);

    assert!(released_in_place(Some(at), Some(at)));
    // A hand shakes while it clicks and the pointer jitters on the way down: a few
    // pixels is still a click.
    assert!(released_in_place(
        Some(at),
        Some(at + Vec2::new(CLICK_SLOP * 0.5, -CLICK_SLOP * 0.5))
    ));

    // Beyond that it is a drag, which turns the case it started on and opens nothing.
    assert!(!released_in_place(
        Some(at),
        Some(at + Vec2::new(CLICK_SLOP * 2.0, 0.0))
    ));

    // A release with no press behind it, or a press with no release yet, is neither.
    assert!(!released_in_place(None, Some(at)));
    assert!(!released_in_place(Some(at), None));
}

/// A step through the library knows which game leaves, and which way the two travel.
#[test]
fn stepping_through_the_library_knows_which_game_leaves() {
    // Standing still is not a step, and starts no swipe.
    assert_eq!(slide_step(3, 3), None);

    // Forwards leaves the game that was shown, travelling forwards; back is the same
    // the other way.
    assert_eq!(slide_step(3, 4), Some((3, 1.0)));
    assert_eq!(slide_step(4, 3), Some((4, -1.0)));

    // A longer jump still travels one way rather than teleporting: the game leaving is
    // the one that was on screen, not one of the games in between.
    assert_eq!(slide_step(2, 9), Some((2, 1.0)));
    assert_eq!(slide_step(9, 0), Some((9, -1.0)));
}

/// The phone's way into the debug overlay: three quick taps, and a drag is not a tap.
#[test]
fn three_quick_taps_open_the_debug_overlay_and_a_drag_does_not() {
    // A finger down and up in a moment without travelling is a tap.
    assert!(is_tap(0.08, 2.0));
    assert!(is_tap(TAP_SECONDS, TAP_MOVE));

    // Held down is a press, and moved is a drag — which is how the case is turned, so
    // counting finger-downs alone would open the overlay after three quick turns of one.
    assert!(!is_tap(TAP_SECONDS + 0.01, 0.0));
    assert!(!is_tap(0.08, TAP_MOVE + 1.0));

    // Three taps in a row, each within the window of the one before it.
    let mut counted = 0;
    let mut last = None;
    for at in [1.0, 1.2, 1.35] {
        counted = tap_run(counted, last, at);
        last = Some(at);
    }
    assert_eq!(counted, DEBUG_TAPS);

    // A pause starts the count again at one, so three taps spread across a minute are not
    // the gesture, and the first tap of all is one rather than nothing.
    assert_eq!(tap_run(2, Some(1.0), 1.0 + TAP_WINDOW + 0.01), 1);
    assert_eq!(tap_run(0, None, 5.0), 1);
}

/// A throw keeps the case turning the way it was thrown, and it settles.
///
/// Inertia is only in the detail view — `rotate_selected_case` decides that — but the rule it
/// follows is here: a hand that lets go at speed leaves that speed behind, and a hand that
/// stops still before letting go leaves nothing.
#[test]
fn the_case_coasts_to_a_stop_after_the_hand_lets_go() {
    let dt = 1.0 / 60.0;
    let mut cover = CoverRotation::default();

    // A fifth of a second of a fast drag, which is what a throw is.
    for _ in 0..12 {
        let before = (cover.yaw, cover.pitch);
        cover.drag_by(Vec2::new(10.0, 0.0));
        cover.note_spin(before, dt);
    }
    let thrown = (cover.yaw, cover.yaw_rate);
    assert!(
        thrown.1 > 0.0,
        "a fast drag should leave a speed, left {}",
        thrown.1
    );

    // Let go: it carries on the way it was going, and comes to rest.
    let mut frames = 0;
    while cover.yaw_rate != 0.0 && frames < 60 * 30 {
        cover.coast(dt);
        frames += 1;
    }
    assert!(
        cover.yaw > thrown.0,
        "it should turn past where the hand left it: {} then {}",
        thrown.0,
        cover.yaw
    );
    assert!(
        frames < 60 * 5,
        "and settle within a few seconds, took {frames} frames"
    );

    // The same drag, but the hand stops still for half a second before letting go: nothing
    // to throw.
    let mut cover = CoverRotation::default();
    for _ in 0..12 {
        let before = (cover.yaw, cover.pitch);
        cover.drag_by(Vec2::new(10.0, 0.0));
        cover.note_spin(before, dt);
    }
    for _ in 0..30 {
        let before = (cover.yaw, cover.pitch);
        cover.drag_by(Vec2::ZERO);
        cover.note_spin(before, dt);
    }
    assert!(
        cover.yaw_rate < thrown.1 / 10.0,
        "a held-still hand should leave almost nothing: {} against {}",
        cover.yaw_rate,
        thrown.1
    );
}

/// The right stick is a hand on the case too, and leaves the speed it was turning at behind.
///
/// A stick says how fast to turn where a drag says how far, so it is not the same throw — but
/// it is the same machine, which is the point: what the stick banks is what `coast` spends once
/// it springs back, and `rotate_selected_case` decides where that is paid out.
#[test]
fn the_stick_leaves_the_speed_it_was_turning_at_behind() {
    let dt = 1.0 / 60.0;
    let mut cover = CoverRotation::default();

    // A fifth of a second of the stick pushed right, which is what a flick is by the time the
    // hand has come off it. `stick_turn` is what the pad hands over, deadzone and all.
    for _ in 0..12 {
        let (yaw, pitch) = stick_turn(1.0, 0.0, dt);
        assert!(
            cover.stick_by(yaw, pitch, dt),
            "a full push is a hand on it"
        );
    }
    let left_at = (cover.yaw, cover.yaw_rate);
    assert!(
        (left_at.1 - STICK_RATE).abs() < STICK_RATE * 0.05,
        "a pushed stick should bank the speed it turns at: banked {} for a stick asking {STICK_RATE}",
        left_at.1
    );

    // Centred is the let-go: a stick inside its deadzone is not a hand on it, nothing is
    // applied, and what was banked carries the case on by itself.
    let (yaw, pitch) = stick_turn(0.2, 0.0, dt);
    assert!(
        !cover.stick_by(yaw, pitch, dt),
        "a stick inside its deadzone is not a hand on it"
    );
    let mut frames = 0;
    while cover.yaw_rate != 0.0 && frames < 60 * 30 {
        cover.coast(dt);
        frames += 1;
    }
    assert!(
        cover.yaw > left_at.0,
        "it should turn past where the stick left it: {} then {}",
        left_at.0,
        cover.yaw
    );
    assert!(
        frames < 60 * 5,
        "and settle within a few seconds, took {frames} frames"
    );
}

/// A stick held against a case's own back banks nothing, so putting it back to centre drops the
/// case where it is rather than flinging it — and pushing it is a hand on the case like any
/// other, which stops a trip back to upright.
#[test]
fn a_pinned_stick_throws_nothing_and_stops_the_trip_home() {
    let dt = 1.0 / 60.0;
    let mut cover = CoverRotation::default();
    cover.homing = true;

    // Two seconds against the half-turn limit: past the point where the case has nowhere left
    // to go, which is where a pinned drag stops banking speed too.
    for _ in 0..120 {
        let (yaw, pitch) = stick_turn(1.0, 0.0, dt);
        cover.stick_by(yaw, pitch, dt);
    }
    assert_eq!(
        cover.yaw, PI,
        "a held stick should turn the case to its limit"
    );
    assert!(
        cover.yaw_rate.abs() < SPIN_STOP_RATE,
        "a stick against the limit should bank almost nothing, banked {}",
        cover.yaw_rate
    );
    assert!(!cover.homing, "the stick should have stopped the trip home");
}

/// A stick still pushed holds the case off its coast, and the row never coasts at all.
///
/// The stick turns the case itself on every frame it is held, so coasting under one would turn
/// the case faster than the stick asks for; what it has banked belongs to the frame it springs
/// back. The row drops a throw instead of keeping it, whichever hand made it.
#[test]
fn a_stick_still_pushed_holds_the_case_off_its_coast() {
    let dt = 1.0 / 60.0;

    // Details up, nothing held: the case carries on at the speed it was given.
    let mut cover = CoverRotation {
        yaw_rate: 2.0,
        ..default()
    };
    cover.let_go(dt, true);
    assert!(
        cover.yaw > 0.0,
        "a released case should coast, moved to {}",
        cover.yaw
    );

    // Details up, stick still pushed: nothing happens, and the speed waits for the release.
    let mut cover = CoverRotation {
        yaw_rate: 2.0,
        stick: true,
        ..default()
    };
    cover.let_go(dt, true);
    assert_eq!(cover.yaw, 0.0, "a pushed stick should not also coast");
    assert_eq!(cover.yaw_rate, 2.0, "and what it banked should be kept");

    // The row: no coast with or without a stick, and the speed is dropped rather than banked.
    let mut cover = CoverRotation {
        yaw_rate: 2.0,
        ..default()
    };
    cover.let_go(dt, false);
    assert_eq!(cover.yaw, 0.0, "the row should not coast");
    assert_eq!(cover.yaw_rate, 0.0, "and should not keep the speed");
}

/// A selection change turns the case back to upright over a few frames, rather than snapping.
#[test]
fn the_cover_comes_home_over_a_few_frames_rather_than_in_one() {
    let dt = 1.0 / 60.0;
    let mut cover = CoverRotation::default();
    cover.yaw = 1.0;
    cover.pitch = 0.4;
    cover.homing = true;

    // One frame is a step, not a jump: most of the way is still to come.
    cover.home(dt);
    assert!(
        cover.yaw < 1.0 && cover.yaw > 0.5,
        "one frame should move it partway, moved to {}",
        cover.yaw
    );

    let mut frames = 1;
    while cover.homing && frames < 600 {
        cover.home(dt);
        frames += 1;
    }
    assert_eq!(cover.yaw, 0.0);
    assert_eq!(cover.pitch, 0.0);
    assert!(frames < 60, "and arrive inside a second, took {frames}");
}

/// The Space cap is drawn half again as tall as the letters, and only on the keyboard.
#[test]
fn the_space_cap_is_drawn_taller_than_the_letters() {
    // Play wears Space on the keyboard, so it is the tall one; the letters beside it are
    // the square the set is cut at.
    assert_eq!(
        prompt_size(InputDevice::Keyboard, 0),
        Vec2::splat(PROMPT_SIZE * PROMPT_TALL_SCALE)
    );
    for action in 1..KEYS.len() {
        assert_eq!(
            prompt_size(InputDevice::Keyboard, action),
            Vec2::splat(PROMPT_SIZE)
        );
    }

    // No pad has a space bar on it: every button is the same square, including the
    // bottom one the detail view uses.
    for device in [
        InputDevice::Xbox,
        InputDevice::PlayStation4,
        InputDevice::PlayStation5,
        InputDevice::Switch,
    ] {
        for action in 0..KEYS.len() {
            assert_eq!(prompt_size(device, action), Vec2::splat(PROMPT_SIZE));
        }
    }
}
/// The swap's fade, and the panel's writing on the same number.
///
/// The case's sleeve and the words that belong to it have to come up together — one
/// number, [`arriving_fade`], and the panel's ink is that number times the view's own
/// fade. The panel's *glass* is not in this: it is the view's, and stays put while a
/// swipe goes on behind it.
#[test]
fn the_arriving_game_fades_up_and_its_words_with_it() {
    let mut detail = DetailView::default();

    // Shut, and nothing arriving: the swap's factor is 1 — the row's own fade is a
    // different matter — and the panel's ink is the view's fade, which is nothing.
    assert_eq!(arriving_fade(&detail), 1.0);
    assert_eq!(panel_ink(&detail), 0.0);

    // Open and settled: everything showing.
    detail.phase = DetailPhase::Open;
    assert_eq!(arriving_fade(&detail), 1.0);
    assert_eq!(panel_ink(&detail), 1.0);

    // A swap starts the arriving game at nothing, sleeve and words alike.
    detail.slide = DetailSlide {
        leaving: Some(3),
        way: 1.0,
        done: 0.0,
    };
    assert_eq!(arriving_fade(&detail), 0.0);
    assert_eq!(panel_ink(&detail), 0.0);

    // And brings them up together, all the way in: the panel's ink is never ahead of the
    // case it is describing, which is what it was, arriving at full strength over an
    // invisible sleeve.
    for done in [0.2, 0.5, 0.8] {
        detail.slide.done = done;
        assert_eq!(panel_ink(&detail), arriving_fade(&detail));
    }
    detail.slide.done = 1.0;
    assert_eq!(arriving_fade(&detail), 1.0);
    assert_eq!(panel_ink(&detail), 1.0);
}

/// The prompt mip chain: half the size at a time to 1 px, averaged in premultiplied
/// linear light.
///
/// The premultiplication is the part worth a test. A keycap is drawn on transparent
/// *black*, so an average that treated colour and coverage separately would drag a grey
/// rim out of every white edge — which is exactly what a naive halving does.
#[test]
fn prompt_mipmaps_halve_and_keep_their_colour() {
    // A 2x2 picture: two texels of white at full coverage, two of nothing. Its one mip
    // level is the four of them averaged, so half covered and still white.
    let mut image = Image::new(
        Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![
            255, 255, 255, 255, // white
            0, 0, 0, 0, // transparent black
            255, 255, 255, 255, // white
            0, 0, 0, 0, // transparent black
        ],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );

    add_mip_chain(&mut image);

    // Two levels — the picture and its 1x1 — and the data is both of them.
    assert_eq!(image.texture_descriptor.mip_level_count, 2);
    assert_eq!(image.data.len(), 5 * 4);

    // Averaged unpremultiplied this texel would be mid grey at 128 alpha.
    assert_eq!(&image.data[16..19], &[255, 255, 255]);
    assert_eq!(image.data[19], 128);
}

/// Cutting a picture down to the size it is drawn keeps its colour and its coverage.
///
/// This is the step that makes a prompt sharp — see `downscale_to` — and every way it can go
/// wrong is quiet. An unnormalised kernel ripples a flat field, one applied to sRGB-encoded
/// numbers shifts the hue, and one that averaged alpha with colour pulls a grey rim round a
/// white keycap on a transparent ground. A prompt is 128 px of keycap art cut to 36, so all
/// three would show on every button in the row.
#[test]
fn cutting_a_picture_down_keeps_its_colour_and_its_coverage() {
    let square = |size: u32, data: Vec<u8>| {
        Image::new(
            Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        )
    };

    // A flat field of one colour, 8 → 3: the same colour out of every texel. The ratio is
    // deliberately not a whole one — it is 2.67, nearer the 3.6 the prompts are cut at than
    // a halving is — because a kernel with the wrong weights is exact at 2:1 and wrong here.
    let mut flat = square(8, [255, 0, 0, 255].repeat(64));
    downscale_to(&mut flat, 3);
    assert_eq!(flat.texture_descriptor.size.width, 3);
    assert_eq!(flat.texture_descriptor.mip_level_count, 1);
    assert_eq!(flat.data.len(), 3 * 3 * 4);
    for texel in flat.data.as_chunks::<4>().0 {
        assert_eq!(texel, &[255, 0, 0, 255]);
    }

    // Half covered, cut to one texel: white at half alpha — the ink's own colour, not a grey
    // made of that ink and the transparent black it was premultiplied against.
    let mut pair = square(
        2,
        vec![
            255, 255, 255, 255, // white
            0, 0, 0, 0, // transparent black
            255, 255, 255, 255, // white
            0, 0, 0, 0, // transparent black
        ],
    );
    downscale_to(&mut pair, 1);
    assert_eq!(&pair.data[0..3], &[255, 255, 255]);
    assert_eq!(pair.data[3], 128);

    // Already at the size asked for, asked to go *up*, or not a picture this cuts at all:
    // nothing is touched. A rewrite here would be a `Modified` event and a re-upload.
    let mut same = square(4, [10, 20, 30, 255].repeat(16));
    let before = same.data.clone();
    downscale_to(&mut same, 4);
    assert_eq!(same.data, before);
    downscale_to(&mut same, 9);
    assert_eq!(same.data, before);
    let mut float = Image::new(
        Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0u8; 2 * 2 * 16],
        TextureFormat::Rgba32Float,
        RenderAssetUsages::default(),
    );
    downscale_to(&mut float, 1);
    assert_eq!(float.texture_descriptor.size.width, 2);
}

/// The chain runs all the way down rather than stopping when the picture gets small, and
/// the sRGB conversion it works in is a round trip.
#[test]
fn prompt_mipmaps_reach_one_pixel_and_round_trip_their_gamma() {
    let mut image = Image::new(
        Extent3d {
            width: 64,
            height: 64,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![255u8; 64 * 64 * 4],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );

    add_mip_chain(&mut image);

    // 64, 32, 16, 8, 4, 2, 1.
    assert_eq!(image.texture_descriptor.mip_level_count, 7);
    let expected: usize = (64 * 64 + 32 * 32 + 16 * 16 + 8 * 8 + 4 * 4 + 2 * 2 + 1) * 4;
    assert_eq!(image.data.len(), expected);

    // An opaque white picture stays opaque white at every level.
    for texel in image.data.chunks(4) {
        assert_eq!(texel, &[255, 255, 255, 255]);
    }

    for value in 0..=u8::MAX {
        let round_trip = to_srgb(to_linear(value));
        assert!(
            round_trip.abs_diff(value) <= 1,
            "{value} came back as {round_trip}"
        );
    }
}

/// The idle sway stays inside its amplitudes, moves smoothly, and is nothing at its own zero.
#[test]
fn the_idle_sway_is_small_smooth_and_slow() {
    // Nothing at phase zero, so the case arrives at its pose and leaves it without a jolt.
    let (yaw, pitch) = idle_sway(0.0);
    assert!(yaw.abs() < 1e-6 && pitch.abs() < 1e-6);

    // Up and down is the bigger of the two. And the two rates are not multiples of one
    // another, nor near, so the pair does not come round together on any short beat: that is
    // the whole of the randomness here.
    let ratio = IDLE_PITCH_RATE / IDLE_YAW_RATE;
    assert!(
        (ratio - ratio.round()).abs() > 0.1 && (ratio - 0.5).abs() > 0.1,
        "the rates should not be a multiple of one another, and are {ratio}"
    );

    // A minute of it, sampled every 10 ms: the amplitudes are reached, and no step between two
    // samples can be a jump. A sine this slow cannot move by more than its own amplitude times
    // its own rate over that step, which is what the bound is.
    let step = 0.01;
    let (mut worst_yaw, mut worst_pitch) = (0.0f32, 0.0f32);
    let mut previous = idle_sway(0.0);
    for sample in 1..=6000 {
        let (yaw, pitch) = idle_sway(sample as f32 * step);
        assert!(
            (yaw - previous.0).abs() <= IDLE_YAW * IDLE_YAW_RATE * step * 1.01,
            "the turn jumped by {} in {step} s",
            yaw - previous.0
        );
        assert!(
            (pitch - previous.1).abs() <= IDLE_PITCH * IDLE_PITCH_RATE * step * 1.01,
            "the lean jumped by {} in {step} s",
            pitch - previous.1
        );
        worst_yaw = worst_yaw.max(yaw.abs());
        worst_pitch = worst_pitch.max(pitch.abs());
        previous = (yaw, pitch);
    }
    // Measured from the sway itself rather than from the two constants: the lean the case
    // actually takes should be the bigger of the two, which is what was asked for.
    assert!(
        worst_pitch > worst_yaw,
        "the lean should be the bigger of the two: {worst_pitch} against {worst_yaw}"
    );
    assert!(
        (worst_yaw - IDLE_YAW).abs() < 1e-3,
        "the turn should reach its own amplitude: {worst_yaw} against {IDLE_YAW}"
    );
    assert!(
        (worst_pitch - IDLE_PITCH).abs() < 1e-3,
        "the lean should reach its own amplitude: {worst_pitch} against {IDLE_PITCH}"
    );
}

/// The move forward is even *on screen*: half of it is half of the change in size.
#[test]
fn the_case_grows_at_an_even_rate_on_screen() {
    let spec = CONSOLES[0].case;
    // Where the row has the selected case, and where its details put it: position and size.
    let (row_position, _, row_scale) = case_layout(0.0);
    let (detail_position, _, detail_scale) = detail_pose(16.0 / 9.0, spec);
    let from = (row_position, row_scale);
    let to = (detail_position, detail_scale);

    // How big the case is on screen: its size over its distance from the camera. The field of
    // view and the case's own height are constant across the move, so they drop out.
    let on_screen = |(position, scale): (Vec3, Vec3)| scale.x / (CAMERA_Z - position.z);

    let start = on_screen(from);
    let end = on_screen(to);
    assert!(
        end > start,
        "the case should be bigger on screen with its details open"
    );

    // Half of the move is half of the growth...
    let half = on_screen(blend_detail_pose(from, to, 0.5));
    let (first, second) = (half - start, end - half);
    assert!(
        (first - second).abs() < 1e-4 * (first + second),
        "half the move should be half the growth: {first} then {second}"
    );

    // ...which is not what a line between the two ends does through the world, and is the whole
    // reason this is interpolated the way it is: a world-space lerp leaves most of the visible
    // work in its second half, so the case hangs and then rushes.
    let plain = on_screen((from.0.lerp(to.0, 0.5), from.1.lerp(to.1, 0.5)));
    let (plain_first, plain_second) = (plain - start, end - plain);
    assert!(
        plain_second > 2.0 * plain_first,
        "a world-space line should show the problem this fixes: {plain_first} then {plain_second}"
    );

    // Both ends are left exactly where they were, so neither pose moves.
    let (at_start, start_scale) = blend_detail_pose(from, to, 0.0);
    let (at_end, end_scale) = blend_detail_pose(from, to, 1.0);
    assert!(at_start.abs_diff_eq(from.0, 1e-4) && start_scale.abs_diff_eq(from.1, 1e-4));
    assert!(at_end.abs_diff_eq(to.0, 1e-4) && end_scale.abs_diff_eq(to.1, 1e-4));
}

/// The details wait for the row to bring the clicked case into the middle.
#[test]
fn the_details_wait_for_the_row_to_arrive() {
    let middle = Vec3::new(0.0, 0.0, -1.0);
    assert!(arrived(middle, middle), "a case in its place has arrived");

    // Within the threshold, whichever way the case is out.
    for offset in [
        Vec3::X * DETAIL_ARRIVE_METRES,
        Vec3::Y * DETAIL_ARRIVE_METRES,
        Vec3::Z * -DETAIL_ARRIVE_METRES,
    ] {
        assert!(
            arrived(middle + offset, middle),
            "a case {offset} from its place has arrived"
        );
    }

    // And one still on its way has not: half a metre out, and one arc step out.
    assert!(!arrived(middle + Vec3::X * 0.5, middle));
    assert!(!arrived(middle + Vec3::X * ARC_RADIUS * ARC_STEP, middle));

    // A case a quarter of its own width out has not arrived either, which is the threshold's
    // real job: it is far inside a case's width, so a case that has visibly not arrived cannot
    // be taken for one that has.
    assert!(!arrived(middle + Vec3::X * (0.25 * CASE_W), middle));
}

/// The view opens, and shuts again by running the same animation backwards.
#[test]
fn the_detail_view_opens_and_shuts() {
    let mut detail = DetailView::default();
    assert_eq!(detail.progress(), 0.0);
    assert!(!detail.is_open() && !detail.moving());

    detail.open();
    assert!(detail.moving() && detail.is_open());
    assert_eq!(detail.progress(), 0.0, "it starts where it was");

    for _ in 0..600 {
        detail.advance(1.0 / 600.0);
    }
    assert_eq!(detail.phase, DetailPhase::Open);
    assert_eq!(detail.progress(), 1.0);
    assert!(!detail.moving());

    // Shutting runs the same animation backwards, so the case unwinds rather than
    // jumping back to where it stood.
    detail.close();
    assert!(detail.moving());
    detail.advance(DETAIL_SECONDS * 0.5);
    let half = detail.progress();
    assert!(half > 0.0 && half < 1.0, "halfway out gave {half}");

    // A click while it is on its way out turns it round again, from where it got to,
    // rather than starting the whole move over.
    detail.open();
    assert!(detail.is_open());
    assert!((detail.progress() - half).abs() < 1e-5);

    for _ in 0..600 {
        detail.advance(1.0 / 600.0);
    }
    assert_eq!(detail.phase, DetailPhase::Open);
}

/// The F4 overlay starts where the app ships: its numbers are `theme`'s own, so a knob
/// left alone leaves the case exactly where the pose puts it.
#[test]
fn the_detail_overlay_starts_at_the_shipped_pose() {
    let spec = CONSOLES[0].case;
    let tuning = Tuning::default();

    for (name, mine, shipped) in [
        ("centre", tuning.detail_centre, DETAIL_CENTRE),
        ("lift", tuning.detail_lift, DETAIL_LIFT),
        ("distance", tuning.detail_distance, DETAIL_DISTANCE),
        ("height", tuning.detail_height, DETAIL_HEIGHT),
        ("scale", tuning.detail_scale, DETAIL_SCALE),
        ("yaw", tuning.detail_yaw, DETAIL_YAW),
        ("edge", tuning.detail_edge, DETAIL_EDGE),
    ] {
        assert!(
            (mine - shipped).abs() < 1e-9,
            "the popup's {name} starts at {mine}, and theme ships {shipped}"
        );
    }

    for aspect in [16.0 / 9.0, 4.0 / 3.0, 0.5] {
        let (shipped, shipped_rotation, shipped_scale) = detail_pose(aspect, spec);
        let (tuned, tuned_rotation, tuned_scale) = detail_pose_in(aspect, spec, &tuning);
        assert!(
            shipped.abs_diff_eq(tuned, 1e-6) && shipped_scale.abs_diff_eq(tuned_scale, 1e-6),
            "at aspect {aspect} the defaults moved the case: {shipped:?} vs {tuned:?}"
        );
        assert!(shipped_rotation.abs_diff_eq(tuned_rotation, 1e-6));
        // A swipe is measured against the same frame the pose is, at the same distance.
        assert!(
            (detail_visible_width(aspect) - detail_visible_width_in(aspect, &tuning)).abs() < 1e-6,
            "the frame at aspect {aspect} disagrees with the pose's own"
        );
    }
}

/// Opening the F4 overlay brings the case forward with it, and the row's own popups do not.
#[test]
fn the_detail_overlay_brings_the_case_forward() {
    let mut popups = Popups::default();
    let mut detail = DetailView::default();
    assert!(
        !overlay_opens_the_view(&popups, &detail),
        "nothing open, so nothing to do"
    );

    popups.open = Some(Popup::Layout);
    assert!(
        !overlay_opens_the_view(&popups, &detail),
        "the row's knobs are not the case's"
    );
    popups.open = Some(Popup::Detail);
    assert!(overlay_opens_the_view(&popups, &detail));

    detail.open();
    assert!(
        !overlay_opens_the_view(&popups, &detail),
        "it is forward already"
    );
}

/// The overlay's knobs move the brought-forward case, and move it the way their names say.
#[test]
fn the_detail_overlay_moves_the_case() {
    let spec = CONSOLES[0].case;
    let wide = 16.0 / 9.0;
    let shipped = detail_pose(wide, spec);
    // One knob, one step, and the pose that comes out of it.
    let nudged = |aspect: f32, row: usize| {
        let mut tuning = Tuning::default();
        tuning.nudge(Popup::Detail, row, 1.0);
        detail_pose_in(aspect, spec, &tuning)
    };

    // Across the frame.
    assert!(
        nudged(wide, 0).0.x > shipped.0.x,
        "centre should move it right"
    );

    // Up off the floor line, and nothing else about it changes.
    let raised = nudged(wide, 1);
    assert!(raised.0.y > shipped.0.y, "lift should raise it");
    assert!(
        (raised.0.x - shipped.0.x).abs() < 1e-6 && (raised.0.z - shipped.0.z).abs() < 1e-6,
        "and should move it in no other direction"
    );

    // Back from the camera — and bigger in metres, because the pose keeps the same share
    // of the frame however far away it stands. That is what makes the two knobs
    // independent: distance moves the case without changing how much of the frame it
    // fills.
    let back = nudged(wide, 2);
    assert!(back.0.z < shipped.0.z, "distance should move it back");
    assert!(
        back.2.x > shipped.2.x,
        "and the pose grows to keep its share"
    );

    // Bigger, two ways. Height asks for more of the frame — taken in a frame wide enough
    // that the height is what limits the case — and scale multiplies what was asked for.
    assert!(
        nudged(4.0, 3).2.x > detail_pose(4.0, spec).2.x,
        "height should make it bigger"
    );
    // Measured against the pose at 1.0 rather than at what ships, so re-tuning the shipped
    // scale cannot quietly turn this into a no-op.
    let whole = Tuning {
        detail_scale: 1.0,
        ..Tuning::default()
    };
    let doubled = Tuning {
        detail_scale: 2.0,
        ..Tuning::default()
    };
    assert!(
        (detail_pose_in(wide, spec, &doubled).2.x - detail_pose_in(wide, spec, &whole).2.x * 2.0)
            .abs()
            < 1e-4,
        "scale is the knob that multiplies the pose's own size"
    );

    // Turned.
    assert!(
        !nudged(wide, 5).1.abs_diff_eq(shipped.1, 1e-6),
        "yaw should turn it"
    );

    // And edge is the clamp the left margin puts on it: in a frame narrow enough for that
    // to be what limits the case, less margin leaves room for a bigger one.
    let narrow = 0.5;
    let mut roomier = Tuning::default();
    roomier.nudge(Popup::Detail, 6, -1.0);
    assert!(roomier.detail_edge < DETAIL_EDGE, "less of a margin");
    assert!(
        detail_pose_in(narrow, spec, &roomier).2.x > detail_pose(narrow, spec).2.x,
        "a smaller margin should leave room for a bigger case"
    );
}

/// Every row the arrows can walk moves a number, and there are as many rows as the pose has
/// numbers: a row that moved nothing would be a knob that looks broken.
#[test]
fn every_detail_overlay_row_moves_a_number() {
    let rows = Tuning::default().rows(Popup::Detail).len();
    assert_eq!(rows, 7, "the pose has seven numbers, and each is a row");

    for row in 0..rows {
        let mut tuning = Tuning::default();
        tuning.nudge(Popup::Detail, row, 1.0);
        assert_ne!(
            tuning.rust_snippet(),
            Tuning::default().rust_snippet(),
            "row {row} moved nothing"
        );
    }
}

/// Lifting the case takes its reflection with it, and the two part by twice the lift: the
/// reflection is the pose mirrored in the floor, which is what something held above a
/// mirror looks like.
#[test]
fn a_lifted_case_and_its_reflection_part_by_twice_the_lift() {
    let spec = CONSOLES[0].case;
    let aspect = 16.0 / 9.0;
    let mut tuning = Tuning::default();
    tuning.nudge(Popup::Detail, 1, 4.0); // four steps up
    assert!(tuning.detail_lift > 0.0, "the knob should have lifted it");

    let (shipped, rotation, scale) = detail_pose(aspect, spec);
    let (raised, _, _) = detail_pose_in(aspect, spec, &tuning);
    let (shipped_mirror, _, _) = reflect_in_floor((shipped, rotation, scale), FLOOR_Y);
    let (raised_mirror, _, _) = reflect_in_floor((raised, rotation, scale), FLOOR_Y);

    // The case rises by the lift, and its image falls by it...
    let lift = tuning.detail_lift;
    assert!(
        (raised.y - shipped.y - lift).abs() < 1e-4,
        "the case rose by {}, not {lift}",
        raised.y - shipped.y
    );
    assert!((shipped_mirror.y - raised_mirror.y - lift).abs() < 1e-4);
    // ...so the gap between them opens by twice that.
    let parted = (raised.y - raised_mirror.y) - (shipped.y - shipped_mirror.y);
    assert!(
        (parted - 2.0 * lift).abs() < 1e-4,
        "they parted by {parted}, not {}",
        2.0 * lift
    );
}

/// Copy carries the pose: the numbers come back as the constants they came from, ready to
/// paste into `theme.rs`.
#[test]
fn the_copied_config_carries_the_detail_pose() {
    let config = Tuning::default().rust_snippet();
    for (name, value) in [
        ("DETAIL_CENTRE", DETAIL_CENTRE),
        ("DETAIL_LIFT", DETAIL_LIFT),
        ("DETAIL_DISTANCE", DETAIL_DISTANCE),
        ("DETAIL_HEIGHT", DETAIL_HEIGHT),
        ("DETAIL_SCALE", DETAIL_SCALE),
        ("DETAIL_EDGE", DETAIL_EDGE),
    ] {
        let line = format!("{name}: f32 = {value:.2}");
        assert!(
            config.contains(&line),
            "the config is missing `{line}`:\n{config}"
        );
    }
    // Yaw to a thousandth, which is the step its own knob moves in.
    assert!(config.contains(&format!("DETAIL_YAW: f32 = {DETAIL_YAW:.3}")));

    // And what comes out is what is on screen, not the number it started at.
    let mut tuning = Tuning::default();
    tuning.nudge(Popup::Detail, 0, 5.0);
    assert!(tuning
        .rust_snippet()
        .contains(&format!("DETAIL_CENTRE: f32 = {:.2}", tuning.detail_centre)));
}

/// The three popups have a key each, and nothing else opens one.
#[test]
fn the_popup_keys_are_distinct() {
    assert_eq!(popup_for_key(KeyCode::F4), Some(Popup::Detail));
    assert_eq!(popup_for_key(KeyCode::F5), Some(Popup::Outline));
    assert_eq!(popup_for_key(KeyCode::F6), Some(Popup::Layout));
    assert_eq!(popup_for_key(KeyCode::F3), None, "F3 is the readout");
    assert_eq!(
        popup_for_key(KeyCode::Escape),
        None,
        "Escape only closes them"
    );
}

/// The case's overlay sits clear of the case: pinned to the right, where the details panel
/// is, rather than across the artwork it is being used to look at.
#[test]
fn the_detail_overlay_sits_clear_of_the_case() {
    // The panels' own numbers, and a window the size of the one the captures are taken in.
    let frame = 1280.0;
    let (width, _) = match Popup::Detail.panel_node().width {
        Val::Px(px) => (px, ()),
        other => panic!("the panel should have a width in pixels, got {other:?}"),
    };
    assert!(
        matches!(Popup::Detail.panel_node().right, Val::Px(_)),
        "the case's panel hangs off the right edge"
    );
    assert!(
        matches!(Popup::Layout.panel_node().left, Val::Px(_)),
        "the row's panel stays on the left, where it was"
    );

    // How far the brought-forward case reaches, as a fraction of the frame, at the aspect
    // the captures are taken in.
    let aspect = 16.0 / 9.0;
    let (_, _, scale) = detail_pose(aspect, CONSOLES[0].case);
    let case_right =
        (DETAIL_CENTRE + 0.5 * scale.x * CASE_W / detail_visible_width(aspect)) * frame;
    let panel_left = frame - HUD_MARGIN - width;

    assert!(
        panel_left > case_right,
        "the panel starts at {panel_left} and the case reaches {case_right}: the knobs would \
         be moving something the panel is covering"
    );
}

/// Every key a pad sends is named, and nothing else is.
///
/// The table is Android's own `KEYCODE_*` numbers, which cannot be checked by
/// running anything — a phone is what produces them, and there is no phone in a
/// test — so they are held here instead, against `android.view.KeyEvent`. This is
/// the whole of `pad.rs` that is not plumbing, and the one piece of it that would
/// go wrong silently: a wrong number is a button that does nothing, and nothing
/// anywhere says so.
///
/// The numbers matter more than they used to. They cross the JNI bridge exactly as
/// `MainActivity` received them — the Java side decides nothing — so a number that
/// is wrong here is wrong on the device and nowhere else.
#[test]
fn android_pad_keys_map_to_the_buttons_bevy_names() {
    for (keycode, button) in [
        // The d-pad, which the system reports as `KEYCODE_DPAD_*` whether the pad
        // underneath calls it a set of buttons or a hat.
        (19, GamepadButton::DPadUp),
        (20, GamepadButton::DPadDown),
        (21, GamepadButton::DPadLeft),
        (22, GamepadButton::DPadRight),
        // Face buttons, by position: Bevy's `South` is the bottom one whatever is
        // printed on it, and Android's `A` is the bottom one too.
        (96, GamepadButton::South),
        (97, GamepadButton::East),
        (99, GamepadButton::West),
        (100, GamepadButton::North),
        // Shoulders and their triggers, which Bevy names the way an Xbox pad's
        // are named — so `LeftTrigger` is L1 and `LeftTrigger2` is L2.
        (102, GamepadButton::LeftTrigger),
        (103, GamepadButton::RightTrigger),
        (104, GamepadButton::LeftTrigger2),
        (105, GamepadButton::RightTrigger2),
        // The sticks, as the clicks under them: a stick press is a key like any
        // other, and the analog reading is a separate axis beside it.
        (106, GamepadButton::LeftThumb),
        (107, GamepadButton::RightThumb),
        (108, GamepadButton::Start),
        (109, GamepadButton::Select),
        (110, GamepadButton::Mode),
    ] {
        assert_eq!(button_for(keycode), Some(button), "keycode {keycode}");
    }

    // Everything else a phone sends is not a pad: the numbers either side of the
    // two runs above, and a handful from inside them that Android reserves but no
    // pad sends — 98 and 101 are `BUTTON_C` and `BUTTON_Z`, and 23 is
    // `DPAD_CENTER`, which is the d-pad *pressed* rather than a direction.
    for keycode in [
        0,
        4,
        23,
        24,
        82,
        98,
        101,
        111,
        130,
        188,
        203,
        1000,
        u32::MAX,
    ] {
        assert_eq!(button_for(keycode), None, "keycode {keycode}");
    }
}

/// A pad's buttons reach the app in the shape Android has them, and become Bevy's.
///
/// This used to have a second half. The face and shoulder buttons come through
/// winit unnamed — a `KeyCode::Unidentified` with Android's number inside — while
/// the d-pad arrives as the *arrow key* winit's table maps it onto, and both had to
/// be recognised as the pad, with the arrow swallowed so a press was not counted
/// twice. None of that is true any more: `MainActivity` hands `onKeyDown`'s own
/// `KEYCODE_DPAD_*` straight over, so the d-pad is the same shape as everything
/// else and there is no arrow to swallow. What is left to hold is that the four
/// directions come out as the geometric d-pad buttons, because a phone's arrow keys
/// are still arrow keys and still scroll the app.
#[test]
fn android_dpad_keys_become_the_dpad_buttons() {
    for (code, button) in [
        (19, GamepadButton::DPadUp),
        (20, GamepadButton::DPadDown),
        (21, GamepadButton::DPadLeft),
        (22, GamepadButton::DPadRight),
    ] {
        assert_eq!(button_for(code), Some(button), "keycode {code}");
    }
}

/// A pad's buttons reach the app through winit, unnamed, with Android's own
/// numbers inside — and become Bevy's.
///
/// This is the route that works on the device, so the table being right here is the
/// difference between a controller that does something and one that does nothing at
/// all: a wrong number is a button press that is silently dropped.
#[test]
fn android_keys_become_bevys_pad_buttons() {
    let android = |code| KeyCode::Unidentified(NativeKeyCode::Android(code));
    for (code, button) in [
        (96, GamepadButton::South),
        (97, GamepadButton::East),
        (99, GamepadButton::West),
        (100, GamepadButton::North),
        (102, GamepadButton::LeftTrigger),
        (103, GamepadButton::RightTrigger),
        (104, GamepadButton::LeftTrigger2),
        (105, GamepadButton::RightTrigger2),
        (106, GamepadButton::LeftThumb),
        (107, GamepadButton::RightThumb),
        (108, GamepadButton::Start),
        (109, GamepadButton::Select),
        (110, GamepadButton::Mode),
    ] {
        assert_eq!(pad_key(android(code)), Some(button), "keycode {code}");
    }

    // And the d-pad, from a pad that makes it four switches: winit's table has no
    // name for `KEYCODE_DPAD_*` but the arrow keys, so that is the shape it reaches
    // here in. `input.rs` scrolls on `GamepadButton::DPad*`, not on arrows, so
    // without this such a d-pad would do nothing at all. A pad whose d-pad is a hat
    // sends none of this and comes by `hat_change` instead — see the test below.
    for (key, button) in [
        (KeyCode::ArrowUp, GamepadButton::DPadUp),
        (KeyCode::ArrowDown, GamepadButton::DPadDown),
        (KeyCode::ArrowLeft, GamepadButton::DPadLeft),
        (KeyCode::ArrowRight, GamepadButton::DPadRight),
    ] {
        assert_eq!(pad_key(key), Some(button), "{key:?}");
    }

    // And a pad button names exactly one arrow key, so that the keyboard's copy of
    // it can be taken back: `input.rs` would otherwise scroll twice per press.
    for (button, key) in [
        (GamepadButton::DPadUp, KeyCode::ArrowUp),
        (GamepadButton::DPadDown, KeyCode::ArrowDown),
        (GamepadButton::DPadLeft, KeyCode::ArrowLeft),
        (GamepadButton::DPadRight, KeyCode::ArrowRight),
    ] {
        assert_eq!(arrow_for(button), Some(key), "{button:?}");
    }
    assert_eq!(arrow_for(GamepadButton::South), None);

    // Nothing else a phone sends is a pad: ordinary keys, and the numbers Android
    // reserves but no pad sends (23 is `DPAD_CENTER`, 98 and 101 are `BUTTON_C` and
    // `BUTTON_Z`, 4 is Back).
    for key in [
        KeyCode::KeyA,
        KeyCode::Space,
        KeyCode::Escape,
        KeyCode::Enter,
        KeyCode::Tab,
        android(4),
        android(23),
        android(98),
        android(101),
        KeyCode::Unidentified(NativeKeyCode::Unidentified),
    ] {
        assert_eq!(pad_key(key), None, "{key:?}");
    }
}

/// The sticks are named by position, and one platform counts up the page.
///
/// Android's axes are `X`/`Y` for the left stick and `Z`/`Rz` for the right — the
/// names a Linux pad uses — and its Y is a screen's Y, positive downwards, which is
/// the opposite of the driver `input.rs` was written against. Both facts are in the
/// table, and both would be silently wrong on the device: a swapped stick or an
/// inverted one still moves, just not the way it should.
#[test]
fn android_axes_become_bevys_sticks_the_right_way_up() {
    // Android's own numbers, from `android.view.MotionEvent`.
    assert_eq!(axis_for(0), Some((GamepadAxis::LeftStickX, 1.0)));
    assert_eq!(axis_for(1), Some((GamepadAxis::LeftStickY, -1.0)));
    assert_eq!(axis_for(11), Some((GamepadAxis::RightStickX, 1.0)));
    assert_eq!(axis_for(14), Some((GamepadAxis::RightStickY, -1.0)));
    assert_eq!(axis_for(17), Some((GamepadAxis::LeftZ, 1.0)));
    assert_eq!(axis_for(18), Some((GamepadAxis::RightZ, 1.0)));

    // The hat is not a stick: it is the d-pad, which `hat_change` reads as four
    // buttons. Neither is a finger's axis, and neither is anything else on the list.
    for axis in [2, 3, 4, 8, 9, 10, 12, 13, 15, 16, 19, 22, 32, 48] {
        assert_eq!(axis_for(axis), None, "axis {axis}");
    }
}

/// A d-pad reported as a hat is four switches wearing two axes, and reads as buttons.
///
/// The Retroid Pocket 4 Pro is one: its d-pad is `ABS_HAT0X`/`ABS_HAT0Y`, and the
/// `KEYCODE_DPAD_*` run its key layout declares is never sent. A d-pad read only as
/// keys — which is what this was — therefore did nothing whatsoever on the one device
/// it was written for. The ends of each axis are the presses, the middle is the
/// release, and `Y` counts up the page like every other number on the platform.
#[test]
fn a_dpad_reported_as_a_hat_becomes_the_dpad_buttons() {
    use GamepadButton::{DPadDown, DPadLeft, DPadRight, DPadUp};

    // `AXIS_HAT_X` and `AXIS_HAT_Y`, with the end nearest -1 named first.
    assert_eq!(hat_for(15), Some((DPadLeft, DPadRight)));
    assert_eq!(hat_for(16), Some((DPadUp, DPadDown)));
    for axis in [0, 1, 11, 12, 13, 14, 17, 18, 22, 23, 32] {
        assert_eq!(hat_for(axis), None, "axis {axis}");
    }

    // Only the ends mean anything, and anything short of one is the middle: a hat
    // reads -1, 0 or 1, but a driver reporting it as a fraction of its travel sends
    // values either side of those three.
    assert_eq!(hat_direction(1.0), 1);
    assert_eq!(hat_direction(-1.0), -1);
    assert_eq!(hat_direction(0.0), 0);
    assert_eq!(hat_direction(0.49), 0);
    assert_eq!(hat_direction(-0.49), 0);
    assert_eq!(hat_direction(f32::NAN), 0);

    // A press, the readings that repeat while it is held, and the release.
    let mut held = 0;
    assert_eq!(hat_change(15, 1.0, &mut held), (None, Some(DPadRight)));
    assert_eq!(held, 1);
    assert_eq!(
        hat_change(15, 1.0, &mut held),
        (None, None),
        "a held direction repeats its reading, and only a change of it is a press"
    );
    assert_eq!(hat_change(15, 0.0, &mut held), (Some(DPadRight), None));
    assert_eq!(hat_change(15, 0.0, &mut held), (None, None));

    // Straight from one end to the other, which a thumb rolled across the d-pad
    // does: the first direction is let go of before the second is taken.
    let mut held = 0;
    assert_eq!(hat_change(15, -1.0, &mut held), (None, Some(DPadLeft)));
    assert_eq!(
        hat_change(15, 1.0, &mut held),
        (Some(DPadLeft), Some(DPadRight))
    );

    // Up is a negative Y, the way a screen counts down the page.
    let mut held = 0;
    assert_eq!(hat_change(16, -1.0, &mut held), (None, Some(DPadUp)));
    assert_eq!(
        hat_change(16, 1.0, &mut held),
        (Some(DPadUp), Some(DPadDown))
    );

    // And an axis that is not a hat changes nothing, the state it was handed included.
    let mut held = 0;
    assert_eq!(hat_change(11, 1.0, &mut held), (None, None));
    assert_eq!(held, 0);
}

/// A stick reads as a fraction of full travel, however the driver reports it.
#[test]
fn a_stick_axis_is_read_as_a_fraction_of_full_travel() {
    assert_eq!(normalise_axis(0.0), 0.0);
    assert_eq!(normalise_axis(0.5), 0.5);
    assert_eq!(normalise_axis(-1.0), -1.0);

    // Raw evdev units, which is what some drivers hand through: full travel is
    // 32767, and anything past it is a stick held against its stop.
    assert!((normalise_axis(32767.0) - 1.0).abs() < 1e-6);
    assert!((normalise_axis(-32767.0) + 1.0).abs() < 1e-6);
    assert_eq!(normalise_axis(100_000.0), 1.0);

    // And nothing at all, rather than a NaN, which would poison every sum it
    // reached from here on.
    assert_eq!(normalise_axis(f32::NAN), 0.0);
    assert_eq!(normalise_axis(f32::INFINITY), 0.0);
}

/// The names a libretro-thumbnails box art folder holds, as the tree API gives them.
/// The names libretro-thumbnails' two PS2 folders hold, as the tree API gives them: the
/// 1024-wide set is the partial one, so most titles are only in the 512-wide set.
fn libretro_names() -> Vec<String> {
    [
        "Named_Boxarts_1024/Ratchet _ Clank (USA) (En,Fr,De,Es,It).png",
        "Named_Boxarts_1024/Shadow of the Colossus (Europe, Australia).png",
        "Named_Boxarts/Final Fantasy X (USA, Canada).png",
        "Named_Boxarts/Ico (Europe).png",
        "Named_Boxarts/Ico (Japan).png",
        "Named_Boxarts/Ico (USA).png",
        "Named_Boxarts/Ratchet - Deadlocked (USA) (En,Fr,Es).png",
        "Named_Boxarts/Ratchet _ Clank (Europe) (En,Fr,De,Es,It) (v1.00).png",
        "Named_Boxarts/Ratchet _ Clank (Japan).png",
        "Named_Boxarts/Ratchet _ Clank (USA) (Beta).png",
        "Named_Boxarts/Ratchet _ Clank (USA) (En,Fr,De,Es,It).png",
        "Named_Boxarts/Shadow of the Colossus (USA, Canada).png",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect()
}

#[test]
fn libretro_thumbnails_is_the_playstation_2s_source() {
    // GameCube keeps to GameTDB, whose art is keyed by title id rather than by name.
    assert_eq!(repo_for(Platform::Ps2), Some("Sony_-_PlayStation_2"));
    assert_eq!(repo_for(Platform::GameCube), None);
    assert_eq!(REGIONS, ["(USA", "(Europe", "(Japan"]);
}

#[test]
fn a_libretro_cover_url_names_the_file_the_index_gave() {
    assert_eq!(
        cover_url(
            "Sony_-_PlayStation_2",
            "Named_Boxarts_1024/Ratchet _ Clank (USA) (En,Fr,De,Es,It).png"
        ),
        "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_2/master/\
         Named_Boxarts_1024/Ratchet%20_%20Clank%20%28USA%29%20%28En%2CFr%2CDe%2CEs%2CIt%29.png"
    );
    // A name with an apostrophe or an exclamation mark in it is escaped rather than
    // dropped into the path, and the folder keeps its separator.
    assert_eq!(
        cover_url(
            "Sony_-_PlayStation_2",
            "Named_Boxarts/Bob's Game! (USA).png"
        ),
        "https://raw.githubusercontent.com/libretro-thumbnails/Sony_-_PlayStation_2/master/\
         Named_Boxarts/Bob%27s%20Game%21%20%28USA%29.png"
    );
}

#[test]
fn a_libretro_title_is_matched_however_the_two_sides_punctuate_it() {
    // An ampersand is written `_` in the file names.
    assert_eq!(key("Ratchet & Clank"), key("Ratchet _ Clank"));
    assert_eq!(key("Ratchet & Clank"), "ratchetclank");

    let names = libretro_names();
    assert_eq!(
        pick(&names, "Ratchet & Clank"),
        Some("Named_Boxarts_1024/Ratchet _ Clank (USA) (En,Fr,De,Es,It).png"),
        "the American release, never the beta or the Japanese one, and the sharp set where it has the title"
    );
    assert_eq!(
        pick(&names, "Final Fantasy X"),
        Some("Named_Boxarts/Final Fantasy X (USA, Canada).png")
    );
    assert_eq!(pick(&names, "Ico"), Some("Named_Boxarts/Ico (USA).png"));
    assert_eq!(
        pick(&names, "Shadow of the Colossus"),
        Some("Named_Boxarts/Shadow of the Colossus (USA, Canada).png"),
        "the right region wins over the sharper set, which only has the European release"
    );

    // A title the index does not have, or one with nothing in it, names nothing.
    assert_eq!(pick(&names, "Ratchet & Clank: Going Commando"), None);
    assert_eq!(pick(&names, "***"), None);
    assert_eq!(pick(&[], "Ico"), None);
}

#[test]
fn the_first_region_wins_and_a_non_release_is_never_taken() {
    let names: Vec<String> = [
        "Named_Boxarts/Ico (Beta).png",
        "Named_Boxarts/Ico (Europe) (En,Fr,De,Es,It).png",
        "Named_Boxarts/Ico (Japan).png",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect();

    // No American release, so the English one is the first region left.
    assert_eq!(
        pick(&names, "Ico"),
        Some("Named_Boxarts/Ico (Europe) (En,Fr,De,Es,It).png")
    );

    let names: Vec<String> = [
        "Named_Boxarts/Ico (Beta).png",
        "Named_Boxarts/Ico (Demo).png",
        "Named_Boxarts/Ico (Japan).png",
    ]
    .iter()
    .map(|name| name.to_string())
    .collect();
    assert_eq!(pick(&names, "Ico"), Some("Named_Boxarts/Ico (Japan).png"));

    // A beta alone is not a release at all.
    let names: Vec<String> = ["Named_Boxarts/Ico (Beta).png"]
        .iter()
        .map(|name| name.to_string())
        .collect();
    assert_eq!(pick(&names, "Ico"), None);
}

#[test]
fn a_libretro_cover_sits_in_a_folder_of_its_own() {
    assert_eq!(
        libretro::cover_asset(Platform::Ps2, "Ratchet & Clank", false).as_deref(),
        Some("user://covers/libretro/ps2/ratchetclank.png")
    );
    // The sharp set is kept beside it under its own name, so a sharp cover arriving later
    // is a different asset rather than the wide image the row already decoded.
    assert_eq!(
        libretro::cover_asset(Platform::Ps2, "Ratchet & Clank", true).as_deref(),
        Some("user://covers/libretro/ps2/ratchetclank-1024.png")
    );
    // A name with nothing in it has nothing to be keyed by.
    assert_eq!(libretro::cover_asset(Platform::Ps2, "  ", false), None);

    let root = scratch_dir("libretro-cache");
    assert_eq!(libretro::cached(&root, Platform::Ps2, "Ico"), None);

    let asset = libretro::cover_asset(Platform::Ps2, "Ico", false).expect("an asset path");
    let file = root.join(asset.trim_start_matches("user://"));
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("create the cover folder");
    std::fs::write(&file, PNG_HEAD).expect("write the cover");

    assert_eq!(
        libretro::cached(&root, Platform::Ps2, "Ico").as_deref(),
        Some(asset.as_str())
    );

    // The index is what says whether a sharper cover exists; with only the wide one in it,
    // the cover on disk is read from there and no request is made.
    write_libretro_index(&root, &["Named_Boxarts/Ico (USA).png"]);
    assert!(!libretro::wants_fetch(&root, Platform::Ps2, "Ico"));
    assert_eq!(
        libretro::fetch(&root, Platform::Ps2, Some("Ico")),
        libretro::ThumbnailsFetched::OnDisk(asset)
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wide_art_gives_way_to_a_sharp_cover() {
    let root = scratch_dir("libretro-sharp");
    let wide =
        libretro::cover_asset(Platform::Ps2, "Ratchet & Clank", false).expect("an asset path");
    let sharp =
        libretro::cover_asset(Platform::Ps2, "Ratchet & Clank", true).expect("an asset path");

    // A wide cover alone, with an index that has nothing sharper for the title.
    write_libretro_index(
        &root,
        &["Named_Boxarts/Ratchet _ Clank (USA) (En,Fr,De,Es,It).png"],
    );
    let file = root.join(wide.trim_start_matches("user://"));
    std::fs::create_dir_all(file.parent().expect("a folder")).expect("create the folder");
    std::fs::write(&file, PNG_HEAD).expect("write the cover");
    assert!(!libretro::wants_fetch(
        &root,
        Platform::Ps2,
        "Ratchet & Clank"
    ));

    // The sharp set has the title, so the wide cover is fetched again.
    write_libretro_index(
        &root,
        &["Named_Boxarts_1024/Ratchet _ Clank (USA) (En,Fr,De,Es,It).png"],
    );
    assert!(libretro::wants_fetch(
        &root,
        Platform::Ps2,
        "Ratchet & Clank"
    ));

    // And once the sharp cover is on disk it is the sleeve, and nothing is asked again.
    let sharp_file = root.join(sharp.trim_start_matches("user://"));
    std::fs::create_dir_all(sharp_file.parent().expect("a folder")).expect("create the folder");
    std::fs::write(&sharp_file, PNG_HEAD).expect("write the sharp cover");
    assert!(!libretro::wants_fetch(
        &root,
        Platform::Ps2,
        "Ratchet & Clank"
    ));
    assert_eq!(
        libretro::cached(&root, Platform::Ps2, "Ratchet & Clank").as_deref(),
        Some(sharp.as_str())
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// The index the site's tree would have written, as `covers/libretro/index` keeps it.
fn write_libretro_index(root: &Path, files: &[&str]) {
    let index = format!(
        r#"{{"version":2,"fetched":{},"files":{}}}"#,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or_default(),
        serde_json::to_string(files).expect("serialise the names")
    );
    let path = root
        .join("covers/libretro/index")
        .join("Sony_-_PlayStation_2.json");
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("create the index folder");
    std::fs::write(path, index).expect("write the index");
    libretro::forget_indexes();
}

#[test]
fn a_game_without_a_name_asks_libretro_for_nothing() {
    let root = scratch_dir("libretro-no-name");
    // The site files covers under the game's name, so a PlayStation 2 disc whose name was
    // never read is not searched for by its serial, which the site does not use.
    assert_eq!(
        libretro::fetch(&root, Platform::Ps2, None),
        libretro::ThumbnailsFetched::Missing
    );
    assert_eq!(
        libretro::fetch(&root, Platform::Ps2, Some("   ")),
        libretro::ThumbnailsFetched::Missing
    );
    // And GameCube has no repository here: it keeps to GameTDB.
    assert_eq!(
        libretro::fetch(&root, Platform::GameCube, Some("Ico")),
        libretro::ThumbnailsFetched::Missing
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_libretro_index_is_kept_for_a_month_and_then_read_again() {
    let index = Index {
        version: 2,
        fetched: 1_000_000,
        files: libretro_names(),
    };

    let day = 24 * 60 * 60;
    assert!(index.fresh(1_000_000));
    assert!(index.fresh(1_000_000 + 29 * day));
    // A month old, so the next start reads the tree rather than the file.
    assert!(!index.fresh(1_000_000 + 30 * day + 1));
    // A clock that has gone backwards is not a reason to throw the index away.
    assert!(index.fresh(999_000));
    // An index written before the folders were named is read again, however new it is.
    assert!(!Index {
        version: 1,
        fetched: 1_000_000,
        files: libretro_names(),
    }
    .fresh(1_000_000));
}
