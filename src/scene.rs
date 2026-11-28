//! The camera, the lights and the floor, and the interface over them.
//!
//! The backdrop the cases sit in front of is its own module: see `backdrop`.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::core_pipeline::bloom::Bloom;
use bevy::pbr::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::camera::{PerspectiveProjection, Projection};
use bevy::render::render_resource::Face;
use bevy::window::PrimaryWindow;

use crate::cli::*;
use crate::debug::*;
use crate::gamecube::*;
use crate::hud::*;
use crate::library::*;
use crate::outline::*;
use crate::prompts::*;
use crate::row::*;
use crate::theme::*;

/// Spawn the case row, lighting, a floor and the camera.
pub(crate) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
    windows: Query<&Window, With<PrimaryWindow>>,
    wrap_layout: Res<WrapLayout>,
) {
    // The shell and film meshes are shared by every case; the sleeve meshes are
    // one per game, because a sleeve's panel boundaries are baked into its UVs.
    let case = CaseMeshes::build(&mut meshes, &wrap_layout.0);
    commands.insert_resource(case.clone());

    // How much of the library this window can show. The fan is laid out in world
    // units, so the camera's field of view and the window's aspect decide, not
    // the layout — worth saying out loud, because it is what people expect to
    // change when they resize the window.
    if let Ok(window) = windows.get_single() {
        let aspect = window.width() / window.height().max(1.0);
        info!(
            "a {}x{} window shows {} of the {CASE_COUNT} cases around the selection (aspect {aspect:.2})",
            window.width(),
            window.height(),
            visible_cases(aspect)
        );
    }

    // One set of materials per case, shared with that case's floor reflection.
    // Everything is double sided because the mirrored copy has a negative Y
    // scale, which flips the winding order.
    let mut per_case = Vec::with_capacity(CASE_COUNT);
    for game in &GAMES {
        let plastic = materials.add(StandardMaterial {
            base_color: Color::srgb(0.22, 0.23, 0.26),
            perceptual_roughness: 0.18,
            reflectance: 0.7,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        // Every case carries its own scanned sleeve. Rendered as printed paper:
        // a low reflectance and a rough surface, so the specular does not lay a
        // veil of white over the artwork in the middle of the row. Both numbers
        // were pushed further after measuring the result: a white specular lobe
        // over saturated ink is a desaturating filter, and at 0.30 reflectance the
        // selected case was carrying half the chroma of its own scan.
        let art_material = materials.add(StandardMaterial {
            base_color_texture: Some(load_art(&asset_server, &sleeve_asset(game))),
            perceptual_roughness: 0.68,
            reflectance: 0.12,
            cull_mode: None,
            double_sided: true,
            ..default()
        });
        // The reflection wears the same two materials with two changes, and between
        // them they are what make a faded reflection work at all.
        //
        // `Blend`, because a fade is a gradient and alpha-to-coverage is not: a
        // dithered alpha has only as many levels as the frame has MSAA samples, so
        // at 4x it steps through 1.0, 0.75, 0.5, 0.25, 0 — and a ramp from 0.8 to 0
        // loses more than half of itself at the first step, which reads as the
        // reflection going hard-edged a third of the way down. That was tried.
        //
        // `Face::Front`, because blending does not write depth and a closed case
        // seen from outside has two layers to blend: without this its near face and
        // its far face are added together and the row reads as cases turned inside
        // out. The mirrored copy has a negative Y scale, so its triangles are wound
        // the other way round and the faces that were front are now back — culling
        // the front is what keeps the outside of the case and drops what is behind
        // it, leaving one layer for the blend to draw.
        let mut plastic_reflection = materials.get(&plastic).cloned().unwrap_or_default();
        plastic_reflection.alpha_mode = AlphaMode::Blend;
        plastic_reflection.cull_mode = Some(Face::Front);
        let plastic_reflection = materials.add(plastic_reflection);

        let mut art_reflection = materials.get(&art_material).cloned().unwrap_or_default();
        art_reflection.alpha_mode = AlphaMode::Blend;
        art_reflection.cull_mode = Some(Face::Front);
        // Bevy sorts the transparent phase by the *entity's* translation plus its
        // `depth_bias`, not by anything the mesh carries — and a case's sleeve and
        // its shell are children of the same parent, so they come out at exactly the
        // same distance and the order the two are drawn in is a tie. A tie is broken
        // by the order they were pushed, which is not the same every frame, so the
        // blend flipped between sleeve-over-shell and shell-over-sleeve: the
        // reflection flickered. Nudging the sleeve a little nearer pins it drawn
        // last, which is what we want, since the lift that holds the sleeve off the
        // shell already means it is the nearer surface.
        //
        // The number is in the sort key, where it only has to be distinguishable at
        // all (~36m away at the far end of the row), and in the depth offset, where
        // one unit is the smallest difference the depth buffer can hold, so it is
        // invisible in both.
        art_reflection.depth_bias = -1.0;
        let art_reflection = materials.add(art_reflection);

        per_case.push(CaseMaterials {
            plastic,
            art: art_material,
            plastic_reflection,
            art_reflection,
        });
    }

    // Each case, and then its mirror image in the floor.
    for reflection in [false, true] {
        for (index, game) in GAMES.iter().enumerate() {
            spawn_case(
                &mut commands,
                &case,
                &per_case[index],
                index,
                game.title,
                reflection,
            );
        }
    }

    // The outline round the selection, a layer at a time: each one is the shell's
    // own mesh grown by its own share of the outline's width and drawn with its
    // front faces culled, so the only part of it that survives is the rim poking
    // out past the case. Together they are moved onto whichever case is selected
    // each frame (see `track_case_outline`), and it is the case's own silhouette
    // the rims follow — which is what makes the outline look right as the case is
    // turned and tilted, rather than being a border painted on the front of the
    // artwork. [`OUTLINE_LAYERS`] is where the width and the fade are decided.
    for layer in OUTLINE_LAYERS {
        // All four layers sit at the case's own translation, and Bevy's transparent
        // sort keys off the entity's translation rather than anything the mesh
        // carries, so they come out tied — which leaves the back-to-front order the
        // ramp is built on to whatever order they were pushed in, and that is not
        // the same every frame. A bias that grows with how far out the layer reaches
        // puts the widest one first, which is the order `outline_coverage` assumes.
        // A handful of units separates them without being visible in the depth
        // buffer, where the unit is the smallest difference it can hold.
        let mut material = outline_material(layer.fade);
        material.depth_bias = layer.of * 4.0;
        commands.spawn((
            Mesh3d(case.shell.clone()),
            MeshMaterial3d(materials.add(material)),
            Transform::default(),
            CaseOutline { of: layer.of },
            NotShadowCaster,
            NotShadowReceiver,
        ));
    }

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

    // Key light, with cascades tightened for a case-sized scene. Nearly white:
    // this is what carries the artwork's colour and brightness.
    commands.spawn((
        DirectionalLight {
            illuminance: 4_800.0,
            color: Color::srgb(1.0, 0.98, 0.95),
            shadows_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            first_cascade_far_bound: 6.0,
            maximum_distance: 30.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(4.0, 8.0, 6.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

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
    commands.spawn((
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
        Bloom::NATURAL,
        // Level, looking straight down -Z. Level is what puts the floor line at
        // the height `CAMERA_Y` was solved for; tilting the camera would move it.
        Transform::from_xyz(0.0, CAMERA_Y, CAMERA_Z),
    ));

    // ---------------- HUD, laid out after the concept art ----------------

    // The menu typeface, loaded once and cloned into every text bundle below.
    let body = asset_server.load(FONT_REGULAR);
    let heading = asset_server.load(FONT_BOLD);

    // Platform badge, top-left: the console's own logo, in place of its name as
    // text. No panel behind it: the interface in concept-art/1.png sits almost
    // directly on the backdrop, and the badge's own pixels measure about
    // (204, 213, 245) with no fill behind them to speak of.
    //
    // One image, where this was two text nodes. The lockup is set rather than
    // typed, and the mark is the full height of it, which is what leaves the
    // wordmark's own two lines at 12 and 13 px of cap height — smaller than the
    // text they replace, and the price of the mark standing as tall as the badge.
    // It is placed at `HUD_TEXT_INSET` rather than at the margin: the padding the
    // badge used to carry is what that inset is made of, and it is what puts the
    // badge on the same line as the counter on the other side.
    commands.spawn((
        ImageNode {
            // Linear filtering and mipmaps, through the same loader the sleeves
            // use: this is a 478 px picture drawn at 168, and left to the default
            // nearest filter its edges would crawl as the row moves under it.
            image: load_art(&asset_server, PLATFORM_LOGO),
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(HUD_TEXT_INSET),
            left: Val::Px(HUD_TEXT_INSET),
            width: Val::Px(BADGE_LOGO_WIDTH),
            height: Val::Px(BADGE_LOGO_HEIGHT),
            ..default()
        },
    ));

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

            // The action row: four items of one size, evenly spaced, with a
            // hairline rule between each pair. No fill and no rounded box —
            // concept-art/1.png draws the actions as bare icon-and-label pairs on
            // the scrim, divided by vertical rules, and a pill around each one
            // read as four buttons floating over the artwork.
            //
            // One width for all four, with the contents centred in their box, so
            // the icons land at an even pitch instead of drifting with the length
            // of each label, and each item has the same space on its right as on
            // its left — measured to the rules, which sit halfway between two
            // boxes. Centred rather than packed left, which is what had the
            // shortest label sitting hard against one rule and far from the other.
            //
            // The widths are not guesses. 14 px Poppins renders the longest label,
            // "Add to Favorites", at about 113 px — 104.9 px is what it measures at
            // 13 — and an item is that label, the 36 px icon box, the 32 px hotkey
            // prompt and two 10 px gaps: 201 px, so 208 px carries it with the 7 px
            // of slack that keeps the words clear of the icon. The pitch is then
            // 208 + 7.5 + 1 + 7.5 = 224 px, or 0.175 of the frame at 1280 — the row
            // is 880 px of the 1280 wide.
            const ITEM_WIDTH: f32 = 208.0;
            // Tall enough for the icon box rather than for the words: the row's
            // height is the icons' to set, and they are 36 px with the outline.
            const ITEM_HEIGHT: f32 = 38.0;
            const ITEM_GAP: f32 = 7.5;
            const LABEL_SIZE: f32 = 14.0;
            const SEPARATOR_WIDTH: f32 = 1.0;
            const SEPARATOR_HEIGHT: f32 = 20.0;
            // The box an icon and its outline are drawn in: 40 px of icon with
            // `ICON_OUTLINE_PX` of outline on each side of it.
            const ICON_BOX: f32 = ICON_SIZE + 2.0 * ICON_OUTLINE_PX;
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(ITEM_GAP),
                    margin: UiRect::top(Val::Px(22.0)),
                    ..default()
                })
                .with_children(|row| {
                    for (index, (icon, label)) in ACTIONS.iter().enumerate() {
                        if index > 0 {
                            // The rule between two actions: taller than the
                            // labels and much taller than it is wide, so it
                            // reads as a divider rather than a border.
                            row.spawn((
                                Node {
                                    width: Val::Px(SEPARATOR_WIDTH),
                                    height: Val::Px(SEPARATOR_HEIGHT),
                                    ..default()
                                },
                                BackgroundColor(SEPARATOR_INK.into()),
                            ));
                        }

                        let look = item_look(false, false, false);
                        row.spawn((
                            Button,
                            Action { index },
                            Interaction::default(),
                            Node {
                                width: Val::Px(ITEM_WIDTH),
                                height: Val::Px(ITEM_HEIGHT),
                                column_gap: Val::Px(10.0),
                                align_items: AlignItems::Center,
                                // Centred, so an item has the same space on its
                                // right as on its left.
                                justify_content: JustifyContent::Center,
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
                                    image: asset_server.load(
                                        prompt_path(InputDevice::default(), index)
                                            .unwrap_or_default(),
                                    ),
                                    ..default()
                                },
                                Node {
                                    width: Val::Px(PROMPT_SIZE),
                                    height: Val::Px(PROMPT_SIZE),
                                    ..default()
                                },
                                ActionPrompt(index),
                            ));

                            // The icon, with a soft shadow behind it: the same
                            // cluster of dim copies the labels get, so a whole item
                            // reads as one thing with one shadow under it. The box
                            // is still grown by `ICON_OUTLINE_PX`, which is now the
                            // room the shadow needs rather than the stroke did.
                            item.spawn(Node {
                                width: Val::Px(ICON_BOX),
                                height: Val::Px(ICON_BOX),
                                ..default()
                            })
                            .with_children(|icon_box| {
                                let shadow = SCRIM_INK.with_alpha(SCRIM_INK.alpha * TEXT_SHADOW_ALPHA);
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
                                            top: Val::Px(
                                                ICON_OUTLINE_PX + oy * TEXT_SHADOW_PX,
                                            ),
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
                                let shadow = SCRIM_INK.with_alpha(SCRIM_INK.alpha * TEXT_SHADOW_ALPHA);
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


