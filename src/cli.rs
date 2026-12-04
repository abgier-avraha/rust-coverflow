//! Command line arguments, and finding the assets beside the binary.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::prelude::*;
use std::path::{Path, PathBuf};

use crate::gamecube::*;
use crate::library::*;

/// Only the desktop build has a command line to describe. See [`Args`].
#[cfg(not(target_arch = "wasm32"))]
pub(crate) const USAGE: &str = "\
rust-coverflow - GameCube case coverflow prototype

USAGE:
    rust-coverflow [--assets <dir>] [--capture [seconds]] [--popup <name>]
                   [--console <slug>] [--detail] [--help]

OPTIONS:
    --assets <dir>       Assets root: the directory holding `assets/`, or the
                         `assets` directory itself. Without this, the app looks
                         next to the executable, then up the directory tree,
                         then CARGO_MANIFEST_DIR.
    --capture [seconds]  Save a frame to shot.png after N seconds (default 4)
                         and print the frame rate once a second.
    --detail             Open the details on the game the row opens on, as if its
                         case had been clicked. For captures, which have nobody
                         to click one.
    --popup <name>       Open one of the tuning popups at startup, as if its
                         function key had been pressed: `detail` (F4), `outline`
                         (F5) or `layout` (F6). For captures, which have nobody
                         at the keyboard to press it.
    --console <slug>     Open on a console other than the first: `gamecube` or
                         `ps2`. For captures of the other one, which there is
                         otherwise no way to reach without pressing Q.
    -h, --help           Show this message.

CONTROLS:
    Left / A, Right / D  Scroll through the library.
    D-pad / left stick   Scroll through the library, on a gamepad.
    Left mouse + drag    Turn the selected case: sideways to swing its spine and
                         back into view, up and down to tilt it. The turn is kept
                         until another case is selected.
    Right stick          Turn the selected case, the same way and to the same
                         limits as the drag.
    F3                   Toggle the debug overlay.
    F4 / F5 / F6         Toggle the popups: the brought-forward case's pose, the
                         outline, and the row's layout.
";

/// Command-line options.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Args {
    /// Overrides where `assets/` is looked for.
    pub(crate) assets: Option<PathBuf>,
    /// Seconds to wait before writing `shot.png`.
    pub(crate) capture: Option<f32>,
    /// The name of a tuning popup to open at startup. See `popup::popup_by_name`.
    pub(crate) popup: Option<String>,
    /// The slug of a console to open on. See `library::console_by_slug`.
    pub(crate) console: Option<String>,
    /// Whether to open the detail view at startup. See `--detail`.
    pub(crate) detail: bool,
}

/// The command line is a desktop thing, and the web build has none: a browser has no
/// arguments to give a wasm module and nowhere to write a `shot.png`. The struct above stays — the
/// app is built from `Args::default()` there, but everything that reads or describes a command
/// line is left out of the web build rather than warning that nothing calls it.
#[cfg(not(target_arch = "wasm32"))]
impl Args {
    pub(crate) fn parse(argv: impl IntoIterator<Item = String>) -> Self {
        let mut args = Args::default();
        let mut argv = argv.into_iter();

        while let Some(arg) = argv.next() {
            match arg.as_str() {
                "--assets" => args.assets = argv.next().map(PathBuf::from).map(as_asset_root),
                "--capture" => {
                    args.capture = Some(
                        argv.next()
                            .and_then(|value| value.parse().ok())
                            .unwrap_or(4.0),
                    );
                }
                "--popup" => args.popup = argv.next(),
                "--console" => args.console = argv.next(),
                "--detail" => args.detail = true,
                "-h" | "--help" => {
                    println!("{USAGE}");
                    std::process::exit(0);
                }
                other => warn!("ignoring unknown argument: {other}"),
            }
        }

        args
    }
}

/// Accept either the directory that holds `assets/` or the `assets` directory
/// itself, since both are natural things to type.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn as_asset_root(path: PathBuf) -> PathBuf {
    if path.join("assets").is_dir() {
        return path;
    }
    if path.file_name().is_some_and(|name| name == "assets") {
        if let Some(parent) = path.parent() {
            return parent.to_path_buf();
        }
    }
    path
}

/// The file whose presence proves a directory really is the assets root: the
/// first game's sleeve.
pub(crate) fn artwork_marker(root: &Path) -> PathBuf {
    root.join("assets")
        .join(sleeve_asset(&CONSOLES[0], &CONSOLES[0].games[0]))
}

/// Parse the two normalised U boundaries written beside the wrap texture:
/// where the spine starts and where the front starts.
pub(crate) fn parse_wrap_uv(text: &str) -> Option<WrapUv> {
    let values: Vec<f32> = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .flat_map(|line| line.split_whitespace())
        .filter_map(|field| field.parse().ok())
        .collect();

    match values.as_slice() {
        [spine_start, front_start] if spine_start < front_start => Some(WrapUv {
            spine_start: *spine_start,
            front_start: *front_start,
        }),
        _ => None,
    }
}

/// Read one sleeve's panel boundaries, falling back to an even split so a
/// missing or malformed sidecar still renders something sensible.
pub(crate) fn load_wrap_uv(path: &Path) -> WrapUv {
    let parsed = std::fs::read_to_string(path)
        .inspect_err(|error| {
            warn!("could not read {}: {error}", path.display());
        })
        .ok()
        .and_then(|text| parse_wrap_uv(&text));

    parsed.unwrap_or_else(|| {
        warn!(
            "no usable panel boundaries in {}; falling back to an even split",
            path.display()
        );
        WrapUv::FALLBACK
    })
}

/// How each game's artwork is shaped, in shelf order, so the sleeve meshes can be built
/// before the app starts.
///
/// A demo game has a `wrap.uv` sidecar under its own folder, and the demo sleeves are
/// wrap-around scans. A scanned game's artwork comes from the source its console reads:
/// GameTDB's flattened case wraps, and libretro-thumbnails' front cover does not. A game
/// whose cover has not arrived yet is still that source's shape — the mesh is built
/// before the picture lands, so the shape is decided from where the picture will come
/// from rather than from the file that is not there.
pub(crate) fn load_cover_layout(root: Option<&Path>, shelf: &Shelf) -> Vec<Vec<Cover>> {
    CONSOLES
        .iter()
        .enumerate()
        .map(|(console, spec)| {
            shelf
                .games(console)
                .iter()
                .map(|game| match (root, &game.slug) {
                    (Some(root), Some(slug)) => {
                        Cover::Wrap(load_wrap_uv(&sleeve_uv_path(root, spec, slug)))
                    }
                    _ => match game.sleeve.as_deref() {
                        // Artwork already on disk says which source it came from.
                        Some(sleeve) if is_front_cover(sleeve) => Cover::Front,
                        Some(_) => Cover::FALLBACK,
                        // Nothing yet: whatever the console's own source draws.
                        None if spec.front_covers => Cover::Front,
                        None => Cover::FALLBACK,
                    },
                })
                .collect()
        })
        .collect()
}

/// Find the directory that contains `assets/`.
///
/// Bevy resolves `assets/` against the executable's own directory, so an exe
/// run straight out of `target/<triple>/release/` finds nothing. Probe the
/// plausible locations instead, preferring one that actually holds the cover
/// scan, and hand the winner to Bevy through `BEVY_ASSET_ROOT` — the one
/// variable Bevy checks before anything else.
pub(crate) fn locate_asset_root(
    override_root: Option<&Path>,
    exe_dir: Option<&Path>,
    manifest_dir: Option<&Path>,
    cwd: Option<&Path>,
) -> Option<PathBuf> {
    let mut candidates: Vec<&Path> = Vec::new();
    candidates.extend(override_root);
    candidates.extend(exe_dir);
    // The dev layout, where the exe sits in target/<triple>/release.
    if let Some(dir) = exe_dir {
        candidates.extend(dir.ancestors().skip(1).take(5));
    }
    candidates.extend(manifest_dir);
    candidates.extend(cwd);

    let has_art = |root: &Path| artwork_marker(root).is_file();
    let has_assets = |root: &Path| root.join("assets").is_dir();

    candidates
        .iter()
        .copied()
        .find(|root| has_art(root))
        .or_else(|| candidates.iter().copied().find(|root| has_assets(root)))
        .map(Path::to_path_buf)
}

/// Say where the artwork came from, and flag the common failure modes. See [`Args`]: neither the web
/// nor Android has a directory of artwork to have found — the page fetches it from beside itself,
/// and the app reads it out of the APK's own `assets/` — so nothing is said on either.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn report_asset_root(root: Option<&Path>) {
    match root {
        Some(root) if artwork_marker(root).is_file() => {
            info!("assets: {}", root.display());
            if root.to_string_lossy().starts_with(r"\\") {
                warn!(
                    "assets live on a WSL share, which Windows reads slowly - run \
                     scripts/package-windows.sh to copy the build somewhere native"
                );
            }
        }
        Some(root) => warn!(
            "found assets at {} but {} is missing - run scripts/fetch_test_art.sh",
            root.display(),
            sleeve_asset(&CONSOLES[0], &CONSOLES[0].games[0])
        ),
        None => warn!(
            "could not find an assets folder - run scripts/fetch_test_art.sh, \
             or point at one with --assets <dir>"
        ),
    }
}

/// How each game's artwork is shaped, in library order: a wrap-around sleeve, or the
/// front of the box alone.
///
/// One list per console, and one entry per game within it, so a console's row can be
/// built on its own — the artwork's shape is baked into the mesh, and the two sources
/// draw it differently.
#[derive(Resource)]
pub(crate) struct CoverLayout(pub(crate) Vec<Vec<Cover>>);

/// Where `assets/` was found, for anything that reads beside it after startup.
///
/// `setup` and the scanner take the root as an argument because they run before or
/// beside the app; a cover arriving later needs it again, and the probe that found it
/// is not something to repeat.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
#[derive(Resource)]
pub(crate) struct AssetRoot(pub(crate) Option<PathBuf>);
