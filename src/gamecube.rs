//! Procedural geometry for a game case modelled on a GameCube case.
//!
//! Everything is generated in code, so no modelling tool is needed and the
//! shape can be re-tuned by editing the constants below. Meshes are built in
//! case-local space, centred on the origin, with:
//!
//! * `+X` = the opening edge (where the grip relief lives), `-X` = the spine
//! * `+Y` = up, `+Z` = the front cover
//!
//! Units are "1.0 = 10 cm", so a real 135 x 190 x 14 mm case is 1.35 x 1.90
//! x 0.14.
//!
//! Two meshes make up a case:
//!
//! * [`CaseMeshes::shell`] - the moulded plastic: a square-cornered box with
//!   chamfered faces and nothing else moulded into it.
//! * [`CaseMeshes::art`] - the printed sleeve panels. What those panels are is baked
//!   into the UVs, so there is one of these per game rather than one per case: a
//!   wrap-around sleeve is the whole case laid flat as `back | spine | front`, split by
//!   its own sidecar, while a front cover is the front face alone and leaves the spine
//!   and back bare.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues};

/// Case body size. GameCube inserts are 135 x 190 mm and the shell is 14 mm
/// thick.
pub const CASE_W: f32 = 1.35;
pub const CASE_H: f32 = 1.90;
pub const CASE_D: f32 = 0.14;

/// Radius of the vertical corners.
///
/// Zero. The printed sleeve is a plain rectangle, and this is squared off to
/// match it, so the artwork is never cropped into a rounded corner. Raising it
/// means rounding the sleeve's corners to the same radius, or the artwork's
/// corners would hang past the case.
const CORNER_R: f32 = 0.0;

/// The printed size of a console's case, in the same units as the meshes above:
/// a GameCube insert is 135 x 190 mm in a 14 mm shell, so (1.35, 1.90, 0.14).
///
/// One console's case is built above; every other console's is that shape scaled
/// to these numbers, which is exact for anything box-shaped. The front face ends
/// up at the case's own proportions whatever they are, and the artwork — mapped
/// panel by panel, from the case's own scans — goes onto it unstretched. What does
/// not survive the scaling is the moulding: the chamfer round the faces scales
/// with the case, so a case half this tall gets a chamfer half as deep. Invisible
/// at coverflow distance, and a case whose *shape* differs from this one — round
/// corners, a moulded lip — wants the mesh built from the spec instead.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CaseSpec {
    /// Width of the printed face.
    pub front: f32,
    /// Height of the printed face.
    pub height: f32,
    /// Thickness of the case, which is the width of the spine's artwork.
    pub spine: f32,
}

impl CaseSpec {
    /// The scale that turns the case built above into this one.
    pub fn scale(&self) -> Vec3 {
        Vec3::new(
            self.front / CASE_W,
            self.height / CASE_H,
            self.spine / CASE_D,
        )
    }
}

/// A GameCube case: what the meshes above are built as.
pub(crate) const GAMECUBE_CASE: CaseSpec = CaseSpec {
    front: CASE_W,
    height: CASE_H,
    spine: CASE_D,
};

/// A PlayStation 2 case: a DVD case, and the same 135 x 190 x 14 mm as a
/// GameCube's. The two consoles' boxes really are the same size, and the spec is
/// here so that the case is decided per console rather than baked in — which is
/// what the console after this one will want.
pub(crate) const PS2_CASE: CaseSpec = CaseSpec {
    front: CASE_W,
    height: CASE_H,
    spine: CASE_D,
};

/// How far the row moves, in metres, on the way in or out during a console switch.
///
/// A quarter of the 3.4 it was while the cases could not be blended and the distance had to carry
/// them all the way out of shot. The whole row fades to nothing, so the lift only has to take it
/// clear of the middle of the frame while it goes — and the shorter it is, the quicker the switch
/// reads, which is the point of it.
pub(crate) const CONSOLE_SWITCH_LIFT: f32 = 0.85;

/// How long each of a switch's three parts takes, in seconds: the row fading out and
/// rising, a pause with nothing on screen, and the next row falling and fading in.
///
/// Seventy milliseconds a part. Half of the 0.14 this was: a switch is the row getting out of the
/// way, not an animation to watch.
pub(crate) const CONSOLE_SWITCH_SECONDS: f32 = 0.07;

/// How long a switch holds between its two moves, in seconds.
///
/// Halved along with the two moves, so the whole switch takes half the time it did. Nothing is on
/// screen for all of it: the row has faded, and the pause is where the library — the cases, the
/// selection, the badge and the card's words — changes hands, with nothing to see it happen
/// through.
pub(crate) const CONSOLE_SWITCH_HOLD: f32 = 0.025;

// How long each part of a console switch takes is with the switch's other numbers,
// below `CONSOLE_SWITCH_LIFT`.
/// Chamfer running around the front and back faces.
const EDGE_BEVEL: f32 = 0.022;
/// The printed cover sits a hair proud of the plastic beneath it.
const ART_LIFT: f32 = 0.002;

/// How far the printed sleeve is inset from the edge of the case.
///
/// Just the chamfer: the sleeve covers the whole flat face and stops where the
/// chamfer begins. An earlier version inset it by 2.5 mm to match the printed
/// size of a real sleeve, which left a plastic border all the way round the
/// front, and sat it in a moulded pocket behind a lip — both read as a cheap
/// picture frame next to the artwork. There was also a grip ridge and thumb
/// scallop moulded into the opening edge, which looked like damage at coverflow
/// distance. All of it is gone.
const ART_INSET: f32 = EDGE_BEVEL;

/// Points sampled around each corner and along each edge.
///
/// With square corners every arc point lands on the same spot; the count is kept
/// because it is what makes every inset produce the same number of points, which
/// is what lets the rings be lofted together one to one.
const ARC_STEPS: usize = 6;
const SIDE_STEPS: usize = 10;
/// Total points around an outline.
const OUTLINE_POINTS: usize = 4 * (ARC_STEPS + SIDE_STEPS);
/// Grid density of the cover panels.
const PANEL_COLS: usize = 22;
const PANEL_ROWS: usize = 30;

/// Where each face of the case samples the wrap-around artwork.
///
/// The texture is the printed sleeve laid flat as `back | spine | front`, so two
/// normalised U boundaries describe every panel. `scripts/fetch_test_art.sh`
/// writes them beside the image as `wrap.uv`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WrapUv {
    /// The back panel runs from 0 to here.
    pub spine_start: f32,
    /// The spine runs from `spine_start` to here, and the front runs to 1.
    pub front_start: f32,
}

impl WrapUv {
    /// Used when the sidecar is missing: a plausible 5% spine, evenly split.
    pub const FALLBACK: WrapUv = WrapUv {
        spine_start: 0.475,
        front_start: 0.525,
    };

    /// U range of the back panel.
    pub fn back(&self) -> (f32, f32) {
        (0.0, self.spine_start)
    }

    /// U range of the spine.
    pub fn spine(&self) -> (f32, f32) {
        (self.spine_start, self.front_start)
    }

    /// U range of the front panel.
    pub fn front(&self) -> (f32, f32) {
        (self.front_start, 1.0)
    }
}

/// What a game's artwork is: the whole case laid flat, or just the front of the box.
///
/// GameTDB serves a flattened case — `back | spine | front` in one image — and the demo
/// sleeves are cut the same way, so their panel boundaries are read from a `wrap.uv`
/// sidecar. libretro-thumbnails serves the front alone, with no spine or back to find:
/// that image goes on the front face as a whole and the other faces stay bare plastic.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cover {
    /// A wrap-around sleeve, split into its panels by these boundaries.
    Wrap(WrapUv),
    /// The front of the box on its own.
    Front,
}

impl Cover {
    /// Used when there is no artwork yet, and nothing to say it is the front alone.
    pub(crate) const FALLBACK: Cover = Cover::Wrap(WrapUv::FALLBACK);
}

/// A rounded-rectangle outline in the XY plane, wound anticlockwise.
///
/// Any `inset` produces the same number of points, which is what lets the
/// rings be lofted together 1:1.
fn outline(w: f32, h: f32, r: f32, inset: f32) -> Vec<Vec2> {
    let hw = ((w - 2.0 * inset) * 0.5).max(0.0);
    let hh = ((h - 2.0 * inset) * 0.5).max(0.0);
    let r = r.min(hw).min(hh).max(0.0);

    // (centre, start angle) for bottom-right, top-right, top-left, bottom-left.
    let corners = [
        (Vec2::new(hw - r, -(hh - r)), -FRAC_PI_2),
        (Vec2::new(hw - r, hh - r), 0.0),
        (Vec2::new(-(hw - r), hh - r), FRAC_PI_2),
        (Vec2::new(-(hw - r), -(hh - r)), PI),
    ];

    let mut points = Vec::with_capacity(OUTLINE_POINTS);
    for (i, (centre, a0)) in corners.iter().enumerate() {
        // The corner arc, excluding its end point.
        for step in 0..ARC_STEPS {
            let a = a0 + FRAC_PI_2 * (step as f32 / ARC_STEPS as f32);
            points.push(*centre + Vec2::new(a.cos(), a.sin()) * r);
        }
        // The straight edge running to the next corner's arc start.
        let a_end = a0 + FRAC_PI_2;
        let start = *centre + Vec2::new(a_end.cos(), a_end.sin()) * r;
        let (next_centre, next_a0) = corners[(i + 1) % 4];
        let end = next_centre + Vec2::new(next_a0.cos(), next_a0.sin()) * r;
        for step in 1..=SIDE_STEPS {
            let f = step as f32 / SIDE_STEPS as f32;
            points.push(start.lerp(end, f));
        }
    }

    debug_assert_eq!(points.len(), OUTLINE_POINTS);
    points
}

/// Accumulates triangles, then computes smooth normals on the way out.
#[derive(Default)]
struct Builder {
    positions: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Builder {
    fn push(&mut self, p: Vec3, uv: Vec2) -> u32 {
        self.positions.push(p.to_array());
        self.uvs.push(uv.to_array());
        (self.positions.len() - 1) as u32
    }

    /// Upload a ring of points and return their indices.
    fn ring(&mut self, points: &[Vec3]) -> Vec<u32> {
        points.iter().map(|p| self.push(*p, Vec2::ZERO)).collect()
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Loft two equal-length rings. `lower` must sit at the smaller Z so the
    /// resulting quads face outwards.
    fn loft(&mut self, lower: &[u32], upper: &[u32]) {
        let n = lower.len();
        for i in 0..n {
            let j = (i + 1) % n;
            self.quad(lower[i], lower[j], upper[j], upper[i]);
        }
    }

    /// Close a ring with a triangle fan. `front` puts the normal on +Z.
    fn cap(&mut self, ring: &[u32], centre: Vec3, front: bool) {
        let c = self.push(centre, Vec2::ZERO);
        let n = ring.len();
        for i in 0..n {
            let j = (i + 1) % n;
            if front {
                self.indices.extend_from_slice(&[c, ring[i], ring[j]]);
            } else {
                self.indices.extend_from_slice(&[c, ring[j], ring[i]]);
            }
        }
    }

    fn build(self) -> Mesh {
        let mut normals = vec![[0.0f32; 3]; self.positions.len()];
        for tri in (0..self.indices.len()).step_by(3) {
            let i = [
                self.indices[tri] as usize,
                self.indices[tri + 1] as usize,
                self.indices[tri + 2] as usize,
            ];
            let p0 = Vec3::from(self.positions[i[0]]);
            let p1 = Vec3::from(self.positions[i[1]]);
            let p2 = Vec3::from(self.positions[i[2]]);
            let n = (p1 - p0).cross(p2 - p0);
            for idx in i {
                normals[idx][0] += n.x;
                normals[idx][1] += n.y;
                normals[idx][2] += n.z;
            }
        }
        for n in &mut normals {
            let v = Vec3::from(*n).normalize_or_zero();
            *n = if v == Vec3::ZERO {
                [0.0, 0.0, 1.0]
            } else {
                v.to_array()
            };
        }

        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// The moulded plastic: a rounded-rectangle profile lofted in Z, so the vertical
/// corners are rounded and the front and back faces are chamfered.
///
/// Both faces are flat and carry nothing but the sleeve, which sits just proud
/// of them.
fn build_shell() -> Mesh {
    let hd = CASE_D * 0.5;
    let b = EDGE_BEVEL;

    // (z, inset). The two middle rings are the straight walls, the outer two
    // are the edges of the chamfer, so each face is the case size less the
    // bevel — exactly what the sleeve covers.
    let spec = [(-hd, b), (-hd + b, 0.0), (hd - b, 0.0), (hd, b)];
    let ring_at = |(z, inset): (f32, f32)| -> Vec<Vec3> {
        outline(CASE_W, CASE_H, CORNER_R, inset)
            .into_iter()
            .map(|p| Vec3::new(p.x, p.y, z))
            .collect()
    };

    let mut builder = Builder::default();
    let rings: Vec<Vec<u32>> = spec.iter().map(|&s| builder.ring(&ring_at(s))).collect();

    for pair in rings.windows(2) {
        builder.loft(&pair[0], &pair[1]);
    }

    // Each face is closed with a ring of its own, not the loft's outer one. Sharing it
    // averages the face's normal with the chamfer's, and that average tilts diagonally
    // at the corners of the cap's fan — so a highlight crossing the front of a case
    // shades as four wedges meeting in the middle, which is the triangulation showing
    // through. With a copy, every vertex of the face points squarely along Z and the
    // face is flat, while the chamfer and the walls keep the smooth shading they had.
    let back = builder.ring(&ring_at(spec[0]));
    builder.cap(&back, Vec3::new(0.0, 0.0, -hd), false);
    let front = builder.ring(&ring_at(spec[3]));
    builder.cap(&front, Vec3::new(0.0, 0.0, hd), true);

    builder.build()
}

/// U for a point `across` a panel, where 0 is the -X edge and 1 the +X edge.
///
/// The back panel runs the other way, which is what stops its artwork from
/// reading mirrored when the case is seen from behind — and it also puts the
/// panel's spine edge next to the spine strip.
fn panel_u((u0, u1): (f32, f32), front: bool, across: f32) -> f32 {
    if front {
        u0 + (u1 - u0) * across
    } else {
        u1 - (u1 - u0) * across
    }
}

/// Add one printed panel: a plain grid over the whole face, sampling the
/// `u0..u1` slice of the wrap texture.
///
/// Every grid point is inside the panel, so the artwork is mapped straight
/// across it: the whole image is used and nothing is cropped or squeezed into
/// the corners. `front` chooses the winding as well as the U direction (see
/// [`panel_u`]).
fn panel_grid(builder: &mut Builder, w: f32, h: f32, z: f32, front: bool, (u0, u1): (f32, f32)) {
    let hw = w * 0.5;
    let hh = h * 0.5;

    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(PANEL_ROWS + 1);
    for row in 0..=PANEL_ROWS {
        let mut line = Vec::with_capacity(PANEL_COLS + 1);
        for col in 0..=PANEL_COLS {
            let ux = col as f32 / PANEL_COLS as f32;
            let uy = row as f32 / PANEL_ROWS as f32;

            // Texture V runs downwards, hence `1 - uy`.
            let u = panel_u((u0, u1), front, ux);
            let p = Vec3::new(-hw + ux * w, -hh + uy * h, z);
            line.push(builder.push(p, Vec2::new(u, 1.0 - uy)));
        }
        grid.push(line);
    }

    for row in 0..PANEL_ROWS {
        for col in 0..PANEL_COLS {
            let a = grid[row][col];
            let b = grid[row][col + 1];
            let c = grid[row + 1][col + 1];
            let d = grid[row + 1][col];
            if front {
                builder.quad(a, b, c, d);
            } else {
                builder.quad(a, d, c, b);
            }
        }
    }
}

/// Add the spine: a strip following the case's left-hand profile, out over the
/// chamfers, so the sleeve reads as continuous around the opening edge.
fn spine_panel(builder: &mut Builder, (u0, u1): (f32, f32)) {
    let hd = CASE_D * 0.5;
    let b = EDGE_BEVEL;
    let hw = CASE_W * 0.5;

    // Back edge, flat wall, front edge - each with the outward normal of the
    // surface it sits on.
    let profile = [
        (Vec2::new(-hw + b, -hd), Vec2::new(-1.0, -1.0)),
        (Vec2::new(-hw, -hd + b), Vec2::new(-1.0, 0.0)),
        (Vec2::new(-hw, hd - b), Vec2::new(-1.0, 0.0)),
        (Vec2::new(-hw + b, hd), Vec2::new(-1.0, 1.0)),
    ];

    // Arc length, so every surface gets its fair share of the artwork.
    let mut travelled = [0.0f32; 4];
    for i in 1..4 {
        travelled[i] = travelled[i - 1] + (profile[i].0 - profile[i - 1].0).length();
    }
    let total = travelled[3];

    let y0 = -(CASE_H * 0.5 - ART_INSET);
    let y1 = CASE_H * 0.5 - ART_INSET;

    let mut columns = Vec::with_capacity(profile.len());
    for (i, (point, normal)) in profile.iter().enumerate() {
        let placed = *point + normal.normalize_or_zero() * ART_LIFT;
        let u = u0 + (u1 - u0) * (travelled[i] / total);
        let bottom = builder.push(Vec3::new(placed.x, y0, placed.y), Vec2::new(u, 1.0));
        let top = builder.push(Vec3::new(placed.x, y1, placed.y), Vec2::new(u, 0.0));
        columns.push((bottom, top));
    }

    for pair in columns.windows(2) {
        builder.quad(pair[0].0, pair[1].0, pair[1].1, pair[0].1);
    }
}

/// The printed sleeve as a single mesh: the front panel, and — for a wrap-around
/// sleeve — the spine and back panel, each sampling its own slice of the texture.
fn build_art(cover: Cover) -> Mesh {
    let mut builder = Builder::default();

    // Exactly the flat face of the shell: the case size less the chamfer.
    // Anything smaller would show plastic around the artwork.
    let w = CASE_W - 2.0 * ART_INSET;
    let h = CASE_H - 2.0 * ART_INSET;

    // Both faces of the shell are flat, so both panels sit just proud of them.
    let front_z = CASE_D * 0.5 + ART_LIFT;
    let back_z = -(CASE_D * 0.5 + ART_LIFT);

    match cover {
        Cover::Wrap(uv) => {
            panel_grid(&mut builder, w, h, front_z, true, uv.front());
            panel_grid(&mut builder, w, h, back_z, false, uv.back());
            spine_panel(&mut builder, uv.spine());
        }
        // The front of the box alone: the whole image across the flat face, and
        // nothing on the spine or the back, where the moulded plastic shows through.
        Cover::Front => panel_grid(&mut builder, w, h, front_z, true, (0.0, 1.0)),
    }

    builder.build()
}

/// Handles for the meshes that make up the cases.
///
/// Built once and shared by every case entity; only the materials differ per
/// case.
#[derive(Resource, Clone)]
pub struct CaseMeshes {
    pub shell: Handle<Mesh>,
    /// One printed sleeve per game, in the same order as the library, because
    /// [`Cover`] is baked into the mesh's UVs — and into which panels it has at all.
    pub art: Vec<Handle<Mesh>>,
    /// The same two meshes with the reflection's fade in their vertex colours,
    /// for the mirrored copy. Separate handles because the fade lives in the
    /// mesh: sharing one with the case would fade the case too.
    pub reflection_shell: Handle<Mesh>,
    pub reflection_art: Vec<Handle<Mesh>>,
}

impl CaseMeshes {
    /// `covers` holds the shape of each game's artwork.
    pub fn build(meshes: &mut Assets<Mesh>, covers: &[Cover]) -> Self {
        let shell = build_shell();
        let art: Vec<Mesh> = covers.iter().map(|cover| build_art(*cover)).collect();

        Self {
            reflection_shell: meshes.add(vertex_coloured(&shell, reflection_alpha)),
            reflection_art: art
                .iter()
                .map(|mesh| meshes.add(vertex_coloured(mesh, reflection_alpha)))
                .collect(),
            shell: meshes.add(shell),
            art: art
                .into_iter()
                .map(|mesh| meshes.add(vertex_coloured(&mesh, |_| 1.0)))
                .collect(),
        }
    }
}

/// How much of a case's floor reflection shows where it meets the case, at the
/// floor line.
///
/// Slightly transparent rather than solid, which is what a reflection in a floor
/// is, and it is the top of a ramp: the copies fade away down the screen so the
/// bottom of the frame is the wave and not a second row of cases.
pub(crate) const REFLECTION_NEAR: f32 = 0.80;
/// How much shows at the far end of a reflection: nothing at all.
pub(crate) const REFLECTION_FAR: f32 = 0.0;

/// How much of a reflection shows at `local_y`, a height in the case's own frame.
///
/// The mirror is what puts a case's *bottom* against the floor and its top at the
/// far end of the reflection, so the ramp runs the other way up the geometry:
/// full at the bottom edge, nothing at the top. Clamped, because the chamfer on
/// the shell reaches a hair past the case's own height. Pure, so the ramp can be
/// checked without a floor to look at.
pub(crate) fn reflection_alpha(local_y: f32) -> f32 {
    let up = (local_y / CASE_H + 0.5).clamp(0.0, 1.0);
    REFLECTION_NEAR + (REFLECTION_FAR - REFLECTION_NEAR) * up
}

/// A copy of a mesh with vertex colours built from its position: `alpha` takes a
/// vertex's local height and returns the opacity to paint it with.
///
/// A vertex colour is the one place the reflection's fade can live without a second
/// shader: `StandardMaterial` takes a mesh's colour as its base colour, alpha
/// included, so a mesh whose vertices carry alpha fades on its own. The alternatives
/// are a gradient texture, which the sleeve's UVs have no room for because they are
/// full of artwork, and a custom material, which would have to reimplement the
/// lighting the cases are already getting.
///
/// The case's own sleeve mesh is run through this too, with a constant 1.0 — white and
/// fully opaque, which is what it would look like with no vertex colours at all. That
/// is deliberate: the reflection's sleeve draws its artwork while blended and the
/// case's does not, and this attribute was the only structural difference left
/// between the two meshes. Same geometry, same UVs, same texture, same alpha mode.
fn vertex_coloured(mesh: &Mesh, alpha: impl Fn(f32) -> f32) -> Mesh {
    let mut coloured = mesh.clone();

    if let Some(VertexAttributeValues::Float32x3(positions)) =
        coloured.attribute(Mesh::ATTRIBUTE_POSITION)
    {
        let colours: Vec<[f32; 4]> = positions
            .iter()
            .map(|position| [1.0, 1.0, 1.0, alpha(position[1])])
            .collect();
        coloured.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    }

    coloured
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::mesh::VertexAttributeValues;

    fn positions(mesh: &Mesh) -> Vec<[f32; 3]> {
        match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(points)) => points.clone(),
            other => panic!("unexpected position data: {other:?}"),
        }
    }

    #[test]
    fn outline_point_count_is_inset_independent() {
        for inset in [-EDGE_BEVEL, 0.0, EDGE_BEVEL, 2.0 * EDGE_BEVEL, 0.05] {
            let points = outline(CASE_W, CASE_H, CORNER_R, inset);
            assert_eq!(points.len(), OUTLINE_POINTS, "inset {inset}");
        }
    }

    #[test]
    fn outline_is_anticlockwise_and_reaches_full_size() {
        let points = outline(CASE_W, CASE_H, CORNER_R, 0.0);
        let area: f32 = (0..points.len())
            .map(|i| {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                a.x * b.y - b.x * a.y
            })
            .sum();
        assert!(area > 0.0, "expected anticlockwise winding, area = {area}");

        let widest = points.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        let tallest = points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!((widest - CASE_W * 0.5).abs() < 1e-5);
        assert!((tallest - CASE_H * 0.5).abs() < 1e-5);
    }

    /// The sleeve has to cover the whole flat face, and the plastic behind it
    /// has to be flat: no border, no pocket lip and no grip relief.
    #[test]
    fn the_sleeve_covers_the_whole_face_and_the_plastic_stays_flat() {
        let face_half_w = CASE_W * 0.5 - EDGE_BEVEL;
        let face_half_h = CASE_H * 0.5 - EDGE_BEVEL;
        let hd = CASE_D * 0.5;

        let shell = positions(&build_shell());
        // The front-most plastic is the flat face itself: a grip ridge used to
        // stand out past this, which is what made the edge look damaged.
        let front = shell.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        assert!(
            (front - hd).abs() < 1e-6,
            "the front of the case must be a flat face at {hd}, got {front}"
        );
        let back = shell.iter().map(|p| p[2]).fold(f32::MAX, f32::min);
        assert!((back + hd).abs() < 1e-6, "got {back}");

        let art = positions(&build_art(Cover::FALLBACK));
        // Each panel lies flat on its own plane; the spine strip does not, and
        // it deliberately reaches the silhouette, so select by plane.
        let on_plane = |plane: f32| {
            art.iter()
                .filter(move |p| (p[2] - plane).abs() < 1e-6)
                .copied()
        };

        for plane in [hd + ART_LIFT, -(hd + ART_LIFT)] {
            let widest = on_plane(plane).map(|p| p[0].abs()).fold(f32::MIN, f32::max);
            let tallest = on_plane(plane).map(|p| p[1].abs()).fold(f32::MIN, f32::max);
            assert!(
                (widest - face_half_w).abs() < 1e-4,
                "the sleeve must reach the edge of the face ({face_half_w}), got {widest}"
            );
            assert!((tallest - face_half_h).abs() < 1e-4, "got {tallest}");
        }

        // And sits proud of the plastic rather than level with it.
        let proudest = art
            .iter()
            .filter(|p| p[2] > 0.0)
            .map(|p| p[2])
            .fold(f32::MIN, f32::max);
        assert!((proudest - (hd + ART_LIFT)).abs() < 1e-6, "got {proudest}");
    }

    fn normals(mesh: &Mesh) -> Vec<[f32; 3]> {
        match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(normals)) => normals.clone(),
            other => panic!("unexpected normal data: {other:?}"),
        }
    }

    #[test]
    fn the_back_panel_faces_away_from_the_front() {
        let mesh = build_art(Cover::FALLBACK);
        let points = positions(&mesh);
        let directions = normals(&mesh);

        // Only the back panel: the spine strip also has vertices at negative Z,
        // but it sits out at the far -X edge.
        let half_width = (CASE_W - 2.0 * ART_INSET) * 0.5;
        let back = points
            .iter()
            .zip(&directions)
            // Anything behind the mid-plane and away from the spine strip at the
            // far -X edge belongs to the back panel.
            .filter(|(p, _)| p[2] < -CASE_D * 0.5 && p[0].abs() < half_width + 1e-4);

        let mut count = 0;
        for (point, normal) in back {
            count += 1;
            assert!(
                normal[2] < -0.5,
                "back panel vertex {point:?} faces {normal:?}"
            );
        }
        assert!(count > 0, "no back panel vertices found");
    }

    /// A front cover is the front of the box alone: the whole picture across the flat
    /// face, and no panels at all on the spine or the back, where the moulded plastic
    /// shows through.
    #[test]
    fn a_front_cover_is_only_the_front_face() {
        let mesh = build_art(Cover::Front);
        let points = positions(&mesh);
        assert!(!points.is_empty(), "no front panel vertices found");

        assert!(
            points.iter().all(|p| p[2] > 0.0),
            "every vertex of a front cover should sit on the front face"
        );
        let widest = points.iter().map(|p| p[0].abs()).fold(f32::MIN, f32::max);
        let tallest = points.iter().map(|p| p[1].abs()).fold(f32::MIN, f32::max);
        assert!((widest - (CASE_W * 0.5 - EDGE_BEVEL)).abs() < 1e-4);
        assert!((tallest - (CASE_H * 0.5 - EDGE_BEVEL)).abs() < 1e-4);

        // And it samples the whole image, rather than the front slice of a wrap.
        let (min_u, max_u) = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(uvs)) => (
                uvs.iter().map(|uv| uv[0]).fold(f32::MAX, f32::min),
                uvs.iter().map(|uv| uv[0]).fold(f32::MIN, f32::max),
            ),
            other => panic!("unexpected uv data: {other:?}"),
        };
        assert!(min_u.abs() < 1e-6, "the front cover starts at U 0: {min_u}");
        assert!((max_u - 1.0).abs() < 1e-6, "and reaches U 1: {max_u}");
    }

    #[test]
    fn panel_u_runs_the_right_way_on_each_face() {
        let range = (0.4, 0.6);

        // Front: U increases with X (the spine sits at -X).
        assert_eq!(panel_u(range, true, 0.0), 0.4);
        assert_eq!(panel_u(range, true, 1.0), 0.6);

        // Back: U decreases with X, so the artwork is not mirrored and the
        // spine edge lands against the spine strip.
        assert_eq!(panel_u(range, false, 0.0), 0.6);
        assert_eq!(panel_u(range, false, 1.0), 0.4);
    }

    #[test]
    fn wrap_regions_are_contiguous_and_cover_the_texture() {
        let uv = WrapUv {
            spine_start: 0.474,
            front_start: 0.526,
        };
        let (back0, back1) = uv.back();
        let (spine0, spine1) = uv.spine();
        let (front0, front1) = uv.front();

        assert_eq!(back0, 0.0, "the back panel starts at the left edge");
        assert_eq!(front1, 1.0, "the front panel reaches the right edge");
        assert_eq!(back1, spine0, "back and spine share an edge");
        assert_eq!(spine1, front0, "spine and front share an edge");
        assert!(spine0 < spine1);
    }

    #[test]
    fn the_spine_wraps_over_the_chamfers() {
        let points = positions(&build_art(Cover::FALLBACK));

        // Everything on or outboard of the left wall.
        let wall = CASE_W * 0.5 - EDGE_BEVEL;
        let deepest = points
            .iter()
            .filter(|p| p[0] < -wall)
            .map(|p| p[2].abs())
            .fold(0.0, f32::max);

        assert!(
            deepest > CASE_D * 0.5 - EDGE_BEVEL,
            "spine art stops at the flat wall instead of wrapping the chamfers: {deepest}"
        );
    }

    /// The plastic's flat faces are flat-*shaded*: their ring is a copy of the loft's
    /// rather than shared with it. Shared, the face's normal is averaged with the
    /// chamfer's, and that average tilts diagonally at the corners of the cap's fan — so
    /// a highlight crossing the front of a case shades as four wedges meeting in the
    /// middle, which is the triangulation showing through.
    #[test]
    fn the_plastic_faces_are_shaded_flat() {
        let mesh = build_shell();
        let points = positions(&mesh);
        let directions = normals(&mesh);
        let front = CASE_D * 0.5;

        // The loft's four rings, then a ring and a centre for each face.
        assert_eq!(
            points.len(),
            4 * OUTLINE_POINTS + 2 * (OUTLINE_POINTS + 1),
            "each face should close on a ring of its own"
        );

        // The front face's own ring, which is the last one added.
        let first = points.len() - OUTLINE_POINTS - 1;
        for (i, normal) in directions[first..points.len() - 1].iter().enumerate() {
            assert!(
                (points[first + i][2] - front).abs() < 1e-6,
                "the face's ring should lie on the face"
            );
            assert!(
                normal[2] > 0.999,
                "vertex {i} of the face faces {normal:?} instead of straight out"
            );
        }
        assert!(
            directions[points.len() - 1][2] > 0.999,
            "the face's centre should point straight out too"
        );

        // The loft's own outer ring lies on the same plane and is *not* flat: it keeps
        // the chamfer's tilt, which is what stops the chamfer reading as a crease.
        assert!(
            directions[3 * OUTLINE_POINTS..4 * OUTLINE_POINTS]
                .iter()
                .any(|normal| normal[2] < 0.99),
            "the chamfer's ring should keep a normal of its own"
        );
    }

    #[test]
    fn meshes_are_well_formed() {
        for mesh in [build_shell(), build_art(Cover::FALLBACK)] {
            let vertex_count = mesh.count_vertices();
            assert!(vertex_count > 0);
            assert!(mesh.attribute(Mesh::ATTRIBUTE_NORMAL).is_some());
            assert!(mesh.attribute(Mesh::ATTRIBUTE_UV_0).is_some());
            assert_eq!(
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL).unwrap().len(),
                vertex_count,
                "one normal per vertex"
            );

            let indices = mesh.indices().expect("indexed mesh");
            assert_eq!(indices.len() % 3, 0, "triangles only");
            assert!(indices.iter().all(|i| i < vertex_count));
        }
    }

    /// The sleeve's mesh is copied to gain its vertex colours, so everything the
    /// artwork is made of — its geometry and the UVs that find the texture — has to
    /// survive the copy untouched. The reflection's copy of the same mesh carries the
    /// fade; the case's carries a flat white, so a case looks exactly as it did before
    /// it had vertex colours at all.
    #[test]
    fn a_vertex_coloured_mesh_keeps_its_geometry_and_gains_an_alpha() {
        let plain = build_art(Cover::FALLBACK);
        let coloured = vertex_coloured(&plain, |_| 1.0);

        assert_eq!(coloured.count_vertices(), plain.count_vertices());
        assert_eq!(positions(&coloured), positions(&plain));
        assert_eq!(normals(&coloured), normals(&plain));

        let uvs = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(uvs)) => uvs.clone(),
            other => panic!("unexpected uv data: {other:?}"),
        };
        assert_eq!(
            uvs(&coloured),
            uvs(&plain),
            "the artwork's UVs must survive"
        );

        match coloured.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(colours)) => {
                assert!(colours.iter().all(|colour| *colour == [1.0, 1.0, 1.0, 1.0]));
            }
            other => panic!("unexpected colour data: {other:?}"),
        }

        // And the reflection's copy is still the ramp it was: nearly full where it
        // meets the floor line, nothing at the far end.
        match vertex_coloured(&plain, reflection_alpha).attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(colours)) => {
                let lowest = colours.iter().map(|c| c[3]).fold(f32::MAX, f32::min);
                let highest = colours.iter().map(|c| c[3]).fold(f32::MIN, f32::max);
                assert!(lowest < 0.05, "the far end must fade out, got {lowest}");
                assert!(
                    highest > 0.75,
                    "the near end must nearly show, got {highest}"
                );
            }
            other => panic!("unexpected colour data: {other:?}"),
        }
    }
}
