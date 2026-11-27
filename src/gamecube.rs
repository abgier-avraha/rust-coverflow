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
//! Three meshes make up a case:
//!
//! * [`CaseMeshes::shell`] - the moulded plastic, including the rounded
//!   corners, the chamfered faces and the modelled opening grip.
//! * [`CaseMeshes::art`] - the printed sleeve panels. The panel boundaries are
//!   baked into the UVs, so there is one of these per game rather than one per
//!   case: each game's sleeve may be split slightly differently.
//! * [`CaseMeshes::wrap`] - a slightly warped, transparent shrink-wrap film
//!   that follows the case with wrinkly, bunched corners.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, Mesh, PrimitiveTopology};

/// Case body size. GameCube inserts are 135 x 190 mm and the shell is 14 mm
/// thick.
pub const CASE_W: f32 = 1.35;
pub const CASE_H: f32 = 1.90;
pub const CASE_D: f32 = 0.14;

/// Radius of the vertical corners.
const CORNER_R: f32 = 0.045;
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

/// How far the shrink-wrap film stands off the case.
///
/// This must stay **greater than** [`ART_LIFT`], or the film and the printed
/// sleeve end up at the same depth on the spine and z-fight.
const WRAP_GAP: f32 = 0.006;

/// The invariant above, checked while the crate compiles rather than while the
/// tests run: both sides are constants, so a test has nothing to vary.
const _: () = assert!(
    ART_LIFT < WRAP_GAP,
    "the printed sleeve must sit inside the shrink-wrap film or the two z-fight"
);
/// How far the film puffs out in the middle of each face.
const WRAP_PILLOW: f32 = 0.005;
/// Amplitude of the wrinkle displacement.
const WRAP_WRINKLE: f32 = 0.0024;

/// Points sampled around each rounded corner.
const ARC_STEPS: usize = 6;
/// Points sampled along each straight edge.
const SIDE_STEPS: usize = 10;
/// Total points around a rounded-rectangle outline.
const OUTLINE_POINTS: usize = 4 * (ARC_STEPS + SIDE_STEPS);
/// Grid density of the cover panels and of the wrap's faces.
const PANEL_COLS: usize = 22;
const PANEL_ROWS: usize = 30;
const WRAP_COLS: usize = 30;
const WRAP_ROWS: usize = 42;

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

/// Deterministic wrinkle field used to warp the shrink-wrap. Sums of sines
/// keep it dependency-free and perfectly repeatable, and the frequencies stay
/// low enough for the wrap grid to resolve them.
fn wrinkles(p: Vec2, seed: f32) -> f32 {
    // Sample part of the field along a rotated axis so the creases do not line
    // up with the edges of the case.
    let r = Vec2::new(p.x * 0.87 - p.y * 0.49, p.x * 0.49 + p.y * 0.87);

    let low = (p.x * 7.3 + seed + 1.1).sin() * (p.y * 5.1 - seed * 0.4 - 0.6).cos();
    let mid = (r.x * 23.0 + seed).sin() * (r.y * 19.0 - seed * 0.3).cos();
    let fine = (r.x * 41.0 - seed * 1.7).sin() * (r.y * 37.0 + seed * 0.2).cos();

    low * 1.3 + mid * 0.6 + fine * 0.35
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

/// Pull a point inside a rounded rectangle. Applying this to a plain grid lets
/// a grid fill a rounded shape: out-of-bounds samples collapse onto the
/// boundary.
fn clamp_to_rounded_rect(p: Vec2, w: f32, h: f32, r: f32) -> Vec2 {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let r = r.min(hw).min(hh).max(0.0);

    let corner_x = p.x.abs() - (hw - r);
    let corner_y = p.y.abs() - (hh - r);
    if corner_x > 0.0 && corner_y > 0.0 {
        let dir = Vec2::new(p.x.signum() * corner_x, p.y.signum() * corner_y).normalize_or_zero();
        Vec2::new(
            p.x.signum() * (hw - r) + dir.x * r,
            p.y.signum() * (hh - r) + dir.y * r,
        )
    } else {
        Vec2::new(p.x.clamp(-hw, hw), p.y.clamp(-hh, hh))
    }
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

    let mut builder = Builder::default();
    let rings: Vec<Vec<u32>> = spec
        .iter()
        .map(|&(z, inset)| {
            let points: Vec<Vec3> = outline(CASE_W, CASE_H, CORNER_R, inset)
                .into_iter()
                .map(|p| Vec3::new(p.x, p.y, z))
                .collect();
            builder.ring(&points)
        })
        .collect();

    for pair in rings.windows(2) {
        builder.loft(&pair[0], &pair[1]);
    }
    let last = rings.len() - 1;
    builder.cap(&rings[0], Vec3::new(0.0, 0.0, -hd), false);
    builder.cap(&rings[last], Vec3::new(0.0, 0.0, hd), true);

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

/// Add one printed panel: a grid clamped into a rounded rectangle, sampling the
/// `u0..u1` slice of the wrap texture.
///
/// `front` chooses the winding as well as the U direction (see [`panel_u`]).
fn panel_grid(
    builder: &mut Builder,
    w: f32,
    h: f32,
    r: f32,
    z: f32,
    front: bool,
    (u0, u1): (f32, f32),
) {
    let hw = w * 0.5;
    let hh = h * 0.5;

    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(PANEL_ROWS + 1);
    for row in 0..=PANEL_ROWS {
        let mut line = Vec::with_capacity(PANEL_COLS + 1);
        for col in 0..=PANEL_COLS {
            let ux = col as f32 / PANEL_COLS as f32;
            let uy = row as f32 / PANEL_ROWS as f32;
            let p = Vec2::new(-hw + ux * w, -hh + uy * h);
            let q = clamp_to_rounded_rect(p, w, h, r);

            // UVs come from the clamped point, so the artwork edges line up with
            // the panel edges and only the corners get trimmed. Texture V runs
            // downwards, hence `hh - q.y`.
            let u = panel_u((u0, u1), front, (q.x + hw) / w);
            line.push(builder.push(Vec3::new(q.x, q.y, z), Vec2::new(u, (hh - q.y) / h)));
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

/// The printed sleeve as a single mesh: front panel, spine and back panel, each
/// sampling its own slice of the wrap texture.
fn build_art(uv: WrapUv) -> Mesh {
    let mut builder = Builder::default();

    // Exactly the flat face of the shell: the case size less the chamfer, and
    // the same corner radius, because insetting a rounded rectangle leaves its
    // radius alone. Anything smaller would show plastic around the artwork.
    let w = CASE_W - 2.0 * ART_INSET;
    let h = CASE_H - 2.0 * ART_INSET;
    let r = CORNER_R;

    // Both faces of the shell are flat, so both panels sit just proud of them.
    let front_z = CASE_D * 0.5 + ART_LIFT;
    let back_z = -(CASE_D * 0.5 + ART_LIFT);

    panel_grid(&mut builder, w, h, r, front_z, true, uv.front());
    panel_grid(&mut builder, w, h, r, back_z, false, uv.back());
    spine_panel(&mut builder, uv.spine());

    builder.build()
}

/// Shrink-wrap displacement for a face, shared by the face grids and the rim so
/// the two stay watertight.
fn wrap_offset(p: Vec2, hw: f32, hh: f32, seed: f32) -> f32 {
    // The film bunches up where it has to fold around a corner.
    let corners = (p.x.abs() / hw).powi(6) * (p.y.abs() / hh).powi(6);
    WRAP_WRINKLE * (1.0 + 3.0 * corners) * wrinkles(p, seed)
}

/// Height of the film at `p`, for the front (`face = 1.0`) or back (`-1.0`).
fn wrap_z(p: Vec2, hw: f32, hh: f32, base_z: f32, face: f32, puff: f32, seed: f32) -> f32 {
    // Both faces are flat now that the pocket, the lip and the grip have gone,
    // so this is just the pillow and the wrinkles.
    let d = WRAP_PILLOW * puff + wrap_offset(p, hw, hh, seed);
    base_z + face * d
}

/// Build one warped face of the film and return its boundary loop, wound
/// anticlockwise, which the rim is stitched onto.
fn wrap_face(
    builder: &mut Builder,
    w: f32,
    h: f32,
    r: f32,
    base_z: f32,
    face: f32,
    seed: f32,
) -> Vec<u32> {
    let hw = w * 0.5;
    let hh = h * 0.5;

    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(WRAP_ROWS + 1);
    for row in 0..=WRAP_ROWS {
        let mut line = Vec::with_capacity(WRAP_COLS + 1);
        for col in 0..=WRAP_COLS {
            let ux = col as f32 / WRAP_COLS as f32;
            let uy = row as f32 / WRAP_ROWS as f32;
            let p = Vec2::new(-hw + ux * w, -hh + uy * h);
            let q = clamp_to_rounded_rect(p, w, h, r);

            // Puffs out in the middle of the face and settles flat at the rim.
            let puff = (PI * ux).sin() * (PI * uy).sin();
            let z = wrap_z(q, hw, hh, base_z, face, puff, seed);
            line.push(builder.push(Vec3::new(q.x, q.y, z), Vec2::ZERO));
        }
        grid.push(line);
    }

    for row in 0..WRAP_ROWS {
        for col in 0..WRAP_COLS {
            let a = grid[row][col];
            let b = grid[row][col + 1];
            let c = grid[row + 1][col + 1];
            let d = grid[row + 1][col];
            if face > 0.0 {
                builder.quad(a, b, c, d);
            } else {
                builder.quad(a, d, c, b);
            }
        }
    }

    let mut boundary = Vec::with_capacity(2 * (WRAP_COLS + WRAP_ROWS));
    // Bottom edge left-to-right, then up the right, back along the top and down
    // the left, so the loop is anticlockwise.
    boundary.extend(grid[0].iter().copied());
    boundary.extend(grid[1..].iter().map(|line| line[WRAP_COLS]));
    boundary.extend(grid[WRAP_ROWS][..WRAP_COLS].iter().rev().copied());
    boundary.extend(grid[1..WRAP_ROWS].iter().rev().map(|line| line[0]));
    boundary
}

/// The shrink-wrap film: two warped faces joined by a rim stitched to their
/// boundaries, so the film is watertight and slightly overhangs the case.
fn build_wrap() -> Mesh {
    let g = WRAP_GAP;
    let hd = CASE_D * 0.5 + g;
    let w = CASE_W + 2.0 * g;
    let h = CASE_H + 2.0 * g;
    let r = CORNER_R + g;

    let mut builder = Builder::default();
    let front = wrap_face(&mut builder, w, h, r, hd, 1.0, 0.0);
    // A different seed so the two sides do not wrinkle identically.
    let back = wrap_face(&mut builder, w, h, r, -hd, -1.0, 13.7);

    // The rim reuses the faces' own boundary points, so it meets them exactly
    // instead of leaving a seam.
    let points: Vec<Vec2> = front
        .iter()
        .map(|&i| {
            let p = Vec3::from(builder.positions[i as usize]);
            Vec2::new(p.x, p.y)
        })
        .collect();

    let count = points.len();
    let mid: Vec<u32> = (0..count)
        .map(|k| {
            // Outward normal of the boundary polygon, averaged across the two
            // edges that meet at this vertex.
            let prev = points[(k + count - 1) % count];
            let cur = points[k];
            let next = points[(k + 1) % count];
            let e1 = cur - prev;
            let e2 = next - cur;
            let out = Vec2::new(e1.y, -e1.x).normalize_or_zero()
                + Vec2::new(e2.y, -e2.x).normalize_or_zero();
            let p = cur + out.normalize_or_zero() * 0.0015;
            builder.push(Vec3::new(p.x, p.y, 0.0), Vec2::ZERO)
        })
        .collect();

    builder.loft(&back, &mid);
    builder.loft(&mid, &front);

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
    /// [`WrapUv`] is baked into the mesh's UVs.
    pub art: Vec<Handle<Mesh>>,
    pub wrap: Handle<Mesh>,
}

impl CaseMeshes {
    /// `wrap_uvs` holds the panel boundaries for each game's sleeve.
    pub fn build(meshes: &mut Assets<Mesh>, wrap_uvs: &[WrapUv]) -> Self {
        Self {
            shell: meshes.add(build_shell()),
            art: wrap_uvs
                .iter()
                .map(|uv| meshes.add(build_art(*uv)))
                .collect(),
            wrap: meshes.add(build_wrap()),
        }
    }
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
        for inset in [-WRAP_GAP, 0.0, EDGE_BEVEL, 2.0 * EDGE_BEVEL, 0.05] {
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

        let art = positions(&build_art(WrapUv::FALLBACK));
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

    #[test]
    fn the_wrap_overhangs_the_case() {
        let points = positions(&build_wrap());
        let widest = points.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        let deepest = points.iter().map(|p| p[2]).fold(f32::MIN, f32::min);
        assert!(widest >= CASE_W * 0.5 + WRAP_GAP * 0.5);
        assert!(deepest <= -(CASE_D * 0.5 + WRAP_GAP * 0.5));
    }

    fn normals(mesh: &Mesh) -> Vec<[f32; 3]> {
        match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(normals)) => normals.clone(),
            other => panic!("unexpected normal data: {other:?}"),
        }
    }

    #[test]
    fn the_back_panel_faces_away_from_the_front() {
        let mesh = build_art(WrapUv::FALLBACK);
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
        let points = positions(&build_art(WrapUv::FALLBACK));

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

    #[test]
    fn meshes_are_well_formed() {
        for mesh in [build_shell(), build_art(WrapUv::FALLBACK), build_wrap()] {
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
}
