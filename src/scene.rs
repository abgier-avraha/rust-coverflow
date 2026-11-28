//! The camera, the lights, the floor and the backdrop they sit in.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::bloom::Bloom;
use bevy::pbr::{CascadeShadowConfigBuilder, NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::camera::{PerspectiveProjection, Projection};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::widget::NodeImageMode;
use bevy::window::PrimaryWindow;
use std::f32::consts::PI;

use crate::cli::*;
use crate::debug::*;
use crate::gamecube::*;
use crate::hud::*;
use crate::library::*;
use crate::outline::*;
use crate::row::*;
use crate::theme::*;

/// Spawn the case row, lighting, a floor and the camera.
pub(crate) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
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
        per_case.push((plastic, art_material));
    }

    // Each case, and then its mirror image in the floor.
    for reflection in [false, true] {
        for (index, game) in GAMES.iter().enumerate() {
            spawn_case(
                &mut commands,
                &case,
                per_case[index].clone(),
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
        commands.spawn((
            Mesh3d(case.shell.clone()),
            MeshMaterial3d(materials.add(outline_material(layer.fade))),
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

    // Mirror floor. The cases are opaque so they draw first; this translucent
    // dark sheet then blends over their reflections.
    //
    // Alpha 0.42 rather than a guess: scripts/measure_concept.py reads the
    // reflection in concept-art/1.png as about 0.58 of the case's brightness,
    // so the sheet should let roughly that much through.
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(140.0, 70.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgba(0.03, 0.04, 0.09, 0.42),
            perceptual_roughness: 0.12,
            reflectance: 0.8,
            alpha_mode: AlphaMode::Blend,
            ..default()
        })),
        Transform::from_xyz(0.0, FLOOR_Y, -6.0),
    ));

    // Backdrop: a big sphere wearing a generated glow, so the cases sit in lit
    // empty space the way they do in the concept art.
    let backdrop = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(backdrop_texture(1024, 512))),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(48.0).mesh().uv(48, 32))),
        MeshMaterial3d(backdrop),
        NotShadowCaster,
        NotShadowReceiver,
        Transform::from_xyz(0.0, 2.0, -6.0),
    ));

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

    // Platform badge, top-left. The panel sits on the interface's one margin,
    // so its text starts `HUD_TEXT_INSET` in — the same line as the counter on
    // the other side.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(HUD_MARGIN),
                left: Val::Px(HUD_MARGIN),
                padding: UiRect::all(Val::Px(BADGE_PADDING)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderRadius::all(Val::Px(18.0)),
            // Barely there. In the concept art the interface sits almost
            // directly on the backdrop: the badge's own pixels come out at about
            // (204, 213, 245) with no fill behind them to speak of.
            BackgroundColor(Color::srgba(0.05, 0.06, 0.14, 0.55)),
        ))
        .with_children(|badge| {
            badge.spawn((
                Text::new("NINTENDO"),
                TextFont {
                    font: body.clone(),
                    font_size: 12.0,
                    ..default()
                },
                TextColor(Color::srgb(0.74, 0.79, 0.94)),
            ));
            badge.spawn((
                Text::new("GameCube"),
                TextFont {
                    font: body.clone(),
                    font_size: 25.0,
                    ..default()
                },
                TextColor(Color::srgb(0.90, 0.93, 1.0)),
            ));
        });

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

    // The scrim the title card sits on. Spawned before the card so it stays
    // behind it, and tall enough to cover the block plus the reflection that
    // runs through it.
    commands.spawn((
        ImageNode {
            image: images.add(scrim_texture(256)),
            image_mode: NodeImageMode::Stretch,
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Px(0.0),
            height: Val::Px(SCRIM_HEIGHT),
            ..default()
        },
    ));

    // Title card and the action row, along the bottom, on the scrim.
    //
    // The card is anchored near the bottom edge rather than on the corners' own
    // margin of 30 px. Measured off concept-art/1.png, its action row sits at
    // 0.89 to 0.93 of the frame height, and its four items span 0.25 to 0.73 of
    // the width; the block here is 0.16 of the frame tall, so anchoring its
    // bottom 8% up puts the row at 0.88 to 0.92 and the title at about 0.76. With
    // the cases' floor line at 0.58, that leaves a fifth of the frame clear
    // between the row and the words underneath it — which is the room the row's
    // smaller size is for.
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Percent(8.0),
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
                25.0,
                TITLE_INK,
                SCRIM_INK,
                HudPart::Title,
            );
            spawn_card_line(
                panel,
                body.clone(),
                17.0,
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
            // One width for all four, with the contents packed to the left, so
            // the icons land at an even spacing instead of drifting with the
            // length of each label. The pitch is what concept-art/1.png uses:
            // 0.122 of the frame width, which is 156 px at 1280 and is what
            // 140 + 7.5 + 1 + 7.5 comes to. The widths are not guesses — 13 px
            // Poppins renders the longest label, "Add to Favorites", at 104.9 px,
            // so 140 px has room for it after the 6 px of padding, the 22 px
            // icon box and the 7 px gap.
            const ITEM_WIDTH: f32 = 140.0;
            const ITEM_HEIGHT: f32 = 26.0;
            const ITEM_GAP: f32 = 7.5;
            const LABEL_SIZE: f32 = 13.0;
            const SEPARATOR_WIDTH: f32 = 1.0;
            const SEPARATOR_HEIGHT: f32 = 20.0;
            // The box an icon and its outline are drawn in: 18 px of icon with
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

                        let look = item_look(index == 0, false, false, false);
                        row.spawn((
                            Button,
                            Action { index },
                            Interaction::default(),
                            Node {
                                width: Val::Px(ITEM_WIDTH),
                                height: Val::Px(ITEM_HEIGHT),
                                padding: UiRect::left(Val::Px(6.0)),
                                column_gap: Val::Px(7.0),
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::FlexStart,
                                ..default()
                            },
                        ))
                        .with_children(|item| {
                            // The icon, with its outline drawn behind it: the
                            // outline is the same shape grown by
                            // `ICON_OUTLINE_PX`, and the icon sits inside the box
                            // that growth needs.
                            item.spawn(Node {
                                width: Val::Px(ICON_BOX),
                                height: Val::Px(ICON_BOX),
                                ..default()
                            })
                            .with_children(|icon_box| {
                                icon_box.spawn((
                                    ImageNode {
                                        image: images.add(icon_outline_texture(*icon)),
                                        color: look.outline.into(),
                                        ..default()
                                    },
                                    Node {
                                        position_type: PositionType::Absolute,
                                        left: Val::Px(0.0),
                                        top: Val::Px(0.0),
                                        width: Val::Px(ICON_BOX),
                                        height: Val::Px(ICON_BOX),
                                        ..default()
                                    },
                                    ActionIconOutline(index),
                                ));
                                icon_box.spawn((
                                    ImageNode {
                                        image: images.add(icon_texture(*icon)),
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

                            // The label, and a copy of it pushed out in each of
                            // eight directions behind it. Bevy 0.15 has no text
                            // stroke, so that ring of copies is the stroke — which
                            // is why one label is nine text nodes.
                            item.spawn(Node::default()).with_children(|words| {
                                for (ox, oy) in TEXT_OUTLINE_OFFSETS {
                                    words.spawn((
                                        Text::new(*label),
                                        TextFont {
                                            font: body.clone(),
                                            font_size: LABEL_SIZE,
                                            ..default()
                                        },
                                        TextColor(look.outline.into()),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            left: Val::Px(ox * TEXT_OUTLINE_PX),
                                            top: Val::Px(oy * TEXT_OUTLINE_PX),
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
                                    TextColor(look.ink.into()),
                                    ActionLabel(index),
                                ));
                            });
                        });
                    }
                });
        });

    // Controls reminder, in the bottom-left corner. It has been here before: it
    // used to run straight through the Play action, which is why it was moved up
    // onto its own line — and now that the action row has gone up to where the
    // concept art puts it, the corner is clear again. 12 px rather than 15: it is
    // documentation, not interface, and the action labels are 13.
    commands.spawn((
        Text::new(
            "Arrows / stick  scroll, hold to speed up     Wheel  scroll     \
             Drag / right stick  turn     F11  fullscreen     F3  debug",
        ),
        TextFont {
            font: body.clone(),
            font_size: 12.0,
            ..default()
        },
        TextColor(Color::srgb(0.80, 0.84, 0.95)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(HUD_MARGIN),
            left: Val::Px(HUD_MARGIN),
            ..default()
        },
    ));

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

/// A generated sky for the backdrop: a deep blue field with a soft band of light
/// above the horizon and a few long diagonal streaks, in the spirit of the
/// concept art. Kept in code so the repo needs no HDR environment asset.
pub(crate) fn backdrop_texture(width: u32, height: u32) -> Image {
    let mut data = vec![0u8; (width * height * 4) as usize];

    for y in 0..height {
        let v = y as f32 / (height - 1).max(1) as f32;
        for x in 0..width {
            let u = x as f32 / (width - 1).max(1) as f32;

            // A broad band of light just above the horizon the cases sit on.
            let band = (1.0 - (v - 0.42).abs() * 2.0).max(0.0).powi(2);

            // Long diagonal streaks, so it is not just a gradient.
            let a = ((u * 4.0 - v * 1.2) * PI).sin().abs();
            let b = ((u * 9.0 + v * 2.0) * PI * 0.5).sin().abs();
            let streak = (a * b).powf(6.0);

            let glow = band * 1.0 + streak * 0.9;
            // Lifted from (0.02, 0.03, 0.08) and (0.28, 0.34, 0.85) with a wider
            // band: measured over the same region, the concept art's backdrop has
            // a median luminance of 52 where this had 24, so the cases were
            // floating in a room half as lit as the one they were drawn in.
            let base = Vec3::new(0.05, 0.07, 0.16);
            let lit = Vec3::new(0.34, 0.42, 0.95);
            let colour = (base + lit * glow).clamp(Vec3::ZERO, Vec3::ONE);

            let index = ((y * width + x) * 4) as usize;
            data[index] = (colour.x * 255.0) as u8;
            data[index + 1] = (colour.y * 255.0) as u8;
            data[index + 2] = (colour.z * 255.0) as u8;
            data[index + 3] = 255;
        }
    }

    Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}
