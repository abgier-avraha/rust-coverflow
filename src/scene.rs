//! The camera, the lights and the floor, and the interface over them.
//!
//! The backdrop the cases sit in front of is its own module: see `backdrop`.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::core_pipeline::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};
use bevy::core_pipeline::fxaa::{Fxaa, Sensitivity};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::{
    CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster, NotShadowReceiver,
};
use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::camera::{PerspectiveProjection, Projection};
use bevy::render::render_resource::Face;
use bevy::ui::widget::NodeImageMode;
use bevy::window::PrimaryWindow;

use crate::cli::*;
use crate::debug::*;
use crate::gamecube::*;
use crate::hud::*;
use crate::library::*;
use crate::outline::*;
use crate::prompts::*;
use crate::row::*;
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
use crate::scanner::*;
use crate::theme::*;

/// Spawn the case row, lighting, a floor and the camera.
/// One material the fade touches: the handle, the opacity it was built with, and the
/// glow it was built with.
///
/// The glow has to be scaled with the opacity, or a material whose light comes from
/// its emissive term does not fade at all — alpha affects what a surface *reflects*,
/// not what it *emits*. The outline is exactly that: a black surface with the accent
/// in its emissive, so scaling its alpha alone left a bright stroke hanging over a
/// row that had gone.
pub(crate) struct FadedInk {
    pub(crate) handle: Handle<StandardMaterial>,
    /// The opacity the material was built with, as a fraction of full.
    pub(crate) ink: f32,
    /// The glow it was built with, at full strength — or `None` for a material whose
    /// emissive is not the fade's to write.
    ///
    /// The cases need the `None`. Their sleeve's emissive carries the selection's lift,
    /// written by `layout_cases`; scaling it to nothing here would erase that lift every
    /// time a switch touched the row.
    pub(crate) glow: Option<LinearRgba>,
}

/// The materials a row is drawn with, and their own opacity before a switch scales
/// it: what there is to fade.
///
/// A resource rather than a component on each case, because the fade is a property
/// of the row — one number for the whole thing — and the row is built and thrown
/// away as a whole.
#[derive(Resource, Default)]
pub(crate) struct RowFade {
    pub(crate) inks: Vec<FadedInk>,
}

/// Everything every console will need, loaded at startup rather than when a switch
/// asks for it.
///
/// A switch builds its row on the frame the key is pressed, and a sleeve that has
/// not been read yet is decoded and uploaded then — thirteen megabytes of scans,
/// in the middle of the transition, which is what the stutter on a switch was. This
/// starts that reading while the first row is settling. The handles are kept
/// because an asset with no handle left is unloaded again.
#[derive(Resource, Default)]
pub(crate) struct Preloaded(
    // Nothing reads these. They are the point of the resource: an asset with no
    // handle left is unloaded again, so the handles have to outlive the load.
    #[allow(dead_code)] pub(crate) Vec<Handle<Image>>,
);

/// Scale the row's materials by the switch's fade.
///
/// Nothing is written once the row is settled and at full strength: the materials
/// are already there, and rewriting them every frame would be dirtying thirty
/// materials to no effect.
pub(crate) fn fade_row(
    switching: Res<ConsoleSwitch>,
    fade: Res<RowFade>,
    mut applied: Local<bool>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let alpha = switching.row_alpha();
    if alpha >= 1.0 && *applied {
        return;
    }
    *applied = alpha >= 1.0;

    for entry in &fade.inks {
        if let Some(material) = materials.get_mut(&entry.handle) {
            material.base_color = material.base_color.with_alpha(entry.ink * alpha);
            // And the glow, for the materials that light themselves. This is the line
            // that was missing: the outline's layers are black surfaces carrying the
            // accent in their emissive, so scaling their alpha alone did nothing
            // visible and the stroke hung there at full brightness over a row that had
            // already gone.
            if let Some(glow) = entry.glow {
                material.emissive = glow * alpha;
            }
        }
    }
}
/// Which console's row is on screen.
#[derive(Resource, Default)]
pub(crate) struct Row {
    pub(crate) console: usize,
}

/// Build one console's row: its cases, their floor reflections and the outline.
///
/// Everything here is per console — the sleeves, their panel boundaries, the
/// case's measurements, the reflection's materials — which is why a switch builds
/// the row afresh rather than sliding one into place. It costs a few milliseconds
/// per switch, and buys something worth more: not one of the systems that pick a
/// case out by index has to know which console's row it is looking at.
///
/// `lift` is how far above its place the row starts, which is what the switch's
/// transition is made of — a row built in place would have nothing to show.
pub(crate) fn spawn_library(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    asset_server: &AssetServer,
    blank: &Handle<Image>,
    shelf: &Shelf,
    cover_layout: &[Vec<Cover>],
    console: usize,
    selection: usize,
    lift: f32,
) -> Vec<FadedInk> {
    let library = &CONSOLES[console % CONSOLES.len()];
    let games = shelf.games(console);
    let case = CaseMeshes::build(meshes, &cover_layout[console % cover_layout.len()]);
    info!(
        "{}: a row of {} cases ({})",
        library.slug,
        games.len(),
        library.name
    );

    // One set of materials per case, shared with that case's floor reflection.
    // Everything is double sided because the mirrored copy has a negative Y
    // scale, which flips the winding order.
    let mut per_case = Vec::with_capacity(games.len());
    for game in games {
        let plastic = materials.add(StandardMaterial {
            base_color: Color::srgb(0.22, 0.23, 0.26),
            perceptual_roughness: 0.13,
            reflectance: 0.82,
            // Blended so a switch can fade the whole row, and culled to its outside.
            //
            // Culling is what makes the blend legal: a blend writes no depth, so without
            // it the inside of the shell is drawn over the sleeve it wraps. The floor
            // reflections have always been culled for this reason, and at `Face::Front`
            // because mirroring reverses their winding. A case is not mirrored, so this
            // is `Back`.
            alpha_mode: AlphaMode::Blend,
            cull_mode: Some(Face::Back),
            double_sided: false,
            ..default()
        });
        // Every case carries its own scanned sleeve. A sleeve is a glossy print, not a
        // sheet of paper, so it is no longer roughened to within an inch of matte: the
        // specular rolling across it as the row turns is what makes the artwork read as a
        // case rather than as a decal laid on one. Kept well clear of mirror-smooth and well
        // under the shell's reflectance, though — taken fully glossy, the middle of the row
        // washed out, so this is the shine without the veil.
        let art_material = materials.add(StandardMaterial {
            base_color_texture: Some(match &game.sleeve {
                Some(path) => load_art(asset_server, path),
                // A scanned game has no artwork yet: a blank card rather than no
                // texture, which would draw the material's white base colour.
                None => blank.clone(),
            }),
            perceptual_roughness: 0.42,
            reflectance: 0.24,
            // Blended, so the sleeve fades with the row, and not culled: it is a set of
            // panels lying on the case's faces rather than a closed box, and
            // `double_sided` is what gives the panels facing away the right lighting.
            //
            // This is the material that used to lose its artwork when blended — it
            // rendered as its own base colour, white, under every culling setting. The
            // reflection's copy of the same mesh, blended from the same texture, had
            // always drawn its artwork, and the one structural difference between the two
            // meshes was that the reflection's carried vertex colours. Both carry them
            // now (`vertex_coloured`), same geometry and same UVs.
            alpha_mode: AlphaMode::Blend,
            double_sided: true,
            // The tie-breaker with the shell it shares a translation with, and its sign
            // matters: the transparent phase sorts on view-space Z, which is *negative*
            // in front of the camera, and the smallest value is drawn first. A positive
            // bias therefore brings the sleeve nearer and draws it *after* the shell,
            // which is what puts the artwork on top. A negative one — this was -0.02, and
            // -1.0 before that — pushed the sleeve behind the shell, and the shell's
            // blend painted over the artwork. While the cases were opaque, depth writes
            // hid the mistake.
            depth_bias: 0.02,
            ..default()
        });
        // The reflection's pair differ from those two in how they take
        // transparency: `Blend`, because a fade is a gradient and a dithered alpha
        // only has as many levels as the frame has MSAA samples; and `Face::Front`
        // culled, because a blend does not write depth, so without culling both
        // faces of the mirrored box are drawn and the row reads as cases turned
        // inside out. The mirrored copy's winding is already reversed, so culling
        // the front is what keeps the outside of the case and drops what is behind.
        let mut plastic_reflection = materials.get(&plastic).cloned().unwrap_or_default();
        plastic_reflection.alpha_mode = AlphaMode::Blend;
        plastic_reflection.cull_mode = Some(Face::Front);
        let plastic_reflection = materials.add(plastic_reflection);

        let mut art_reflection = materials.get(&art_material).cloned().unwrap_or_default();
        art_reflection.alpha_mode = AlphaMode::Blend;
        // The sleeve is `double_sided` on the case, and must not be here.
        //
        // Mirroring reverses the winding, so the panels the camera sees from the floor are
        // *back* faces. Double-sided, the shader flips the normal on a back face — which
        // un-mirrors it, and lights the reflection as if it were the case itself rather than
        // the case's mirror: the highlight sits at the top of the reflection, where the real
        // case's highlight is, instead of at the bottom where the mirror of it is. Culled to
        // `Back` the mirrored panels are kept and their normals are left alone, so the
        // reflection is a mirror of the case's shading as well as of its shape.
        art_reflection.cull_mode = Some(Face::Front);
        // Bevy sorts the transparent phase by view-space Z, and a case's sleeve and
        // shell are children of the same parent, so they tie. A positive bias is what
        // draws the sleeve after its shell — see the note on the case's own sleeve.
        art_reflection.depth_bias = 0.02;
        let art_reflection = materials.add(art_reflection);

        per_case.push(CaseMaterials {
            plastic,
            art: art_material,
            plastic_reflection,
            art_reflection,
        });
    }

    // Every material the row is drawn with, so the whole row can fade — the cases, and
    // the reflections, which carry the fade in their vertex colours as well so a fading
    // case has a fading image of itself in the floor.
    let mut inks: Vec<FadedInk> = Vec::new();
    for case_materials in &per_case {
        for handle in [
            &case_materials.plastic,
            &case_materials.art,
            &case_materials.plastic_reflection,
            &case_materials.art_reflection,
        ] {
            inks.push(FadedInk {
                handle: handle.clone(),
                ink: 1.0,
                // Nothing here lights itself. The reflections are dark, and the case's
                // sleeve carries the selection's lift, which is not the fade's to write.
                glow: None,
            });
        }
    }

    // Each case, and then its mirror image in the floor. Walking the materials rather than
    // counting to the library's length and indexing: there is one of them per game and they are
    // built together, so the count and the index were saying the same thing twice.
    for reflection in [false, true] {
        for (index, materials) in per_case.iter().enumerate() {
            spawn_case(
                commands,
                &case,
                materials,
                console,
                library.case,
                selection,
                index,
                reflection,
                lift,
            );
        }
    }

    // The outline round the selection, a layer at a time: the shell's own mesh
    // grown by its share of the outline's width with its front faces culled, so
    // only the rim poking past the case survives. `track_case_outline` moves them
    // onto whichever case is selected, so the rims follow its silhouette as it is
    // turned. The four layers share a translation, so Bevy's sort ties them: the
    // bias below grows more negative with how far out a layer reaches, which puts
    // the widest first — the order `outline_coverage` assumes.
    for layer in OUTLINE_LAYERS {
        let mut material = outline_material(layer.fade);
        // Negative, so the widest layer is the *farthest* in the sort and is drawn
        // first, with each narrower layer painting over it. The sign matters for the same
        // reason it does on the sleeve: view-space Z is negative in front of the camera
        // and the smallest value is drawn first, so a positive bias puts a layer in front
        // of the case. That was invisible while the cases were opaque — depth hid it —
        // and it is what painted the selected case white the moment they were blended.
        material.depth_bias = -layer.of * 0.02;
        let material = materials.add(material);
        inks.push(FadedInk {
            handle: material.clone(),
            ink: layer.fade,
            glow: Some(OUTLINE_EMISSIVE),
        });
        commands.spawn((
            Mesh3d(case.shell.clone()),
            MeshMaterial3d(material),
            Transform::default(),
            CaseOutline { of: layer.of },
            OfConsole(console),
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }

    // The row's materials, whole and in order, for the detail view: it fades one case
    // out of the row, and the fade's own list above is exactly what throws that away.
    commands.insert_resource(RowMaterials(per_case));

    inks
}

/// Move to another console: take the old row away, build the new one, and start
/// its transition.
pub(crate) fn switch_console(
    mut commands: Commands,
    time: Res<Time>,
    mut selection: ResMut<Selection>,
    mut cover: ResMut<CoverRotation>,
    mut memory: ResMut<RememberedSelection>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    blank: Res<BlankCover>,
    mut row: ResMut<Row>,
    mut switching: ResMut<ConsoleSwitch>,
    mut fade: ResMut<RowFade>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    cover_layout: Res<CoverLayout>,
    old: Query<Entity, With<OfConsole>>,
) {
    // The row that is leaving has to be given its time: nothing is rebuilt until
    // it is out of the frame, or there would be nothing left to watch leave.
    // `advance` runs every frame either way, so the arriving row keeps moving.
    let leaving_finished = switching.advance(time.delta_secs());
    if !leaving_finished || console.0 == row.console {
        return;
    }

    // The row on screen has gone, so this is where the library changes hands — not
    // at the keypress. The selection is recorded against the console being left and
    // restored for the one arriving, and the cover goes back to facing front, all of
    // it here so that neither row is ever laid out around a selection that has
    // already moved. Doing it at the keypress slid the outgoing row sideways as it
    // left, which is what a switch between two consoles at different places in their
    // libraries looked like.
    memory.0[row.console] = selection.index;
    selection.index = remembered_index(memory.0[console.0], shelf.count(console.0));
    cover.reset();

    // The badge goes with the row: it names the console, so the old one is wrong
    // the moment the console changes. It is rebuilt below rather than despawned
    // and left off, because `spawn_badge` is the only thing that knows how to put
    // one up.
    for entity in &old {
        commands.entity(entity).despawn_recursive();
    }

    let inks = spawn_library(
        &mut commands,
        &mut meshes,
        &mut materials,
        &asset_server,
        &blank.0,
        &shelf,
        &cover_layout.0,
        console.0,
        selection.index,
        switching.lift(),
    );
    // The new row's materials, for the fade to scale. The old row's went with it,
    // so there is nothing left over being faded.
    fade.inks = inks;
    spawn_badge(
        &mut commands,
        &asset_server,
        asset_server.load(FONT_REGULAR),
        console.0,
    );
    row.console = console.0;
}

/// Take the background scan's messages: the shelf once the scan is done, and each
/// cover as it lands.
///
/// A cover is written into the row's own material rather than rebuilding the row: the
/// case is already standing, and the picture appears when the file it points at is
/// there — the asset server loads it asynchronously. The shelf is written too, so a
/// cover fetched while one console is on screen is still there after a switch.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn receive_library_loads(
    loads: Res<LibraryLoads>,
    mut shelf: ResMut<Shelf>,
    mut generation: ResMut<ShelfGeneration>,
    console: Res<CurrentConsole>,
    row_materials: Res<RowMaterials>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
) {
    let Ok(receiver) = loads.0.lock() else {
        return;
    };
    while let Ok(load) = receiver.try_recv() {
        match load {
            LibraryLoad::Scanned(scanned) => {
                // The row is rebuilt around it by `rebuild_scanned_shelf`.
                *shelf = scanned;
                generation.0 = generation.0.wrapping_add(1);
            }
            LibraryLoad::Cover {
                console: covered,
                index,
                sleeve,
            } => {
                if let Some(game) = shelf.game_mut(covered, index) {
                    game.sleeve = Some(sleeve.clone());
                }
                if covered != console.0 {
                    continue;
                }

                // The row may not have been rebuilt around this shelf yet. The shelf
                // carries the cover now, so a rebuild in this frame picks it up.
                let Some(case) = row_materials.0.get(index) else {
                    continue;
                };
                let art = load_art(&asset_server, &sleeve);
                for handle in [&case.art, &case.art_reflection] {
                    if let Some(material) = materials.get_mut(handle) {
                        material.base_color_texture = Some(art.clone());
                    }
                }
            }
        }
    }
}

/// Rebuild the row when a scan has changed the shelf.
///
/// Covers arrive after the scan and must not rebuild anything — they land on a row
/// that is already standing — so this watches the scan's generation rather than the
/// shelf as a whole. The first frame only records the generation: `setup` has already
/// built the row from this same shelf, which may be the one read out of the scan cache.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub(crate) fn rebuild_scanned_shelf(
    mut commands: Commands,
    mut selection: ResMut<Selection>,
    mut cover: ResMut<CoverRotation>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    mut row: ResMut<Row>,
    switching: Res<ConsoleSwitch>,
    asset_root: Res<AssetRoot>,
    blank: Res<BlankCover>,
    mut cover_layout: ResMut<CoverLayout>,
    mut fade: ResMut<RowFade>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    mut counts: Local<Option<Vec<usize>>>,
    old: Query<Entity, With<OfConsole>>,
) {
    let now: Vec<usize> = (0..CONSOLES.len())
        .map(|console| shelf.count(console))
        .collect();

    // A switch is itself about to rebuild the row, and the two would fight over the
    // same entities. Record what the row will be built from and let the switch do it.
    if switching.moving() {
        *counts = Some(now);
        return;
    }

    let Some(previous) = counts.replace(now.clone()) else {
        // The first frame: the row on screen was built from this same shelf.
        return;
    };
    if previous == now {
        return;
    }

    for entity in &old {
        commands.entity(entity).despawn_recursive();
    }
    selection.index = remembered_index(selection.index, shelf.count(console.0));
    cover.reset();

    // The resource the switch will read on the way to the other console: it has to be
    // the layout for this shelf, or a switch would index a shorter list of boundaries
    // than the row has cases.
    *cover_layout = CoverLayout(load_cover_layout(asset_root.0.as_deref(), &shelf));
    let inks = spawn_library(
        &mut commands,
        &mut meshes,
        &mut materials,
        &asset_server,
        &blank.0,
        &shelf,
        &cover_layout.0,
        console.0,
        selection.index,
        0.0,
    );
    fade.inks = inks;
    row.console = console.0;
    spawn_badge(
        &mut commands,
        &asset_server,
        asset_server.load(FONT_REGULAR),
        console.0,
    );
}

/// The platform badge, top-left: the console's own artwork, or its name where a
/// console has none, with the key that changes console either side of it. No panel
/// behind it: the interface in concept-art/1.png sits almost directly on the backdrop,
/// and the badge's own pixels measure about (204, 213, 245) with no fill behind them to
/// speak of.
///
/// Rebuilt when the console changes, prompts and all, which is why the prompts' pictures
/// are chosen here: they name the key that takes you off *this* console. A prompt that has
/// just been spawned is repainted by `update_prompts` anyway — see there — so a player
/// holding a pad does not get a keyboard keycap for the frame it arrives on.
pub(crate) fn spawn_badge(
    commands: &mut Commands,
    asset_server: &AssetServer,
    body: Handle<Font>,
    console: usize,
) {
    let library = &CONSOLES[console % CONSOLES.len()];
    // The two prompts are the same two whichever console is showing: they ask to leave it,
    // not to arrive at anything. They are buttons as well as pictures — a click on one does
    // what the key it draws does — which is why they carry `Interaction` like the row's items.
    let prompt = |step: PlatformStep| {
        (
            Button,
            Interaction::default(),
            ImageNode {
                image: prompt_image(
                    asset_server,
                    platform_prompt_path(InputDevice::default(), step).unwrap_or_default(),
                ),
                ..default()
            },
            Node {
                width: Val::Px(PROMPT_SIZE),
                height: Val::Px(PROMPT_SIZE),
                ..default()
            },
            PlatformPrompt(step),
        )
    };

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(HUD_TEXT_INSET),
                left: Val::Px(HUD_TEXT_INSET),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(BADGE_PROMPT_GAP),
                ..default()
            },
            OfConsole(console),
        ))
        .with_children(|badge| {
            badge.spawn(prompt(PlatformStep::Back));

            // The badge's own box: one size for every console, so the prompts either side of
            // it stand in the same place when the console changes. The two logos are
            // different shapes — 168x37 and 167x31 — and a box that fitted each of them
            // would move the prompts by a pixel, which is the sort of thing that reads as
            // the interface twitching.
            badge
                .spawn(Node {
                    width: Val::Px(badge_box().x),
                    height: Val::Px(badge_box().y),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|boxed| match library.badge {
                    Some(Badge {
                        path,
                        width,
                        height,
                    }) => {
                        boxed.spawn((
                            ImageNode {
                                // Linear filtering and mipmaps, through the same loader the
                                // sleeves use: these are 478 and 1781 px pictures drawn at
                                // 168 and 261, and the default nearest filter would make
                                // their edges crawl as the row moves under them.
                                image: load_art(asset_server, path),
                                ..default()
                            },
                            Node {
                                width: Val::Px(width),
                                height: Val::Px(height),
                                ..default()
                            },
                        ));
                    }
                    None => {
                        boxed.spawn((
                            Text::new(library.name),
                            TextFont {
                                font: body,
                                font_size: BADGE_NAME_SIZE,
                                ..default()
                            },
                            TextColor(Color::srgb(0.90, 0.93, 1.0)),
                        ));
                    }
                });

            badge.spawn(prompt(PlatformStep::Forward));
        });
}

/// The box the platform badge is centred in: one size for every console.
///
/// The badge keeps its own file's proportions inside it, so a console's artwork is never
/// stretched — but the box itself is the same for all of them, and the two platform prompts
/// stand either side of the *box* rather than either side of the badge. That is what keeps
/// them still when the console changes: the logos are 168x37 and 167x31, and without a box of
/// one size the buttons would step sideways by a pixel and up or down by six.
///
/// As big as the largest badge, worked out from the badges themselves rather than written
/// down, so a console whose artwork arrives later cannot be squeezed into a number chosen
/// before it existed. Width and height in a `Vec2`. Pure, so a test can hold every badge to
/// it.
pub(crate) fn badge_box() -> Vec2 {
    CONSOLES
        .iter()
        .filter_map(|console| console.badge.as_ref())
        .map(|badge| Vec2::new(badge.width, badge.height))
        .reduce(|biggest, badge| Vec2::new(biggest.x.max(badge.x), biggest.y.max(badge.y)))
        .unwrap_or(Vec2::ZERO)
}

pub(crate) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cover_layout: Res<CoverLayout>,
    console: Res<CurrentConsole>,
    shelf: Res<Shelf>,
    selection: Res<Selection>,
) {
    // The row and everything on it — the cases, their floor reflections and the
    // outline — is per console, so it is built by `spawn_library`: here for the
    // console the app starts on, and again by `switch_console` on the way into
    // another one. `Row` starts on that same console, so the first frame does not
    // throw this row away and build it a second time.
    let switching = ConsoleSwitch::default();
    // Everything the *other* console will need, so that a switch has nothing left
    // to read. The current console's sleeves are asked for again here, which costs
    // a handle clone: the asset server already has them by path.
    let mut preloaded = Vec::new();
    for (index, library) in CONSOLES.iter().enumerate() {
        for game in shelf.games(index) {
            if let Some(path) = &game.sleeve {
                preloaded.push(load_art(&asset_server, path));
            }
        }
        if let Some(badge) = &library.badge {
            preloaded.push(load_art(&asset_server, badge.path));
        }
    }
    commands.insert_resource(Preloaded(preloaded));

    // One blank cover for every scanned game, made here rather than loaded from a
    // file: it is a picture of nothing, and one copy is shared by every case that
    // needs it.
    let blank = images.add(blank_cover_texture());
    commands.insert_resource(BlankCover(blank.clone()));

    let inks = spawn_library(
        &mut commands,
        &mut meshes,
        &mut materials,
        &asset_server,
        &blank,
        &shelf,
        &cover_layout.0,
        console.0,
        selection.index,
        switching.lift(),
    );
    // The fade's list, before the first frame: `main` inits the resource empty for
    // the same reason, so that `fade_row` can run before `setup` has been applied.
    commands.insert_resource(RowFade { inks });

    // How much of the library this window can show. The fan is laid out in world
    // units, so the camera's field of view and the window's aspect decide, not
    // the layout — worth saying out loud, because it is what people expect to
    // change when they resize the window.
    if let Ok(window) = windows.get_single() {
        let aspect = window.width() / window.height().max(1.0);
        let library = console.console();
        let count = shelf.count(console.0);
        info!(
            "a {}x{} window shows {} of the {} {} cases around the selection (aspect {aspect:.2})",
            window.width(),
            window.height(),
            visible_cases(aspect, count),
            count,
            library.name
        );
    }

    // The row itself is built by `spawn_library` above, from the console's own
    // library: the sleeves, their panel boundaries and the case's measurements are
    // all per console, so nothing here is shared between two of them.
    // Everything below is the scene itself — the lights, the camera and the HUD —
    // and none of it changes with the console.

    // The outline round the selection is per console too — it wears the console's
    // own shell mesh — so `spawn_library` builds it along with the row.

    // Ambient, high and cool but almost neutral. It used to be a saturated blue
    // at (0.42, 0.52, 0.90), and ambient light multiplies the albedo, so a blue
    // that strong was strangling the artwork: measured against its own scan, the
    // selected case carried only 19% of the source's chroma and read as warm grey
    // where the scan is vivid orange. Chroma is the whole point of a printed
    // sleeve, so the tint is now a pale one — still cooler than white, so the
    // unlit sides pick up the room's colour, but no longer a filter over the art.
    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.78, 0.82, 0.94),
        brightness: 40.0,
    });

    // Coarser shadow maps than Bevy's default of 2048. The Gaussian filter works in the
    // map's own texels, so halving the resolution doubles how far it spreads each shadow in
    // the world: this is what makes them soft rather than crisp. It is also where the cost of
    // the two key lights below is repaid — a pair at 1024 costs about the same as one at 2048.
    commands.insert_resource(DirectionalLightShadowMap { size: 1024 });

    // Key light — a *pair* of them, left and right of the front, rather than one. Each case
    // throws its shadow to the side, so a single key put every shadow on one side of the row
    // and the row read as lit from that side. A symmetrical pair, at half the illuminance
    // each so the front is lit exactly as it was, throws two shadows that cross: a case
    // shadows the neighbours on *both* sides, equally, and each shadow is only half-dark
    // where the other key still reaches it. That crossing is the softness as much as the
    // blur is.
    for side in [-1.0f32, 1.0] {
        commands.spawn((
            DirectionalLight {
                illuminance: 2_400.0,
                color: Color::srgb(1.0, 0.98, 0.95),
                shadows_enabled: true,
                ..default()
            },
            CascadeShadowConfigBuilder {
                // One cascade on a phone, two on a desk. Each cascade is another pass over
                // every shadow caster — this scene has four, two lights by two cascades —
                // and measured at 1280×720 the second pair is 0.36 ms of a 6.57 ms frame.
                // The lights are close together and the row is shallow, so the coarser
                // split costs a phone little.
                num_cascades: if MOBILE { 1 } else { 2 },
                first_cascade_far_bound: 6.0,
                maximum_distance: 30.0,
                ..default()
            }
            .build(),
            Transform::from_xyz(4.0 * side, 8.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }

    // A cool rim from behind, which is what makes the case edges glow. Pale
    // rather than saturated, for the same reason as the ambient.
    commands.spawn((
        DirectionalLight {
            illuminance: 3_000.0,
            color: Color::srgb(0.66, 0.78, 1.0),
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(-4.0, 5.0, -7.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // The fill: the third light, and the one that was missing. The key comes from
    // above and the rim from behind, so a case turned to face the floor was lit by
    // nothing but the ambient — a dim, cool wash — and its sleeve read as grey
    // instead of as its own colours. Turning a case by hand is the whole point of
    // this interface, so the artwork has to survive being turned away from the key.
    //
    // From below and in front, which is where a cover turned to face the floor is
    // pointing — and, at about 37 degrees to the front of an upright case, at an
    // angle to *that* too. Both matter: a light nearly tangent to a surface leaves a
    // Fresnel sheen over it rather than lighting it, and a fill moved to sit almost
    // straight underneath was measured washing the sleeve pale — its chroma fell
    // from 90 to 36 — while doing nothing useful for the floor or the backdrop.
    //
    // Nearly white, like the key and unlike the ambient and the rim: a tinted fill
    // is a filter over the artwork, which is the thing being fixed. Dimmer than the
    // key, so the key still decides how the row is modelled.
    commands.spawn((
        DirectionalLight {
            illuminance: 2_000.0,
            color: Color::srgb(1.0, 0.99, 0.98),
            shadows_enabled: false,
            ..default()
        },
        Transform::from_xyz(0.0, -6.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // No sheet over the floor. There was one — a translucent dark plane at
    // `FLOOR_Y`, 42% opaque, covering everything below the floor line — which is
    // what darkened the bottom half of the frame. It was there to dim the mirrored
    // copies of the cases, and the copies are still here, undimmed: they are drawn
    // below the floor and the wave shows behind them.
    //
    // The one thing that mattered about it, for the record, is in
    // `scripts/measure_concept.py`: the reflection in concept-art/1.png comes out
    // at about 0.58 of the case's brightness, which is where the 0.42 came from.

    // Camera low and fairly close, with bloom to make the glow bleed and a
    // shallow depth of field so the cases either side of the selection fall
    // slightly out of focus.
    //
    // The aperture looks absurd because the scene is metre-scale: a 1.9 m case
    // just over 5 m away on a 22.5 mm lens, where a physically sensible f-stop
    // puts the circle of confusion far below one pixel and shows nothing at all.
    // It is really just the strength knob. Measured against the same frame with
    // the effect switched off, 0.35 with the focus on the selected case leaves
    // that case exactly as sharp as before while costing the cases either side
    // 20-35% of their fine detail — the effect lands on the sides, not on the
    // selection. Raise the f-stop for less, lower it for more.
    //
    // `max_depth` reaches past the fan's limit rather than stopping at the row,
    // because the cases past it recede several metres further back.
    let mut camera = commands.spawn((
        Camera3d::default(),
        // Set explicitly, rather than relying on Camera3d's default being the
        // same value: `visible_cases` reads the constant to work out how many
        // cases the window can show, and the two must not drift apart.
        Projection::Perspective(PerspectiveProjection {
            fov: CAMERA_FOV,
            ..default()
        }),
        Camera {
            hdr: true,
            ..default()
        },
        // No tonemapping. Bevy's default, `TonyMcMapface`, is built to keep detail in the
        // shadows — which is exactly wrong for a picture whose dark parts are meant to be
        // dark, and it was lifting the whole backdrop into the washed blue it used to be.
        // Without it the light is what the shader says it is: near black where nothing is
        // lit, white where something is, and saturated blue in between.
        Tonemapping::None,
        // The interface is this camera's, not the backdrop's: on a phone the backdrop has a
        // camera of its own — it paints into a texture — and without saying so, the UI would
        // have two cameras to choose between.
        bevy::ui::IsDefaultUiCamera,
        // Level, looking straight down -Z. Level is what puts the floor line at
        // the height `CAMERA_Y` was solved for; tilting the camera would move it.
        Transform::from_xyz(0.0, CAMERA_Y, CAMERA_Z),
    ));

    // Bloom, additive and thresholded rather than the energy-conserving default — and not
    // on a phone, where it is the single most expensive thing in the frame.
    //
    // `Bloom::NATURAL` scatters *everything* — its threshold is 0.0, so the whole frame
    // contributes to the haze and the dark parts of it stop being dark. Adding a
    // threshold means only the light that is actually bright blooms: the shafts and the
    // floor pool in the shader, the glow round the selection, the panel's rim and the
    // Play button. The low-frequency boost stays low for the same reason — it is what
    // smears a bright thing across the whole frame.
    //
    // What it costs is a chain of twelve full-screen passes. Measured on an M1 Max at
    // 1280×720, uncapped: 1.81 ms of a 6.57 ms frame, 28% of it, and a phone's GPU has a
    // fraction of that fill rate to spend. Off there, the emissive light is still there;
    // what is missing is the bleed.
    if !MOBILE {
        camera.insert(Bloom {
            intensity: 0.26,
            low_frequency_boost: 0.20,
            low_frequency_boost_curvature: 0.90,
            high_pass_frequency: 1.0,
            prefilter: BloomPrefilter {
                threshold: 0.85,
                threshold_softness: 0.45,
            },
            composite_mode: BloomCompositeMode::Additive,
            ..Bloom::NATURAL
        });
    }
    // The sample count, which in Bevy 0.15 is a *component on the camera* rather
    // than a resource: 4x on a desk, where the blended cases and reflections need it — a
    // blend without MSAA keeps a hard, aliased edge — and none at all on a phone.
    //
    // Not 2x on the phone, which is the obvious middle: Vulkan *requires* 1 and 4 and
    // leaves 2 to the driver, so a device without it cannot build the pipeline and the app
    // dies before the first frame. Measured on an M1 Max, 2x is also the worse deal — 0.38
    // ms of a 6.57 ms frame against 4x, where off saves 1.36 — so the safer choice is the
    // faster one too.
    camera.insert(if MOBILE { Msaa::Off } else { Msaa::Sample4 });

    // What stands in for those samples on the phone, and why it has to.
    //
    // Without them, every edge in the 3D scene is a hard yes or no per pixel — and nothing up
    // there holds still. The case in the details view sways by two and a half degrees and turns
    // by one and a third, over five and nine seconds: at a metre and a third from the camera
    // that moves its edges by well under a pixel a frame. So its silhouette lands a hair
    // differently on the pixel grid every frame and its art and its glow crawl; a case that is
    // only swaying reads as a case that is flickering. Its floor reflection is worse, being
    // blended as well as thin. MSAA was covering all of that.
    //
    // FXAA covers it in one full-screen pass rather than a 4x target, which is the trade a
    // phone's fill rate can afford and a desk's has no need of. It runs *after* tonemapping and
    // *before* the interface is drawn — `Node3d::Tonemapping` → `Node3d::Fxaa` → `NodeUi::UiPass`
    // — so the type on the card and the HUD stays as sharp as it was and only the 3D edges are
    // blended.
    //
    // `Medium` rather than the default `High`: enough to take the crawl off a silhouette, not
    // enough to smear the sleeve's own type. Drop to `Low` if the art still looks soft, or raise
    // it if a still frame still shimmers.
    if MOBILE {
        camera.insert(Fxaa {
            edge_threshold: Sensitivity::Medium,
            edge_threshold_min: Sensitivity::Medium,
            ..default()
        });
    }

    // ---------------- HUD, laid out after the concept art ----------------

    // The menu typeface, loaded once and cloned into every text bundle below.
    let body = asset_server.load(FONT_REGULAR);
    let heading = asset_server.load(FONT_BOLD);

    // Platform badge, top-left: the console's own logo, or its name where there is
    // no artwork for one. Its own function because a switch puts a different
    // console's badge up.
    spawn_badge(&mut commands, &asset_server, body.clone(), console.0);

    // Position in the library, top-right, on the badge's text line.
    commands.spawn((
        Text::new(""),
        TextFont {
            font: body.clone(),
            font_size: 20.0,
            ..default()
        },
        // Dimmer than the badge, the way it measures in the concept art
        // (about 178, 193, 227 against the badge's 204, 213, 245).
        TextColor(Color::srgb(0.70, 0.76, 0.89)),
        HudInk(Color::srgb(0.70, 0.76, 0.89)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(HUD_TEXT_INSET),
            right: Val::Px(HUD_MARGIN),
            ..default()
        },
        HudPart::Counter,
    ));

    // The soft shadow the card sits on, baked once and worn by the node below.
    let scrim = images.add(hud_scrim_texture());

    // Title card and the action row, hung under the box art.
    //
    // Anchored from the top rather than the bottom: the cases' floor line is
    // 0.587 of the frame (see `CAMERA_Y`), so a block whose top is at 0.60 sits
    // directly beneath the row of cases, with about 9 px of floor between them at
    // 720. The block is about 0.15 of the frame tall, which puts its title near
    // 0.61 and its action row near 0.71 — well above concept-art/1.png's own row
    // at 0.89-0.93, which is the point: the words belong with the artwork they
    // describe rather than down in the corner. The row keeps its 22 px of space
    // above it, which is what the smaller label size was for.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            top: Val::Percent(65.0),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|panel| {
            // The shadow the words sit on: the panel's first child, so it is drawn behind
            // everything else in the column. Absolute, so it takes no room in the layout, and
            // lifted above the card by the offset and the height — an absolutely positioned
            // child cannot stretch to the card's auto-height, and a node as wide as its parent
            // is not drawn at all, so it is given a fixed size just under the parent's width.
            panel.spawn((
                ImageNode {
                    image: scrim.clone(),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    // Centred on the card: half the panel either way, less half the shadow's
                    // own fixed size, so it stays centred without becoming a fraction of the
                    // frame. Its darkest part lands on the words at any size.
                    left: Val::Percent(50.0),
                    top: Val::Percent(50.0),
                    margin: UiRect {
                        left: Val::Px(-HUD_SCRIM_WIDTH / 2.0),
                        top: Val::Px(-HUD_SCRIM_HEIGHT / 2.8),
                        ..default()
                    },
                    width: Val::Px(HUD_SCRIM_WIDTH),
                    height: Val::Px(HUD_SCRIM_HEIGHT),
                    ..default()
                },
                HudScrim,
            ));

            // The title and the line under it, each with the scrim's own colour
            // as the stroke round the glyphs: this card sits over the reflection
            // of the selected case, and a dark rim round the letters is what
            // separates the two where the reflection is bright.
            //
            // The title's size is measured twice over: concept-art/1.png gives a
            // title block 259 x 28 px of a 1280x720 frame, and "Star Fox
            // Adventures" in Poppins Bold at 25 px measures 258.5 px. At the 30 px
            // this used to be it came out 310 px — 20% wide, and the widest title
            // ("Tiger Woods PGA Tour 2003") 419 px.
            const TITLE_INK: Srgba = Srgba::new(0.94, 0.96, 1.0, 1.0);
            // Dimmer than the title, the way the bottom of the interface measures
            // in the concept art, but still clear of AA over the reflection.
            const META_INK: Srgba = Srgba::new(0.78, 0.83, 0.97, 1.0);
            spawn_card_line(
                panel,
                heading.clone(),
                30.0,
                TITLE_INK,
                SCRIM_INK,
                HudPart::Title,
            );
            spawn_card_line(
                panel,
                body.clone(),
                20.0,
                META_INK,
                SCRIM_INK,
                HudPart::Meta,
            );

            // The action row: four items, evenly spaced, with nothing drawn between
            // them, sitting together in one rounded box.
            //
            // The box is round the *row* and not round each action. That distinction is
            // the whole of it: concept-art/1.png draws the actions as bare label pairs on
            // the scrim, a pill round each one read as four buttons floating over the
            // artwork, and a box behind all four is a tray rather than four buttons —
            // the row still reads as one run of words with one thing around it. Its fill,
            // its hairline and its corner radius are [`ACTION_BOX_INK`] and its
            // neighbours in `theme`, and `fade_hud` takes it away with the rest of the
            // interface when the detail view opens.
            //
            // An item is exactly as wide as what is inside it: a prompt, a gap, the
            // icon and its air if the action has one, a gap, and the label. No fixed
            // width, and so no slack anywhere — which is what makes the row *even*.
            // A box wider than its contents is slack, and slack is uneven by nature:
            // two items whose labels differ in length end up with different amounts of
            // it, and centring them splits the difference between one action's words
            // and the next one's prompt. Measured in a capture of the frame this row
            // used to be: 121 px of air after Play, 113 after Details, 61 after
            // Settings — the longest label had used up almost all of its box.
            //
            // With no slack, `ITEM_GAP` *is* the air between two actions, and the only
            // thing that separates them. It is 24 px against `ITEM_INNER_GAP`'s 10, so
            // the row reads as four groups of words rather than as one run of them.
            //
            // A fixed width was not only slack: it *shrank* what was in it. The same
            // capture: the longest item wants 224 px — "Add to Favorites" measures
            // 129 px at `LABEL_SIZE`, where the 113 px this box was sized for was 14 px
            // Poppins — the box was 210, and flex settled the difference by squeezing
            // the icon's box and drawing the label over the star. The star had 1 px of
            // air on its right and 18 on its left; the words began inside the icon's
            // own box.
            // Tall enough for the tallest ink in the row rather than for the words: the
            // keyboard's Space cap — which is what Play wears — is drawn half again as
            // tall as the letters, and its square is taller than this again, but all of
            // that extra is empty air around a cap the height of its neighbours'.
            const ITEM_HEIGHT: f32 = 48.0;
            // The air between two actions: the row's own `column_gap`, and — the items
            // being exactly as wide as their contents — the whole of the space between
            // one action's words and the next action's prompt.
            const ITEM_GAP: f32 = 24.0;
            // The gap between an item's parts: prompt to icon, and icon to label, or
            // prompt to label for the three actions with no icon. Named rather than
            // written in place because it is the row's other spacing, and the one
            // `ITEM_GAP` has to be read against: less air than this and the four
            // groups close up into one.
            const ITEM_INNER_GAP: f32 = 10.0;
            const LABEL_SIZE: f32 = 18.0;
            // The box an icon and its outline are drawn in: 40 px of icon with
            // `ICON_OUTLINE_PX` of outline on each side of it.
            const ICON_BOX: f32 = ICON_SIZE + 2.0 * ICON_OUTLINE_PX;
            // What an icon adds to the gap on its right, so that it has as much air on
            // one side as on the other.
            //
            // Nothing about the icon is off-centre: `star.png` is 32 px of art shown at
            // `ICON_SIZE`, and its ink starts 1 px in and ends 1 px short, the same on
            // both sides. Its *neighbours* are what differ. A prompt is a 128 px square
            // cut down to `PROMPT_SIZE` — 36 px — and the keycap in it is not centred:
            // `T_F_Key_White.png` has 16 px of air on its left against 11 on its right,
            // because the cap casts a shadow, so at 36 px it brings 4.5 px of air to its
            // left side and 3.1 to its right. On the other side of the icon are words,
            // which start flush — the first glyph's own bearing is under a pixel. Ink to
            // ink, then, the icon had 4.1 px of air on its left and 1.5 on its right;
            // this is the 2.5 px that makes the two the same, to within the fraction of a
            // pixel the words' bearing is.
            const ICON_RIGHT_GAP: f32 = 2.5;
            panel
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(ITEM_GAP),
                        margin: UiRect::top(Val::Px(22.0)),
                        // The air inside the box: between the first prompt and the corner,
                        // and between the tallest ink and the top and bottom edges.
                        padding: UiRect::axes(Val::Px(ACTION_BOX_PAD_X), Val::Px(ACTION_BOX_PAD_Y)),
                        border: UiRect::all(Val::Px(ACTION_BOX_EDGE_PX)),
                        ..default()
                    },
                    BackgroundColor(ACTION_BOX_INK.into()),
                    BorderColor(ACTION_BOX_EDGE.into()),
                    BorderRadius::all(Val::Px(ACTION_BOX_RADIUS)),
                    // So the box can be taken away with the rest of the interface when the
                    // detail view opens — see `fade_hud`.
                    ActionRowBox {
                        fill: ACTION_BOX_INK,
                        edge: ACTION_BOX_EDGE,
                    },
                ))
                .with_children(|row| {
                    for (index, (icon, label)) in ACTIONS.iter().enumerate() {
                        let look = item_look(false, false, false);
                        row.spawn((
                            Button,
                            Action { index },
                            Interaction::default(),
                            Node {
                                height: Val::Px(ITEM_HEIGHT),
                                column_gap: Val::Px(ITEM_INNER_GAP),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                        ))
                        .with_children(|item| {
                            // The hotkey prompt, to the left of everything else: a
                            // keycap or a pad button out of `assets/textures/input`,
                            // swapped for whichever device is in the player's hands
                            // by `update_prompts`. It is spawned with the keyboard's
                            // own prompt already on it, so nothing flashes empty on
                            // the first frame.
                            item.spawn((
                                ImageNode {
                                    image: prompt_image(
                                        &asset_server,
                                        prompt_path(InputDevice::default(), index)
                                            .unwrap_or_default(),
                                    ),
                                    ..default()
                                },
                                Node {
                                    width: Val::Px(prompt_size(InputDevice::default(), index).x),
                                    height: Val::Px(prompt_size(InputDevice::default(), index).y),
                                    ..default()
                                },
                                ActionPrompt(index),
                            ));

                            // The icon, on the actions that wear one — the favourite alone,
                            // see `ACTION_ICONS`. It has a soft shadow behind it: the same
                            // cluster of dim copies the labels get, so a whole item reads as
                            // one thing with one shadow under it. The box is still grown by
                            // `ICON_OUTLINE_PX`, which is now the room the shadow needs rather
                            // than the stroke did.
                            if ACTION_ICONS[index] {
                                item.spawn(Node {
                                    width: Val::Px(ICON_BOX),
                                    height: Val::Px(ICON_BOX),
                                    margin: UiRect::right(Val::Px(ICON_RIGHT_GAP)),
                                    ..default()
                                })
                                .with_children(|icon_box| {
                                    let shadow =
                                        SCRIM_INK.with_alpha(SCRIM_INK.alpha * TEXT_SHADOW_ALPHA);
                                    for (ox, oy) in TEXT_SHADOW_OFFSETS {
                                        icon_box.spawn((
                                            ImageNode {
                                                image: asset_server.load(icon_asset(*icon)),
                                                color: shadow.into(),
                                                ..default()
                                            },
                                            Node {
                                                position_type: PositionType::Absolute,
                                                left: Val::Px(
                                                    ICON_OUTLINE_PX + ox * TEXT_SHADOW_PX,
                                                ),
                                                top: Val::Px(ICON_OUTLINE_PX + oy * TEXT_SHADOW_PX),
                                                width: Val::Px(ICON_SIZE),
                                                height: Val::Px(ICON_SIZE),
                                                ..default()
                                            },
                                            ActionIconOutline(index),
                                        ));
                                    }
                                    icon_box.spawn((
                                        ImageNode {
                                            image: asset_server.load(icon_asset(*icon)),
                                            color: look.ink.into(),
                                            ..default()
                                        },
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: Val::Px(ICON_OUTLINE_PX),
                                            top: Val::Px(ICON_OUTLINE_PX),
                                            width: Val::Px(ICON_SIZE),
                                            height: Val::Px(ICON_SIZE),
                                            ..default()
                                        },
                                        ActionIcon(index),
                                    ));
                                });
                            }

                            // The label, and a soft shadow behind it. Bevy 0.15 has
                            // no blur to soften a shadow with, so it is eight copies
                            // of the same words at low alpha, spread down and to the
                            // right — which is why one label is nine text nodes.
                            //
                            // None of the nine wraps. At "Add to Favorites" the
                            // longest label runs past the room an item has left for
                            // it once the prompt and the icon have taken theirs, and
                            // a label is one line by definition here: an item whose
                            // text runs a little past its own box reads better than
                            // one twice the height of its neighbours.
                            item.spawn(Node::default()).with_children(|words| {
                                let shadow =
                                    SCRIM_INK.with_alpha(SCRIM_INK.alpha * TEXT_SHADOW_ALPHA);
                                for (ox, oy) in TEXT_SHADOW_OFFSETS {
                                    words.spawn((
                                        Text::new(*label),
                                        TextFont {
                                            font: body.clone(),
                                            font_size: LABEL_SIZE,
                                            ..default()
                                        },
                                        TextLayout {
                                            linebreak: LineBreak::NoWrap,
                                            ..default()
                                        },
                                        TextColor(shadow.into()),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: Val::Px(ox * TEXT_SHADOW_PX),
                                            top: Val::Px(oy * TEXT_SHADOW_PX),
                                            ..default()
                                        },
                                        ActionLabelOutline(index),
                                    ));
                                }
                                words.spawn((
                                    Text::new(*label),
                                    TextFont {
                                        font: body.clone(),
                                        font_size: LABEL_SIZE,
                                        ..default()
                                    },
                                    TextLayout {
                                        linebreak: LineBreak::NoWrap,
                                        ..default()
                                    },
                                    TextColor(look.ink.into()),
                                    ActionLabel(index),
                                ));
                            });
                        });
                    }
                });
        });

    // Debug overlay, tucked under the counter so F3 can hide it.
    //
    // Setting no `font` at all selects the FiraMono that Bevy compiles in, which
    // is what a debug readout wants: the columns of numbers line up, the way the
    // padding in `format_debug_text` assumes they will.
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 15.0,
            ..default()
        },
        TextColor(Color::srgb(0.65, 1.0, 0.65)),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(HUD_TEXT_INSET + 32.0),
            right: Val::Px(HUD_MARGIN),
            ..default()
        },
        DebugOverlay,
    ));
}
