//! The stroke round the selected case, drawn as stacked shells.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::prelude::*;
use bevy::render::alpha::AlphaMode;
use bevy::render::render_resource::Face;

use crate::gamecube::*;
use crate::popup::*;
use crate::row::*;
use crate::theme::*;

/// The outline drawn round the selected case.
///
/// One entity per layer of [`OUTLINE_LAYERS`], moved onto whichever case is
/// selected each frame, rather than a set per case: only one case is ever
/// outlined, and these round every case would be eleven times the objects to draw
/// for nothing. Each wears the shell's own mesh grown by its layer's share of
/// [`OUTLINE_METRES`] on every side, drawn with its front faces culled, so what
/// shows is the rim of it that pokes out past the case — a stroke that follows the
/// case's silhouette from wherever the viewer is standing, and so follows the case
/// as it is turned and tilted rather than being painted on it.
#[derive(Component)]
pub(crate) struct CaseOutline {
    /// How much of [`OUTLINE_METRES`] this layer reaches, from
    /// [`OUTLINE_LAYERS`].
    pub(crate) of: f32,
}

/// How much a case has to grow for its outline to reach `metres` past it, as a
/// multiplier on that case's own scale.
///
/// Per axis rather than one number for all three. A case is 1.35 x 1.90 x 0.14 m,
/// so growing all three by the same 6% would lay eight centimetres of outline
/// across the front and back and five millimetres along the edges. Adding a fixed
/// distance to each half extent means multiplying each axis by
/// `1 + 2 * metres / extent`, which is what this works out — once per layer of
/// [`OUTLINE_LAYERS`], at that layer's own distance. Pure, so the arithmetic can
/// be checked without a renderer to look at.
pub(crate) fn outline_scale(case_scale: Vec3, metres: f32) -> Vec3 {
    Vec3::new(
        1.0 + 2.0 * metres / (CASE_W * case_scale.x),
        1.0 + 2.0 * metres / (CASE_H * case_scale.y),
        1.0 + 2.0 * metres / (CASE_D * case_scale.z),
    )
}

/// The material one layer of the case outline is drawn with.
///
/// Black, so that the only thing this surface can contribute is its own light:
/// it carries no reflectance and a flat roughness, and the accent goes on the
/// emissive term. Emissive rather than unlit, because the emissive term is the
/// one that can pass 1.0 and so the one the bloom pass can catch.
///
/// Blended, laying `fade` of itself over the space around the case, which is what
/// lets the layers stack into a ramp instead of a flat band: every layer is drawn,
/// and what is left of each one at a given distance out from the case is what
/// makes the stroke heaviest at the case and faintest at its edge.
///
/// Culling the *front* faces is the trick that makes any of this an outline: the
/// grown shell's front faces would hide the case behind a sheet of blue, and what
/// is left showing, round the outside, is its back faces. That is also why this
/// is not double sided. Pure, so what it decides can be checked without a
/// renderer.
pub(crate) fn outline_material(fade: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(0.0, 0.0, 0.0, fade),
        reflectance: 0.0,
        perceptual_roughness: 1.0,
        emissive: OUTLINE_EMISSIVE,
        alpha_mode: AlphaMode::Blend,
        cull_mode: Some(Face::Front),
        double_sided: false,
        ..default()
    }
}

/// How much of the accent the layers put down `across` of the way out from the
/// case's silhouette: 0.0 is the case's own edge, 1.0 is the outline's outer edge.
///
/// The layers reach further out the wider they are, so a layer covers every part
/// of the stroke inside its own edge. They are drawn back to front, so what this
/// comes to is one minus the product of what each layer reaching this far leaves
/// showing.
///
/// The outline itself is whatever the GPU makes of the stack; this is the model of
/// it that the tests hold [`OUTLINE_LAYERS`] to, which is why it is only built for
/// them: heaviest at the case, never lighter as it goes out, and faint by the time
/// it reaches its edge.
#[cfg(test)]
pub(crate) fn outline_coverage(across: f32) -> f32 {
    let mut clear = 1.0;
    for layer in OUTLINE_LAYERS {
        if layer.of > across {
            clear *= 1.0 - layer.fade;
        }
    }
    1.0 - clear
}

/// Put the outline on whichever case is selected, one layer at a time.
///
/// Each layer follows the case's *eased* transform rather than its target, so the
/// outline travels with the row instead of arriving ahead of it, and each borrows
/// the case's scale so that its band stays the width its share of
/// [`OUTLINE_METRES`] asks for whatever the fan has done to the size of that case.
pub(crate) fn track_case_outline(
    selection: Res<Selection>,
    cases: Query<(&CaseItem, &Transform)>,
    tuning: Res<Tuning>,
    mut outline: Query<(&CaseOutline, &mut Transform), Without<CaseItem>>,
) {
    // Held inside the library the popup is showing, like the row's own layout.
    let selected = selection.index.min(tuning.games.saturating_sub(1));
    let Some((_, case)) = cases
        .iter()
        .find(|(case, _)| case.index == selected && !case.reflection)
    else {
        return;
    };

    for (layer, mut transform) in &mut outline {
        transform.translation = case.translation;
        transform.rotation = case.rotation;
        transform.scale = case.scale * outline_scale(case.scale, tuning.outline_metres * layer.of);
    }
}
