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
//! * [`CaseMeshes::front`] / [`CaseMeshes::back`] / [`CaseMeshes::spine`] -
//!   the printed artwork panels.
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
/// Width of the moulded plastic border around the printed cover.
pub const ART_BORDER: f32 = 0.042;
/// The printed cover sits a hair proud of the plastic beneath it.
const ART_LIFT: f32 = 0.002;
/// Depth of the shallow recess the cover sits in.
const POCKET: f32 = 0.004;

/// Height of the moulded grip ridge on the opening (right) edge.
const GRIP_RIDGE: f32 = 0.022;
/// Depth of the thumb scallop cut into the right-hand silhouette.
const GRIP_NOTCH: f32 = 0.040;

/// How far the shrink-wrap film stands off the case.
const WRAP_GAP: f32 = 0.0025;
/// How far the film puffs out in the middle of each face.
const WRAP_PILLOW: f32 = 0.007;
/// Amplitude of the wrinkle displacement.
const WRAP_WRINKLE: f32 = 0.0028;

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

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the opening grip is, as a 0..1 mask across the front face.
///
/// Peaks on the right-hand border and eases out before the top and bottom
/// corners so the ridge and scallop blend into the case.
fn grip_mask(p: Vec2) -> f32 {
    let x = p.x / (CASE_W * 0.5);
    let y = (p.y / (CASE_H * 0.5)).abs();
    smoothstep(0.86, 0.97, x) * (1.0 - smoothstep(0.55, 0.92, y))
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

/// The moulded plastic: rounded corners, chamfered faces, a shallow pocket for
/// the printed cover, and the modelled opening grip on the `+X` edge.
fn build_shell() -> Mesh {
    let hd = CASE_D * 0.5;
    let b = EDGE_BEVEL;
    let ab = ART_BORDER;

    // (z, inset, how much of the thumb scallop, how much of the grip ridge).
    // The ridge peaks part-way across the border and falls back to nothing on
    // either side, which is what makes it read as a moulded lip rather than a
    // soft swell.
    let spec = [
        (-hd, b, 1.0, 0.0),                    // back face, outer edge
        (-hd + b, 0.0, 1.0, 0.0),              // back shoulder
        (hd - b, 0.0, 1.0, 0.0),               // front shoulder
        (hd, b, 1.0, 0.0),                     // front edge of the chamfer
        (hd, b + (ab - b) * 0.30, 0.95, 0.35), // rising into the ridge
        (hd, b + (ab - b) * 0.62, 0.75, 1.0),  // crest of the grip ridge
        (hd, b + (ab - b) * 0.85, 0.45, 0.25),
        (hd, ab, 0.20, 0.0),         // inner edge of the border
        (hd - POCKET, ab, 0.0, 0.0), // floor of the cover pocket
    ];

    let mut builder = Builder::default();
    let rings: Vec<Vec<u32>> = spec
        .iter()
        .map(|&(z, inset, notch, ridge)| {
            let points: Vec<Vec3> = outline(CASE_W, CASE_H, CORNER_R, inset)
                .into_iter()
                .map(|p| {
                    let m = grip_mask(p);
                    Vec3::new(
                        p.x - GRIP_NOTCH * notch * m,
                        p.y,
                        z + GRIP_RIDGE * ridge * m,
                    )
                })
                .collect();
            builder.ring(&points)
        })
        .collect();

    for pair in rings.windows(2) {
        builder.loft(&pair[0], &pair[1]);
    }
    builder.cap(&rings[0], Vec3::new(0.0, 0.0, -hd), false);
    builder.cap(&rings[8], Vec3::new(0.0, 0.0, hd - POCKET), true);

    builder.build()
}

/// A flat, subdivided artwork panel filling a rounded rectangle.
///
/// `front` picks which way the panel faces; `flip_u` mirrors the artwork
/// horizontally, which is what the back cover needs to read correctly from
/// behind the case.
fn build_panel(w: f32, h: f32, r: f32, z: f32, front: bool, flip_u: bool) -> Mesh {
    let mut builder = Builder::default();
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

            // UVs come from the clamped point, so the artwork edges line up
            // with the panel edges and only the corners get trimmed. Texture
            // V runs downwards, hence `hh - q.y`.
            let mut uv = Vec2::new((q.x + hw) / w, (hh - q.y) / h);
            if flip_u {
                uv.x = 1.0 - uv.x;
            }
            line.push(builder.push(Vec3::new(q.x, q.y, z), uv));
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

    builder.build()
}

/// The printed spine: a flat panel lying on the `-X` wall.
fn build_spine() -> Mesh {
    let mut builder = Builder::default();

    // Just outside the wall so it never z-fights with the plastic.
    let x = -(CASE_W * 0.5) - ART_LIFT;
    let z = CASE_D * 0.5 - EDGE_BEVEL - 0.002;
    let y = CASE_H * 0.5 - ART_BORDER * 0.5;

    // Wound so the outward normal points along -X.
    let bl = builder.push(Vec3::new(x, -y, -z), Vec2::new(0.0, 1.0));
    let br = builder.push(Vec3::new(x, -y, z), Vec2::new(1.0, 1.0));
    let tr = builder.push(Vec3::new(x, y, z), Vec2::new(1.0, 0.0));
    let tl = builder.push(Vec3::new(x, y, -z), Vec2::new(0.0, 0.0));
    builder.quad(bl, br, tr, tl);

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
    let mut d = WRAP_PILLOW * puff + wrap_offset(p, hw, hh, seed);
    if face > 0.0 {
        // The film has to stretch over the moulded grip ridge.
        d += GRIP_RIDGE * grip_mask(p);
    }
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

/// Handles for the meshes that make up one case.
///
/// Built once and shared by every case entity; only the materials differ per
/// case.
#[derive(Resource, Clone)]
pub struct CaseMeshes {
    pub shell: Handle<Mesh>,
    pub front: Handle<Mesh>,
    pub back: Handle<Mesh>,
    pub spine: Handle<Mesh>,
    pub wrap: Handle<Mesh>,
}

impl CaseMeshes {
    pub fn build(meshes: &mut Assets<Mesh>) -> Self {
        let panel_w = CASE_W - 2.0 * ART_BORDER;
        let panel_h = CASE_H - 2.0 * ART_BORDER;
        let panel_r = (CORNER_R - ART_BORDER).max(0.0);
        let panel_z = CASE_D * 0.5 - POCKET + ART_LIFT;

        Self {
            shell: meshes.add(build_shell()),
            front: meshes.add(build_panel(panel_w, panel_h, panel_r, panel_z, true, false)),
            back: meshes.add(build_panel(
                panel_w, panel_h, panel_r, -panel_z, false, true,
            )),
            spine: meshes.add(build_spine()),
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
        for inset in [-WRAP_GAP, 0.0, EDGE_BEVEL, ART_BORDER, 0.05] {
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

    #[test]
    fn grip_relief_is_on_the_opening_edge_only() {
        assert_eq!(grip_mask(Vec2::new(-CASE_W * 0.5, 0.0)), 0.0);
        assert!(grip_mask(Vec2::new(CASE_W * 0.5, 0.0)) > 0.9);
        // It has to fade out before the corners.
        assert!(grip_mask(Vec2::new(CASE_W * 0.5, CASE_H * 0.5)) < 0.05);
    }

    #[test]
    fn opening_edge_is_scalloped_but_the_ends_are_not() {
        let shell = build_shell();
        let points = positions(&shell);

        // The straight walls sit at |z| = half thickness - bevel, so looking at
        // |z| < 0.06 picks them out and ignores the front and back faces.
        let middle = points
            .iter()
            .filter(|p| p[2].abs() < 0.06 && p[1].abs() < 0.05)
            .map(|p| p[0])
            .fold(f32::MIN, f32::max);
        let near_end = points
            .iter()
            .filter(|p| p[2].abs() < 0.06 && p[1].abs() > 0.85)
            .map(|p| p[0])
            .fold(f32::MIN, f32::max);

        assert!(
            near_end > middle + GRIP_NOTCH * 0.5,
            "grip scallop missing: middle = {middle}, near_end = {near_end}"
        );
    }

    #[test]
    fn the_wrap_overhangs_the_case() {
        let points = positions(&build_wrap());
        let widest = points.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        let deepest = points.iter().map(|p| p[2]).fold(f32::MIN, f32::min);
        assert!(widest >= CASE_W * 0.5 + WRAP_GAP * 0.5);
        assert!(deepest <= -(CASE_D * 0.5 + WRAP_GAP * 0.5));
    }

    #[test]
    fn meshes_are_well_formed() {
        for mesh in [
            build_shell(),
            build_panel(1.0, 1.0, 0.02, 0.0, true, false),
            build_panel(1.0, 1.0, 0.02, 0.0, false, true),
            build_spine(),
            build_wrap(),
        ] {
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
            assert!(indices.iter().all(|i| (i as usize) < vertex_count));
        }
    }
}
