//! The games on the shelf, their sleeves, and the action icons.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;
use std::path::{Path, PathBuf};

use crate::gamecube::*;
use crate::theme::*;

/// One entry in the GameCube library.
pub(crate) struct Game {
    /// Folder under `assets/textures/gamecube/` holding this game's sleeve.
    /// `scripts/fetch_test_art.sh` downloads the scan under the same name.
    pub(crate) slug: &'static str,
    pub(crate) title: &'static str,
    /// Genre, players and year, for the line under the title. ASCII only,
    /// because the default font has no bullet glyph.
    pub(crate) meta: &'static str,
    /// What the detail view says about the game, under the title.
    ///
    /// Prototype copy: two clauses about what the game is, written to the shelf's own
    /// shelves-worth of fact — genre, players and year — and deliberately saying
    /// nothing about who made it or what it sold, because none of that is on the case
    /// and none of it can be checked from here.
    pub(crate) blurb: &'static str,
}

/// The library: twelve American releases, each with its own scanned sleeve.
///
/// The titles follow the artwork rather than the other way round: these are the
/// ones whose flattened case scans are actually available, so the sleeve on the
/// case matches the title on screen.
pub(crate) const GAMES: [Game; 12] = [
    Game {
        slug: "star-fox-adventures",
        title: "Star Fox Adventures",
        meta: "Action Adventure | 1 Player | 2002",
        blurb: "A planet of shrines and dinosaurs, explored on foot with a staff and \
                a hoverbike as Fox McCloud.",
    },
    Game {
        slug: "sonic-adventure-dx",
        title: "Sonic Adventure DX",
        meta: "Action Adventure | 1 Player | 2003",
        blurb: "Sonic's Dreamcast adventure, re-cut for the GameCube: six characters \
                and a set of missions to unlock.",
    },
    Game {
        slug: "sonic-mega-collection",
        title: "Sonic Mega Collection",
        meta: "Compilation | up to 4 Players | 2002",
        blurb: "A shelf of the early Sonic games, with artwork, comics and manuals to \
                read between them.",
    },
    Game {
        slug: "donkey-konga-2",
        title: "Donkey Konga 2",
        meta: "Rhythm | up to 4 Players | 2004",
        blurb: "A rhythm game played on bongo drums: clap, roll and drum along with \
                the track list.",
    },
    Game {
        slug: "spyro-a-heros-tail",
        title: "Spyro: A Hero's Tail",
        meta: "Platformer | 1 Player | 2004",
        blurb: "Spyro back in a straight platformer, with four worlds to cross and \
                gems to collect along the way.",
    },
    Game {
        slug: "second-sight",
        title: "Second Sight",
        meta: "Action Adventure | 1 Player | 2004",
        blurb: "A stealth action game with telekinesis in it: move what you cannot \
                reach, and see what you should not.",
    },
    Game {
        slug: "shrek-2",
        title: "Shrek 2",
        meta: "Action Adventure | up to 2 Players | 2004",
        blurb: "The film as a brawler, with the cast playable through the story two \
                at a time.",
    },
    Game {
        slug: "beyblade-vforce",
        title: "Beyblade VForce",
        meta: "Fighting | up to 2 Players | 2003",
        blurb: "Spinning-top battles: build a bey out of its parts, and knock the \
                other one out of the dish.",
    },
    Game {
        slug: "nba-2k2",
        title: "NBA 2K2",
        meta: "Sports | up to 4 Players | 2002",
        blurb: "A basketball sim with a full season in it, trades to make and four \
                players to a game.",
    },
    Game {
        slug: "fifa-soccer-2004",
        title: "FIFA Soccer 2004",
        meta: "Sports | up to 4 Players | 2003",
        blurb: "A season of club football, with the leagues and cups of the year and \
                transfers to spend.",
    },
    Game {
        slug: "tiger-woods-2003",
        title: "Tiger Woods PGA Tour 2003",
        meta: "Sports | up to 4 Players | 2002",
        blurb: "A golf tour with the courses, the swing meter and a career to play \
                through a season at a time.",
    },
    Game {
        slug: "nascar-thunder-2003",
        title: "NASCAR Thunder 2003",
        meta: "Racing | up to 2 Players | 2002",
        blurb: "A NASCAR season on the ovals, with the cars, the teams and the \
                drafting to work through.",
    },
];

/// The PlayStation 2 library: twelve American releases, each with its own scanned
/// sleeve, fetched from the same uploader's "…-ps2-hiresscans" sets by
/// `scripts/fetch_test_art.sh ps2`.
///
/// The titles and years are the ones the items carry. The genres are the shelf's
/// own one-word labels — the items record a title and a year and nothing else —
/// so they are shorter than the GameCube's lines, which also give a player count.
pub(crate) const PS2_GAMES: [Game; 12] = [
    Game {
        slug: "gran-turismo-3-a-spec",
        title: "Gran Turismo 3: A-Spec",
        meta: "Racing | 2001",
        blurb: "A racing sim with hundreds of cars in it, a licence school to pass \
                and long-distance races to win.",
    },
    Game {
        slug: "gran-turismo-4",
        title: "Gran Turismo 4",
        meta: "Racing | 2005",
        blurb: "More cars, more circuits, and a photo mode for the ones worth \
                stopping to look at.",
    },
    Game {
        slug: "tony-hawks-pro-skater-4",
        title: "Tony Hawk's Pro Skater 4",
        meta: "Sports | 2002",
        blurb: "Skateboarding with the clock off: each skater has a two-minute run, \
                and a career past it.",
    },
    Game {
        slug: "tony-hawks-underground",
        title: "Tony Hawk's Underground",
        meta: "Sports | 2003",
        blurb: "Off the board and on foot as well as on it, building a skater up from \
                nothing.",
    },
    Game {
        slug: "time-splitters",
        title: "TimeSplitters",
        meta: "Shooter | 2000",
        blurb: "A first-person shooter that travels through the centuries, with a \
                level editor and its own multiplayer.",
    },
    Game {
        slug: "dragon-ball-z-sagas",
        title: "Dragon Ball Z: Sagas",
        meta: "Action | 2005",
        blurb: "The Saiyan and Android sagas as a brawler, one playable character at \
                a time.",
    },
    Game {
        slug: "pac-man-world-2",
        title: "Pac-Man World 2",
        meta: "Platformer | 2002",
        blurb: "Pac-Man in a 3D platformer: a quest for the Golden Fruit, with ghosts \
                in the way.",
    },
    Game {
        slug: "summoner",
        title: "Summoner",
        meta: "RPG | 2000",
        blurb: "A role-playing game with real-time fighting, a party to gather and \
                summons to call on.",
    },
    Game {
        slug: "tom-clancys-ghost-recon-2",
        title: "Tom Clancy's Ghost Recon 2",
        meta: "Shooter | 2004",
        blurb: "A squad of Ghosts moved one part at a time through hostile ground.",
    },
    Game {
        slug: "front-mission-4",
        title: "Front Mission 4",
        meta: "Strategy RPG | 2004",
        blurb: "A strategy role-playing game of giant mechs, one squad at a time and \
                each part fitted out.",
    },
    Game {
        slug: "athens-2004",
        title: "Athens 2004",
        meta: "Sports | 2004",
        blurb: "The Athens Olympics as a set of events, played solo or against each \
                other.",
    },
    Game {
        slug: "hot-wheels-stunt-track-challenge",
        title: "Hot Wheels: Stunt Track Challenge",
        meta: "Racing | 2004",
        blurb: "Hot Wheels cars on loops, ramps and tracks built to be wrecked on.",
    },
];

/// Asset-server path of one game's sleeve, on one console.
pub(crate) fn sleeve_asset(console: &Console, game: &Game) -> String {
    format!("{}/{}/{SLEEVE_FILE}", console.sleeve_dir, game.slug)
}

/// Filesystem path of one game's panel-boundary sidecar, on one console.
pub(crate) fn sleeve_uv_path(root: &Path, console: &Console, slug: &str) -> PathBuf {
    root.join("assets")
        .join(console.sleeve_dir)
        .join(slug)
        .join(SLEEVE_UV_FILE)
}

/// The folder under the user data directory libretro-thumbnails writes into: the one
/// cover folder whose images are the front of the box alone rather than the whole case
/// laid flat.
pub(crate) const FRONT_COVER_DIR: &str = "covers/libretro";

/// Whether a sleeve is the front of the box alone, rather than a wrap-around scan.
///
/// A scanned PlayStation 2 cover comes from libretro-thumbnails, which keeps the front
/// of the case and nothing else: it goes on the front face, and the spine and back stay
/// bare plastic. Everything else wraps — GameTDB's flattened cases and the demo
/// sleeves both carry `back | spine | front` in one image, split by its sidecar.
pub(crate) fn is_front_cover(asset: &str) -> bool {
    asset.split_once("://").is_some_and(|(_, path)| {
        path.strip_prefix(FRONT_COVER_DIR)
            .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// A console's badge: the artwork, and the box it is drawn in.
///
/// The box is the file's own aspect ratio, because a picture drawn into a box of
/// the wrong shape comes out stretched — not an error anywhere, just a logo that
/// looks wrong. The file itself is a *badge-sized copy* of the console's artwork,
/// not the master: `scripts/prepare_badges.py` makes each one at twice the box, and
/// a test holds every badge to that range. Drawn from the master instead, a logo
/// several times larger than its box is resampled from full resolution every frame
/// and its letterforms come out hard and stepped, because Bevy builds no mip chain
/// for a loaded image to sample from.
pub(crate) struct Badge {
    pub(crate) path: &'static str,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// Which console a slug names, if it names one.
///
/// The slugs are the folder names the artwork lives under — `gamecube`, `ps2` — and the same
/// thing `--console <slug>` takes. Pure, and tested against the list itself.
pub(crate) fn console_by_slug(slug: &str) -> Option<usize> {
    CONSOLES
        .iter()
        .position(|console| console.slug.eq_ignore_ascii_case(slug))
}

/// The GameCube's badge: the cube mark with NINTENDO and GAMECUBE set beside it,
/// 478 x 105.
///
/// The height is the badge's own. The ink of the two-line text badge this replaced
/// measured 37 px of a 1280x720 frame, and the mark fills the height of the lockup,
/// so 37 puts the badge at x 0.035-0.166 and y 0.063-0.113 of the frame against the
/// concept art's badge at 0.04-0.16, 0.05-0.10.
pub(crate) const GAMECUBE_BADGE: Badge = Badge {
    // The badge-sized copy of `gc.png`, which is 478 px wide against this box's 168.
    path: "textures/platforms/gc-badge.png",
    width: 168.0,
    height: 37.0,
};

/// The PlayStation 2's badge: the PS2 wordmark, 798 x 148.
///
/// Sized by width rather than by height, to sit in the corner beside the GameCube's
/// as the same sort of thing: both badges come out about 168 px wide, and this one
/// 31 px tall against the other's 37, because this is a wordmark alone where that
/// one is a mark and a wordmark together.
pub(crate) const PS2_BADGE: Badge = Badge {
    // The badge-sized copy of `ps2.png`, which is 798 px wide against this box's 167.
    path: "textures/platforms/ps2-badge.png",
    width: 167.0,
    height: 31.0,
};

/// One console the launcher can show: its library, where its artwork lives, and
/// how its case is printed.
///
/// This is the layer the game list used to stand in for. Nothing clever: the same
/// data with a console's name on it, which is what makes switching between two of
/// them a change of index rather than a rebuild of the app.
pub(crate) struct Console {
    /// Short name, for logs and for naming the artwork's folder.
    pub(crate) slug: &'static str,
    /// The name to draw when the console has no logo of its own.
    pub(crate) name: &'static str,
    /// Folder under `assets/textures/` holding one `wrap.jpg` per game.
    pub(crate) sleeve_dir: &'static str,
    /// Whether a cover fetched for this console is the front of the box alone rather
    /// than the whole case laid flat.
    ///
    /// A PlayStation 2 disc has no GameTDB art, so its cover comes from
    /// libretro-thumbnails, which stores the front and nothing else; a GameCube disc's
    /// comes from GameTDB, which stores the flattened case. The demo sleeves have
    /// their own sidecars and wrap either way, which is why this is read only for a
    /// game whose artwork has not arrived yet.
    pub(crate) front_covers: bool,
    /// The badge to draw, or `None` to draw the console's name as text.
    pub(crate) badge: Option<Badge>,
    /// What the console's case is printed as.
    pub(crate) case: CaseSpec,
    pub(crate) games: &'static [Game],
}

impl Console {
    /// How many cases this console's row holds.
    pub(crate) fn count(&self) -> usize {
        self.games.len()
    }
}

/// The consoles, in the order Q/E and L1/R1 step through them.
///
/// The GameCube first because it is the one the project was built around, and
/// because its case is the shape the meshes are built as: every other console's
/// is that shape at its own measurements.
pub(crate) const CONSOLES: [Console; 2] = [
    Console {
        slug: "gamecube",
        name: "GameCube",
        sleeve_dir: SLEEVE_DIR,
        // GameTDB serves the flattened case: back, spine and front in one image.
        front_covers: false,
        badge: Some(GAMECUBE_BADGE),
        case: GAMECUBE_CASE,
        games: &GAMES,
    },
    Console {
        slug: "ps2",
        name: "PlayStation 2",
        sleeve_dir: "textures/ps2",
        // libretro-thumbnails serves the front of the box and nothing else.
        front_covers: true,
        badge: Some(PS2_BADGE),
        case: PS2_CASE,
        games: &PS2_GAMES,
    },
];

/// The console a folder of games is for.
///
/// The literals are the console slugs — `gamecube`, `ps2` — so a platform in
/// `settings.json` is one of a fixed set rather than a free string that can be
/// misspelled, and the schema written beside that file lists the same set. A test
/// holds this list and [`CONSOLES`] together: a console added there needs a variant
/// here, and nothing silently accepts a console the app cannot draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Platform {
    GameCube,
    Ps2,
}

/// The helpers below are read from `settings.json` and the schema beside it, neither
/// of which the web or Android builds has — they run on the demo shelf — so they are
/// left out of those builds rather than warned about as unused.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
impl Platform {
    /// Every platform, in the order [`CONSOLES`] lists them.
    pub(crate) const ALL: [Platform; CONSOLES.len()] = [Platform::GameCube, Platform::Ps2];

    /// The literal this platform is written as: the console's slug.
    pub(crate) fn slug(self) -> &'static str {
        match self {
            Platform::GameCube => "gamecube",
            Platform::Ps2 => "ps2",
        }
    }

    /// Which console's shelf a game for this platform belongs on.
    pub(crate) fn console(self) -> usize {
        console_by_slug(self.slug()).expect("every platform names a console")
    }

    /// The extensions a game for this platform can be in.
    ///
    /// Raw disc images only: the title id is read straight out of the image, and the
    /// compressed formats (`.rvz`, `.ciso`, `.chd`) keep that header somewhere else,
    /// so one would be accepted and then have nothing to read. A PlayStation 2 `.bin`
    /// is a 2352-byte-sector dump that needs its cue to be understood, so it is left
    /// out too.
    ///
    /// TODO: accept the compressed formats too, once `scanner.rs` can read them a
    /// chunk at a time. Each container is seekable — RVZ's group table, CISO's block
    /// table, CHD's hunk map — so the title id would cost only the chunks covering
    /// the bytes it lives in, not a whole-image decompression first.
    pub(crate) fn extensions(self) -> &'static [&'static str] {
        match self {
            Platform::GameCube => &["iso", "gcm"],
            Platform::Ps2 => &["iso"],
        }
    }
}

/// One game the shelf can show.
///
/// The demo list and the scanner are two sources, and this is the shape both are put
/// into: the words to draw, the sleeve when there is one, and the folder name its wrap
/// sidecar lives under. A scanned game has neither sleeve nor slug yet — there is no
/// artwork to fetch, and its cover is blank — which is what those two `None`s say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ShelfGame {
    /// The title on the card: the game's own, or a scanned image's title id.
    pub(crate) title: String,
    /// Genre, players and year, for the line under it. Empty for a scanned game.
    pub(crate) meta: String,
    /// The detail view's paragraph. Empty for a scanned game.
    pub(crate) blurb: String,
    /// Asset-server path of the sleeve, when the game has artwork.
    pub(crate) sleeve: Option<String>,
    /// The folder name under the console's sleeve directory, when it has one: where
    /// the `wrap.uv` sidecar is read from.
    pub(crate) slug: Option<String>,
}

impl ShelfGame {
    /// One of the demo list's entries, as a shelf game.
    pub(crate) fn from_demo(console: &Console, game: &Game) -> Self {
        Self {
            title: game.title.to_string(),
            meta: game.meta.to_string(),
            blurb: game.blurb.to_string(),
            sleeve: Some(sleeve_asset(console, game)),
            slug: Some(game.slug.to_string()),
        }
    }
}

/// The games on each console's shelf, in the order the row draws them.
///
/// The demo build fills this from [`CONSOLES`]' own lists; the library build fills it
/// from the images the scanner found, grouped by the platform their folder named.
/// Everything that used to read `Console::games` reads this instead, so a shelf can be
/// the hardcoded dozen, a scanned folder, or nothing at all.
#[derive(Resource, Default, Debug)]
pub(crate) struct Shelf(pub(crate) Vec<Vec<ShelfGame>>);

impl Shelf {
    /// The demo shelf: the hardcoded lists in [`CONSOLES`].
    pub(crate) fn demo() -> Self {
        Self(
            CONSOLES
                .iter()
                .map(|console| {
                    let mut games = Vec::with_capacity(console.count());
                    games.extend(
                        console
                            .games
                            .iter()
                            .map(|game| ShelfGame::from_demo(console, game)),
                    );
                    games
                })
                .collect(),
        )
    }

    /// One console's games, in row order. Empty for a console with no games.
    pub(crate) fn games(&self, console: usize) -> &[ShelfGame] {
        if self.0.is_empty() {
            return &[];
        }
        &self.0[console % self.0.len()]
    }

    /// How many cases the console's row holds.
    pub(crate) fn count(&self, console: usize) -> usize {
        self.games(console).len()
    }

    /// One game, if the console's shelf reaches that far.
    pub(crate) fn game(&self, console: usize, index: usize) -> Option<&ShelfGame> {
        self.games(console).get(index)
    }

    /// One game, mutably: a cover that arrives after the row was built is written
    /// into the shelf here, so it is still there after a console switch.
    pub(crate) fn game_mut(&mut self, console: usize, index: usize) -> Option<&mut ShelfGame> {
        let count = self.0.len();
        if count == 0 {
            return None;
        }
        self.0[console % count].get_mut(index)
    }
}

/// The blank cover the scanned shelf draws when a game has no artwork: one texture,
/// shared by every case that needs it.
#[derive(Resource)]
pub(crate) struct BlankCover(pub(crate) Handle<Image>);

/// Which console the row is showing.
///
/// A resource rather than a constant because the whole library is read through it
/// — how many cases there are, where the sleeves live, what the case is shaped
/// like — so switching is a matter of changing this one number.
#[derive(Resource, Default)]
pub(crate) struct CurrentConsole(pub(crate) usize);

impl CurrentConsole {
    /// The console being shown.
    pub(crate) fn console(&self) -> &'static Console {
        &CONSOLES[self.0 % CONSOLES.len()]
    }
}

/// Marks an entity as belonging to one console's row.
///
/// A switch takes the outgoing row away and builds the incoming one in its place,
/// and this is what tells the two apart — the cases, their floor reflections, the
/// outline round the selection and the badge all carry it.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct OfConsole(pub(crate) usize);

/// Load artwork with linear filtering and the sharpest sampling the GPU offers.
///
/// The mipmaps this asks for do not exist. Bevy 0.15 loads an image at a single mip
/// level and builds no chain for it — `ImageLoaderSettings` has no option for one —
/// so a sampler asking for mip filtering is handed mip 0 whatever it says, and
/// anisotropic clamping has nothing to work with either. That is why textures here
/// are shipped at something near the size they are drawn rather than relying on
/// minification: `scripts/prepare_badges.py` for the badges, and the sleeves' own
/// size (see `prepare_test_art.py`).
pub(crate) fn load_art(asset_server: &AssetServer, path: &str) -> Handle<Image> {
    asset_server.load_with_settings(path, |settings: &mut ImageLoaderSettings| {
        // Bevy's sampler descriptor defaults to nearest filtering, which is
        // invalid alongside anisotropy, so ask for linear filters explicitly.
        settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            mag_filter: ImageFilterMode::Linear,
            min_filter: ImageFilterMode::Linear,
            mipmap_filter: ImageFilterMode::Linear,
            anisotropy_clamp: 16,
            ..default()
        });
    })
}

/// The icons on the action row.
///
/// Drawn from maths rather than loaded, so the actions need no image assets and
/// all four are guaranteed to share one frame and one visual weight. Each is
/// described inside a -1..1 square.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Icon {
    Play,
    Details,
    Settings,
    Favourite,
}

impl Icon {
    /// Whether the icon covers a point of its -1..1 square.
    pub(crate) fn contains(self, u: f32, v: f32) -> bool {
        match self {
            // A right-pointing triangle, centred on its own area.
            Icon::Play => in_polygon(u, v, &[(-0.52, -0.74), (0.72, 0.0), (-0.52, 0.74)]),
            Icon::Details => {
                // An info mark: a ring with a dot and a stem inside it. The dot
                // and the stem are deliberately fat: at 20 px on screen a 2.4 px
                // dot is a smudge, and these shapes have to survive that.
                let radius = (u * u + v * v).sqrt();
                let dot = u * u + (v + 0.36) * (v + 0.36) <= 0.028;
                let stem = u.abs() <= 0.14 && (-0.06..=0.46).contains(&v);
                (0.64..=0.88).contains(&radius) || dot || stem
            }
            Icon::Settings => {
                // A gear, four teeth rather than eight. Eight teeth around a
                // 20 px icon is four pixels per tooth and gap together, which
                // reads as a knobbly ring rather than a gear; four of them land
                // at about eight pixels each and survive the downscale.
                let radius = (u * u + v * v).sqrt();
                let tooth = (v.atan2(u) * 4.0).sin().abs() > 0.42;
                radius <= 0.40 || (tooth && (0.54..=0.88).contains(&radius))
            }
            // A five-pointed star.
            Icon::Favourite => in_polygon(u, v, &star_points(0.95, 0.42)),
        }
    }
}

/// The even-odd rule: a point is inside a polygon if a ray from it crosses the
/// outline an odd number of times. Used for the triangle and the star, whose
/// shapes are a list of corners rather than a distance from the middle.
pub(crate) fn in_polygon(u: f32, v: f32, corners: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut previous = corners[corners.len() - 1];
    for &corner in corners {
        let (x0, y0) = previous;
        let (x1, y1) = corner;
        if (y0 > v) != (y1 > v) && u < (x1 - x0) * (v - y0) / (y1 - y0) + x0 {
            inside = !inside;
        }
        previous = corner;
    }
    inside
}

/// The ten corners of a five-pointed star, point upwards.
pub(crate) fn star_points(outer: f32, inner: f32) -> [(f32, f32); 10] {
    let mut corners = [(0.0, 0.0); 10];
    for (corner_number, corner) in corners.iter_mut().enumerate() {
        let radius = if corner_number % 2 == 0 { outer } else { inner };
        let angle = -PI / 2.0 + corner_number as f32 * PI / 5.0;
        *corner = (radius * angle.cos(), radius * angle.sin());
    }
    corners
}

/// A sampler that filters smoothly, for every texture drawn at one size and
/// shown at another.
///
/// Bevy's default sampler is *nearest*, which throws away the anti-aliasing
/// `icon_texture` pays for (four samples per pixel) and bands a gradient. The
/// sleeves already ask for linear filtering for the same reason.
pub(crate) fn smooth_sampler() -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    })
}

/// One icon as a square white mask with an alpha channel.
///
/// Drawn at 64 px and shown at [`ICON_SIZE`], 32: the shape is maths rather than a
/// picture, so the extra texels are anti-aliasing to throw away rather than detail
/// to lose. It was 32 px when the icons were shown at 18, and doubling both keeps
/// the ratio between what is drawn and what is seen.
/// Where one action's icon lives, relative to `assets/`.
///
/// PNGs, sitting beside the SVGs they came from: `scripts/rasterise_icons.py`
/// draws them, because Bevy has no SVG loader. The file names are the SVGs' own, so
/// replacing an icon is a matter of dropping a new SVG in beside the old one and
/// running that script — no code change, since the mapping below is by action.
pub(crate) fn icon_asset(icon: Icon) -> &'static str {
    match icon {
        Icon::Play => "textures/icons/play.png",
        Icon::Details => "textures/icons/info.png",
        Icon::Settings => "textures/icons/settings.png",
        Icon::Favourite => "textures/icons/star.png",
    }
}

/// No longer drawn: the action row loads [`icon_asset`] instead, because the icons
/// are the project's own files now rather than shapes from maths. Kept because the
/// tests still check the shapes this draws — they are four different bits of
/// geometry, and the tests are what notice if one of them comes out as a blob — and
/// because it is the fallback if a file ever goes missing.
#[allow(dead_code)]
pub(crate) fn icon_texture(icon: Icon) -> Image {
    pub(crate) const SIZE: u32 = 64;
    let mut data = vec![0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            // Four samples per pixel: the shapes are drawn from maths, so this
            // is what keeps their edges from looking like staircases.
            let mut covered = 0.0f32;
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let u = (x as f32 + ox) / SIZE as f32 * 2.0 - 1.0;
                let v = (y as f32 + oy) / SIZE as f32 * 2.0 - 1.0;
                if icon.contains(u, v) {
                    covered += 0.25;
                }
            }
            let pixel = ((y * SIZE + x) * 4) as usize;
            data[pixel..pixel + 3].fill(255);
            data[pixel + 3] = (covered * 255.0).round() as u8;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}

/// The mark in each of the detail panel's chips: a small diamond, drawn from maths the way
/// the icons were, so that a chip needs no file of its own.
pub(crate) fn diamond_texture() -> Image {
    /// Big enough that the downscale to [`CHIP_GLYPH`] keeps a clean edge.
    pub(crate) const SIZE: u32 = 32;
    let mut data = vec![0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            // Four samples per pixel, as the icons are drawn: these shapes come from maths,
            // and this is what keeps their edges off the staircase.
            let mut covered = 0.0f32;
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let u = (x as f32 + ox) / SIZE as f32 * 2.0 - 1.0;
                let v = (y as f32 + oy) / SIZE as f32 * 2.0 - 1.0;
                // A square stood on its corner: a point is inside it while the distance
                // along both axes together is inside the diamond's own.
                if u.abs() + v.abs() <= 0.86 {
                    covered += 0.25;
                }
            }
            let pixel = ((y * SIZE + x) * 4) as usize;
            data[pixel..pixel + 3].fill(255);
            data[pixel + 3] = (covered * 255.0).round() as u8;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}

/// The Play button's face: a pill with a radial gradient on it, and its rim drawn in.
///
/// A picture rather than a fill, for two reasons. Bevy's UI has no gradient, so the light has
/// to be baked; and the rim is baked too, because a border the layout draws is a rectangle
/// around a pill. The texture is the width a button is at 16:9 and is sliced at its two ends,
/// so those keep their round shape however wide the panel makes the button.
pub(crate) fn play_face_texture() -> Image {
    const W: u32 = 512;
    const H: u32 = 128;

    /// Distance to a capsule's edge — negative inside it — which is the pill's shape.
    fn capsule(x: f32, y: f32, w: f32, h: f32) -> f32 {
        let half = h * 0.5;
        let centre = x.clamp(half, w - half);
        ((x - centre).powi(2) + (y - half).powi(2)).sqrt() - half
    }

    let mut data = vec![0u8; (W * H * 4) as usize];
    // Lit near the top of the pill, deep at its foot, and the rim in a light of its own.
    let lit = [0.66f32, 0.84, 1.0];
    let deep = [0.06f32, 0.24, 0.78];
    let rim = [0.86f32, 0.94, 1.0];

    for y in 0..H {
        for x in 0..W {
            // Four samples per pixel, as everything drawn from maths here is: it is what keeps
            // the pill's curved ends off the staircase.
            let mut colour = [0.0f32; 3];
            let mut covered = 0.0f32;
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let px = x as f32 + ox;
                let py = y as f32 + oy;
                let edge = capsule(px, py, W as f32, H as f32);
                if edge > 0.0 {
                    continue;
                }
                // The last two and a half pixels are the rim.
                let (from, to) = if edge > -2.5 {
                    (rim, rim)
                } else {
                    // The gradient: radial, from a point a third of the way up the pill,
                    // measured in the pill's own proportions so that it follows its shape.
                    (lit, deep)
                };
                let t = ((px / W as f32 - 0.5) * 1.15)
                    .hypot((py / H as f32 - 0.30) * 1.7)
                    .clamp(0.0, 1.0)
                    .powf(0.85);
                for channel in 0..3 {
                    colour[channel] += from[channel] + (to[channel] - from[channel]) * t;
                }
                covered += 0.25;
            }
            let pixel = ((y * W + x) * 4) as usize;
            if covered > 0.0 {
                for channel in 0..3 {
                    data[pixel + channel] = (colour[channel] / covered * 255.0).round() as u8;
                }
            }
            data[pixel + 3] = (covered * 255.0).round() as u8;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}

/// The radius of the face's round ends, in the texture's own pixels: the slice the picture
/// keeps unstretched at each end, so the pill stays a pill however wide the button is.
pub(crate) const PLAY_FACE_RADIUS: f32 = 64.0;

/// The glow behind the Play button: one smooth falloff rather than a stack of rings.
///
/// The rings it replaces were four hard steps outwards, which is a visible band per step at any
/// size. This is a picture of the same idea with eight bits of alpha spent over forty-odd
/// pixels, so there is no step for the eye to find — which is also why it can be faint without
/// looking dirty: a faint stepped glow shows its steps.
pub(crate) fn play_glow_texture() -> Image {
    const W: u32 = 256;
    const H: u32 = 128;
    let mut data = vec![0u8; (W * H * 4) as usize];

    for y in 0..H {
        for x in 0..W {
            // Elliptical, so that the falloff follows a pill rather than a circle, and taken to
            // nothing at the texture's own edge so there is no border to it either.
            let dx = (x as f32 + 0.5) / W as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / H as f32 * 2.0 - 1.0;
            let radius = (dx * dx * 0.72 + dy * dy).sqrt().clamp(0.0, 1.0);
            let falloff = (1.0 - radius).powf(2.1);
            let pixel = ((y * W + x) * 4) as usize;
            data[pixel..pixel + 3].fill(255);
            data[pixel + 3] = (falloff * 255.0).round() as u8;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}

/// The soft shadow the title card sits on: one dark field behind the title, the
/// description and the action row.
///
/// Bevy's UI has no gradient, so a panel behind the words is either a hard rectangle —
/// which reads as a card floating over the artwork rather than as the room going dark —
/// or it is baked, the way the Play button's face and glow are. This is the bake: a field of
/// `SCRIM_INK`, solid across a wide, short middle and fading to nothing over a long run
/// before every edge, so there is no boundary to find. Stretched over the block — see
/// `HUD_SCRIM_WIDTH` and `HUD_SCRIM_HEIGHT` — the solid middle carries the title, the
/// description and the action row, and the fade falls on the artwork either side. Its
/// opacity is `SCRIM_ALPHA`.
pub(crate) fn hud_scrim_texture() -> Image {
    const W: u32 = 256;
    const H: u32 = 160;
    // The scrim's own colour, `SCRIM_INK` in eight bits: (2, 3, 10).
    let ink: [f32; 3] = [2.0 / 255.0, 3.0 / 255.0, 10.0 / 255.0];
    let mut data = vec![0u8; (W * H * 4) as usize];

    // A smooth ramp: 1 while `t` is inside `core`, 0 out at the edge (`t` of 1), Hermite
    // between — the same curve the smoothsteps everywhere else in the app are made of.
    let falloff = |t: f32, core: f32| {
        let s = ((1.0 - t) / (1.0 - core)).clamp(0.0, 1.0);
        s * s * (3.0 - 2.0 * s)
    };

    for y in 0..H {
        for x in 0..W {
            let u = (x as f32 + 0.5) / W as f32 * 2.0 - 1.0;
            let v = (y as f32 + 0.5) / H as f32 * 2.0 - 1.0;
            // Radial: an ellipse inscribed in the block, solid to only half its radius and
            // fading over the whole of the rest — most of the shadow is the fade, which is
            // what makes it soft. A shadow the words sit in the middle of rather than a band:
            // the block's corners lie outside the ellipse, where the ramp has already reached
            // nothing, so they stay clear instead of darkening.
            let d = (u * u + v * v).sqrt();
            let alpha = falloff(d, 0.38);
            let px = ((y * W + x) * 4) as usize;
            for channel in 0..3 {
                data[px + channel] = (ink[channel] * 255.0).round() as u8;
            }
            data[px + 3] = (alpha * 255.0).round() as u8;
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}

/// The outline round one icon: the same shape as [`icon_texture`], grown by
/// [`ICON_OUTLINE_PX`] on every side.
///
/// Drawn into a texture the size of the box the icon will be shown in, with the
/// shape shrunk to the icon's own size inside it, so the outline reaches the edge
/// of its texture and no further. The icons are masks drawn from maths, which is
/// what makes this cheap: no second render pass and no shader, just the same
/// `contains` asked about nine points — the pixel and eight around it — instead
/// of one.
/// No longer drawn: the icons have a soft shadow behind them instead of a stroke
/// around them, so the grown mask this builds is unused. Kept rather than deleted
/// because the shape it grows is the only thing that knows how the outline is
/// meant to sit relative to the icon, and because this is a fresh decision that
/// may yet go back.
#[allow(dead_code)]
pub(crate) fn icon_outline_texture(icon: Icon) -> Image {
    pub(crate) const SIZE: u32 = 64;
    // The box the outline is shown in, and so how much smaller the shape has to
    // be drawn inside it to leave room for the growth.
    let shown = ICON_SIZE + 2.0 * ICON_OUTLINE_PX;
    let shrunk = shown / ICON_SIZE;
    // The radius of the disc of samples, in this texture's -1..1 units.
    let radius = ICON_OUTLINE_PX * 2.0 / shown;
    let mut data = vec![0u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
            let v = (y as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;

            // This pixel, and eight more on a ring round it: the outline is the
            // union of the shape and those eight copies of it, which is what
            // grows it. A union rather than an average — averaging the samples
            // gave a rim that faded out instead of a stroke, and it is the shape's
            // own anti-aliased edge, drawn on top of this, that keeps the inner
            // boundary smooth.
            // The ring the shape is grown by. Symmetric, because a stroke has to
            // reach equally in every direction — unlike the shadow the interface
            // uses now, which falls one way.
            const RING: [(f32, f32); 8] = [
                (-1.0, 0.0),
                (1.0, 0.0),
                (0.0, -1.0),
                (0.0, 1.0),
                (-0.7, -0.7),
                (0.7, -0.7),
                (-0.7, 0.7),
                (0.7, 0.7),
            ];
            let mut covered = icon.contains(u * shrunk, v * shrunk);
            for (ox, oy) in RING {
                covered |= icon.contains((u + ox * radius) * shrunk, (v + oy * radius) * shrunk);
            }

            let index = ((y * SIZE + x) * 4) as usize;
            // White, like the icon: the colour comes from the node's tint.
            data[index..index + 3].fill(255);
            data[index + 3] = if covered { 255 } else { 0 };
        }
    }

    let mut image = Image::new(
        Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}
/// A blank sleeve for a game with no artwork yet.
///
/// One picture for every scanned game: a single dark card, so the case catches the
/// light as a surface rather than reading as a hole in the row. The artwork and
/// metadata that will replace it are fetched later; the title id is drawn by the title
/// card, not baked in here.
pub(crate) fn blank_cover_texture() -> Image {
    const W: u32 = 64;
    const H: u32 = 64;
    // The card's own colour: the dark grey the two-tone blank used for its face, now
    // across the whole card. Dark, so it does not compete with the words on the title
    // card, and single, so it does not read as a printed sleeve that has no art.
    const INK: [f32; 3] = [0.10, 0.11, 0.15];
    let mut data = vec![0u8; (W * H * 4) as usize];

    for pixel in data.as_chunks_mut::<4>().0 {
        for channel in 0..3 {
            pixel[channel] = (INK[channel] * 255.0).round() as u8;
        }
        pixel[3] = 255;
    }

    let mut image = Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = smooth_sampler();
    image
}
