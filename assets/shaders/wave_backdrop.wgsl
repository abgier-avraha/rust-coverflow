// The launcher backdrop: the lit canvas, the top-right geometry, the ribbons and the
// bottom-left dot matrix the cases are shown in front of.
//
// This is the web build's shader — `web/backdrop` and the GitHub Pages demo — kept in step
// with it. Two things differ from the GLSL it came from. The frame's size is Bevy's
// viewport rather than a fixed `iResolution`, and the clock is `globals.time` rather than
// `u_time`; the coordinates are the web shader's own, `p` running 0..1 with y up.
//
// The third difference is the one that matters for how it looks: Bevy renders in linear
// light and writes to an sRGB target, so the GPU applies a linear-to-sRGB conversion to
// whatever this returns (see `bevy_core_pipeline::tonemapping`). A WebGL canvas does no
// such thing — the numbers are the pixel. To make Bevy draw the same pixels the web does,
// the finished colour is decoded sRGB-to-linear on the way out, so the GPU's conversion
// lands it back on the web shader's own value.

#import bevy_pbr::{
    mesh_view_bindings::{view, globals},
    forward_io::VertexOutput,
}

// Hermite smoothstep, computed directly rather than through the builtin, which is only
// defined when the first edge is below the second and is used reversed all over this
// shader.
fn ss(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

// sRGB-to-linear, the exact inverse of the conversion the GPU applies when this is written
// to Bevy's sRGB target. Without it the backdrop comes out washed out and grey next to the
// web build, which is a display the same numbers look darker and more saturated on.
fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / vec3<f32>(12.92);
    let hi = pow((c + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
    return select(lo, hi, c > vec3<f32>(0.04045));
}

// A 2D rotation matrix, as GLSL's `mat2(c, -s, s, c)` would build it.
fn rot(a: f32) -> mat2x2<f32> {
    let s = sin(a);
    let c = cos(a);
    return mat2x2<f32>(vec2<f32>(c, -s), vec2<f32>(s, c));
}

// Rounded box, signed distance.
fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// Rounded (equilateral) triangle, signed distance.
fn sd_rounded_triangle(p_in: vec2<f32>, r: f32, roundness: f32) -> f32 {
    let k: f32 = 1.7320508; // sqrt(3.0)
    var p = p_in;
    p.x = abs(p.x) - r;
    p.y = p.y + r / k;
    if p.x + k * p.y > 0.0 {
        p = vec2<f32>(p.x - k * p.y, -k * p.x - p.y) / 2.0;
    }
    p.x -= clamp(p.x, -2.0 * r, 0.0);
    return -length(p) * sign(p.y) - roundness;
}

// Circle, signed distance.
fn sd_circle(p: vec2<f32>, r: f32) -> f32 {
    return length(p) - r;
}

// A stroked outline, with a faint bloom around it.
fn draw_outline(sdf_dist: f32, half_stroke: f32, aa: f32, bloom_strength: f32) -> f32 {
    let d = abs(sdf_dist) - half_stroke;
    let core = ss(aa, -aa, d);
    let bloom = exp(-max(d, 0.0) * 120.0) * bloom_strength;
    return clamp(core + bloom, 0.0, 1.0);
}

// A ribbon filled between two wave curves, plus thin crisp edge lines.
fn draw_band(
    p: vec2<f32>,
    y1: f32,
    y2: f32,
    col_bot: vec3<f32>,
    col_top: vec3<f32>,
    line_col1: vec3<f32>,
    line_col2: vec3<f32>,
    line_thick1: f32,
    line_thick2: f32,
    fill_opacity: f32,
    line_opacity1: f32,
    line_opacity2: f32,
) -> vec3<f32> {
    let aa = 0.0018;
    let y_top = max(y1, y2);
    let y_bot = min(y1, y2);

    let d_band = max(p.y - y_top, y_bot - p.y);
    let band_mask = ss(aa, -aa, d_band);

    let span = max(y_top - y_bot, 0.0001);
    let t_band = clamp((p.y - y_bot) / span, 0.0, 1.0);

    var fill = mix(col_bot, col_top, ss(0.0, 1.0, t_band));
    fill += col_top * 0.24 * pow(max(t_band, 0.0001), 2.8);

    let l1 = ss(line_thick1 + aa, line_thick1 - aa * 0.5, abs(p.y - y1))
        + exp(-abs(p.y - y1) * 210.0) * 0.32;
    let l2 = ss(line_thick2 + aa, line_thick2 - aa * 0.5, abs(p.y - y2))
        + exp(-abs(p.y - y2) * 210.0) * 0.28;

    var out_col = fill * band_mask * fill_opacity;
    out_col += line_col1 * l1 * line_opacity1;
    out_col += line_col2 * l2 * line_opacity2;
    return out_col;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let resolution = view.viewport.zw;
    let screen = in.position.xy - view.viewport.xy;

    // The web shader's own coordinates, `gl_FragCoord` y=0 at the bottom, which is what
    // this flip reproduces.
    let p = vec2<f32>(screen.x, resolution.y - screen.y) / resolution;
    let aspect = resolution.x / resolution.y;
    let uv = (p - vec2<f32>(0.5)) * vec2<f32>(aspect, 1.0);
    let t = globals.time;

    // ---------------------------------------------------------------------
    // 1. BASE CANVAS & AMBIENT LIGHTING
    // ---------------------------------------------------------------------
    let top_navy = vec3<f32>(0.008, 0.025, 0.145);
    let mid_royal = vec3<f32>(0.028, 0.155, 0.490);
    let mid_cobalt = vec3<f32>(0.055, 0.275, 0.760);
    let bot_navy = vec3<f32>(0.012, 0.055, 0.240);
    let bot_plum = vec3<f32>(0.220, 0.020, 0.260);

    // Vertical gradient: deep navy top, glowing cobalt centre, dark navy floor.
    var col = mix(bot_navy, top_navy, ss(0.15, 0.92, p.y));
    let mid_band = exp(-pow((p.y - 0.52) * 2.5, 2.0));
    col = mix(col, mid_royal, mid_band * 0.72);
    col = mix(col, mid_cobalt, mid_band * (1.0 - 0.55 * abs(p.x - 0.48)) * 0.62);

    // Darken the upper edges slightly for contrast.
    col = mix(
        col,
        top_navy,
        ss(0.58, 0.98, p.y) * ss(0.12, 0.68, abs(p.x - 0.5)),
    );

    // Bottom-right plum/magenta ambient bounce.
    col = mix(col, bot_plum, ss(0.48, 0.98, p.x) * ss(0.48, 0.0, p.y) * 0.80);

    // Soft centre radial glow, behind the focal card.
    let halo_blue = exp(-length((p - vec2<f32>(0.50, 0.56)) * vec2<f32>(1.15, 1.85)) * 3.2);
    let halo_violet = exp(-length((p - vec2<f32>(0.50, 0.50)) * vec2<f32>(1.70, 2.30)) * 4.0);
    col += vec3<f32>(0.06, 0.24, 0.75) * halo_blue * 0.45;
    col += vec3<f32>(0.24, 0.08, 0.48) * halo_violet * 0.30;

    // ---------------------------------------------------------------------
    // 2. TOP-RIGHT GEOMETRIC SHAPES (square, triangle, circle)
    // ---------------------------------------------------------------------
    let shape_col = vec3<f32>(0.095, 0.335, 0.880);
    let half_stroke = 0.0105;
    let aa = 0.0024;
    let bloom = 0.24;

    let sq_center =
        vec2<f32>((0.722 - 0.5) * aspect, 0.395) + vec2<f32>(0.0, sin(t * 0.60) * 0.005);
    let sq_p = rot(-0.18 + sin(t * 0.25) * 0.025) * (uv - sq_center);
    let sq_mask = draw_outline(
        sd_rounded_box(sq_p, vec2<f32>(0.060), 0.008),
        half_stroke,
        aa,
        bloom,
    );

    let tri_center =
        vec2<f32>((0.822 - 0.5) * aspect, 0.365) + vec2<f32>(0.0, cos(t * 0.55 + 1.0) * 0.005);
    let tri_p = rot(-0.24 + cos(t * 0.22) * 0.025) * (uv - tri_center);
    let tri_mask = draw_outline(
        sd_rounded_triangle(tri_p, 0.068, 0.006),
        half_stroke,
        aa,
        bloom,
    );

    let cir_center =
        vec2<f32>((0.916 - 0.5) * aspect, 0.255) + vec2<f32>(0.0, sin(t * 0.50 + 2.0) * 0.005);
    let cir_mask = draw_outline(sd_circle(uv - cir_center, 0.062), half_stroke, aa, bloom);

    // Per-shape brightness weighting, matching the reference's fade toward the right edge.
    let shapes = clamp(sq_mask * 0.95 + tri_mask * 1.0 + cir_mask * 0.68, 0.0, 1.0);
    let shape_fade = ss(0.54, 0.72, p.y) * ss(0.58, 0.68, p.x);
    col = mix(col, col + shape_col, shapes * shape_fade * 0.82);

    // ---------------------------------------------------------------------
    // 3. RIBBONS
    // ---------------------------------------------------------------------

    // Ribbon 0: crisp bright-blue swoosh in the very top-left corner.
    let b0_top = 1.05;
    let b0_bot = 0.86 + 1.45 * p.x + 0.012 * sin(p.x * 6.0 - t * 0.35);
    let b0_fade = 1.0 - ss(0.04, 0.16, p.x);
    col += draw_band(
        p,
        b0_top,
        b0_bot,
        vec3<f32>(0.04, 0.36, 0.96),
        vec3<f32>(0.14, 0.62, 1.00),
        vec3<f32>(0.0),
        vec3<f32>(0.35, 0.78, 1.00),
        0.0,
        0.0020,
        0.55 * b0_fade,
        0.0,
        0.70 * b0_fade,
    );

    // Ribbon 1: upper-left diagonal blue sweep.
    let b1_top = 0.80 - 0.82 * p.x + 0.18 * p.x * p.x + 0.018 * sin(p.x * 3.0 - t * 0.30);
    let b1_bot = 0.60 - 0.76 * p.x + 0.20 * p.x * p.x + 0.015 * cos(p.x * 3.4 + t * 0.25);
    let b1_fade = 1.0 - ss(0.24, 0.62, p.x);
    col += draw_band(
        p,
        b1_top,
        b1_bot,
        vec3<f32>(0.02, 0.16, 0.58),
        vec3<f32>(0.06, 0.36, 0.92),
        vec3<f32>(0.24, 0.65, 1.00),
        vec3<f32>(0.10, 0.40, 0.90),
        0.0020,
        0.0014,
        0.42 * b1_fade,
        0.55 * b1_fade,
        0.22 * b1_fade,
    );

    // Ribbon 2: lower-left sweeping cyan-blue ribbon.
    let b2_top = 0.29 - 0.22 * ss(0.0, 0.58, p.x) + 0.010 * sin(p.x * 4.2 - t * 0.38);
    let b2_bot = 0.11
        + 0.065 * sin(clamp(p.x * 3.4, 0.0, 2.6))
        - 0.06 * p.x
        + 0.008 * cos(p.x * 4.8 + t * 0.34);
    let b2_fade = 1.0 - ss(0.55, 0.85, p.x);
    col += draw_band(
        p,
        b2_top,
        b2_bot,
        vec3<f32>(0.02, 0.20, 0.72),
        vec3<f32>(0.07, 0.48, 1.00),
        vec3<f32>(0.38, 0.84, 1.00),
        vec3<f32>(0.24, 0.68, 1.00),
        0.0022,
        0.0016,
        0.54 * b2_fade,
        0.95 * b2_fade,
        0.55 * b2_fade,
    );

    // Secondary soft lower-left accent wave underneath Ribbon 2.
    let b2_sub_top = 0.21 - 0.18 * ss(0.0, 0.48, p.x) + 0.008 * cos(p.x * 4.8 + t * 0.32);
    let b2_sub_bot = 0.02
        + 0.05 * sin(clamp(p.x * 3.8, 0.0, 2.5))
        + 0.006 * sin(p.x * 5.2 - t * 0.30);
    let b2_sub_fade = 1.0 - ss(0.45, 0.76, p.x);
    col += draw_band(
        p,
        b2_sub_top,
        b2_sub_bot,
        vec3<f32>(0.01, 0.08, 0.36),
        vec3<f32>(0.04, 0.26, 0.78),
        vec3<f32>(0.18, 0.55, 0.98),
        vec3<f32>(0.0),
        0.0014,
        0.0,
        0.32 * b2_sub_fade,
        0.35 * b2_sub_fade,
        0.0,
    );

    // Bottom-right concave-up magenta & violet arcs.
    let arc1 = 0.42 * pow(max(clamp((p.x - 0.50) / 0.50, 0.0, 1.0), 0.0001), 1.80)
        + 0.008 * sin(p.x * 4.5 - t * 0.42);
    let arc2 = 0.31 * pow(max(clamp((p.x - 0.64) / 0.36, 0.0, 1.0), 0.0001), 1.60)
        + 0.007 * cos(p.x * 5.2 + t * 0.40);
    let arc3 = 0.15 * pow(max(clamp((p.x - 0.78) / 0.22, 0.0, 1.0), 0.0001), 1.40)
        + 0.005 * sin(p.x * 6.0 - t * 0.48);

    // Ribbon 3: upper translucent lavender-violet sweep.
    let b3_fade = ss(0.50, 0.68, p.x);
    col += draw_band(
        p,
        arc1,
        arc2,
        vec3<f32>(0.28, 0.05, 0.48),
        vec3<f32>(0.68, 0.16, 0.68),
        vec3<f32>(0.92, 0.52, 0.94),
        vec3<f32>(1.00, 0.65, 0.92),
        0.0018,
        0.0022,
        0.48 * b3_fade,
        0.62 * b3_fade,
        0.0,
    );

    // Ribbon 4: main vivid hot-pink corner ribbon.
    let b4_fade = ss(0.64, 0.77, p.x);
    col += draw_band(
        p,
        arc2,
        arc3,
        vec3<f32>(0.52, 0.04, 0.48),
        vec3<f32>(1.00, 0.12, 0.60),
        vec3<f32>(1.00, 0.72, 0.94),
        vec3<f32>(0.98, 0.32, 0.74),
        0.0024,
        0.0016,
        0.84 * b4_fade,
        1.15 * b4_fade,
        0.52 * b4_fade,
    );

    // Ribbon 5: deepest bottom-right magenta-plum corner fill.
    let b5_fade = ss(0.78, 0.90, p.x);
    col += draw_band(
        p,
        arc3,
        -0.02,
        vec3<f32>(0.20, 0.02, 0.28),
        vec3<f32>(0.76, 0.08, 0.52),
        vec3<f32>(0.95, 0.30, 0.72),
        vec3<f32>(0.0),
        0.0014,
        0.0,
        0.70 * b5_fade,
        0.0,
        0.0,
    );

    // ---------------------------------------------------------------------
    // 4. BOTTOM-LEFT DOT MATRIX (6 x 5)
    // ---------------------------------------------------------------------
    let cells = vec2<f32>(6.0, 5.0);
    let grid_h = 0.145;
    let grid_w = (cells.x / cells.y) * grid_h / aspect;
    let grid_origin = vec2<f32>(0.018, 0.022);

    if p.x >= grid_origin.x
        && p.x <= grid_origin.x + grid_w
        && p.y >= grid_origin.y
        && p.y <= grid_origin.y + grid_h
    {
        let g_uv = (p - grid_origin) / vec2<f32>(grid_w, grid_h);
        let cell_id = floor(g_uv * cells);
        let cell_local = fract(g_uv * cells) - vec2<f32>(0.5);
        let d = length(cell_local);

        let dot_core = ss(0.18, 0.11, d);
        let dot_halo = exp(-d * 6.0) * 0.40;

        let fade_x = 1.0 - ss(0.0, 5.5, cell_id.x);
        let fade_y = 1.0 - ss(0.0, 4.5, cell_id.y);
        let pulse = 0.86 + 0.14 * sin(t * 1.6 - cell_id.x * 0.5 - cell_id.y * 0.5);

        let dot_col = vec3<f32>(0.20, 0.55, 1.00);
        col += dot_col * (dot_core + dot_halo) * fade_x * fade_y * pulse * 0.85;
    }

    // ---------------------------------------------------------------------
    // 5. SUBTLE VIGNETTE & ANTI-BANDING DITHER
    // ---------------------------------------------------------------------
    let centered = p - vec2<f32>(0.5);
    col *= 1.0 - 0.22 * dot(centered, centered);

    let dither = fract(sin(dot(in.position.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    col += vec3<f32>((dither - 0.5) / 255.0);

    // Back to linear, so Bevy's sRGB target puts the web shader's own pixels on screen.
    return vec4<f32>(srgb_to_linear(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}
