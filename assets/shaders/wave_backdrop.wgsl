// The backdrop: an XMB-style wave, painted in screen space.
//
// The camera sits inside a big sphere (see `backdrop::spawn_backdrop`), and this
// paints that sphere by where a fragment lands on the *screen* rather than by
// where it sits on the sphere. The wave is a flat sheet of light behind the
// interface, the way the PS5's is: it does not slide sideways as the row moves,
// it has no seam where the sphere's UVs meet, and it costs nothing to keep it
// that way.
//
// Seven ribbons. Each is a sine line across the frame, lit on one side of itself
// and fading away on the other, so a ribbon reads as a soft edge rather than as
// a stripe. Three broad blue ones cross the middle, three thinner cyan ones
// lower down, and one wide faint one underneath. They are added together, and
// the result is allowed past 1.0, which is where the camera's bloom finds it.
//
// Heights are given in screen units with **y up**, so 0.50 is the middle of the
// frame and 0.30 is the lower third, and they are read off the same way the
// concept art's band of light is: the ribbons belong behind the row and above
// the floor line, not at the very top of the frame.

#import bevy_pbr::{
    mesh_view_bindings::{view, globals},
    forward_io::VertexOutput,
}

// One ribbon: a sine of `frequency` cycles across the frame, travelling at
// `speed`, `width` tall, lit on the side of itself that `invert` chooses and
// cut off by `sharpness`. `amplitude` is how far the line wanders from `offset`.
fn wave(
    uv: vec2<f32>,
    time: f32,
    speed: f32,
    frequency: f32,
    amplitude: f32,
    offset: f32,
    width: f32,
    sharpness: f32,
    invert: bool,
    color: vec3<f32>,
) -> vec3<f32> {
    let angle = -time * speed * frequency
        + uv.x * 2.0;

    let wave_y = sin(angle) * amplitude + offset;
    let delta = wave_y - uv.y;

    var distance = abs(delta);

    // Fade on one side only: quadrupling the distance on the other side puts it
    // straight past the falloff, so that side goes dark instead of glowing.
    if (invert && delta > 0.0) {
        distance *= 4.0;
    }

    if (!invert && delta < 0.0) {
        distance *= 4.0;
    }

    let falloff = 1.0 - smoothstep(
        0.0,
        width * 1.5,
        distance
    );

    let intensity = pow(
        clamp(falloff, 0.0, 1.0),
        sharpness
    );

    return color * intensity;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // The fragment's own position in the render target, and the viewport in the
    // same pixels. Both are physical pixels, so the wave is the same shape at
    // any window size and survives a resize without being told about it.
    let resolution = view.viewport.zw;
    let screen = in.position.xy - view.viewport.xy;

    // y up, to match the heights below.
    let uv = vec2<f32>(screen.x, resolution.y - screen.y) / resolution;
    let time = globals.time;

    // Deep blue base. Its own value, unaltered: measured over the top 18% of the
    // frame — above the cases, where the backdrop is all there is — this lands
    // within a couple of counts of the concept art's own sky (see
    // `scripts/measure_backdrop.py` for the numbers on both).
    var background = vec3<f32>(
        0.005,
        0.015,
        0.055
    );

    // Subtle blue atmospheric glow, low and to the left of centre, which is where
    // the concept art's own light sits.
    //
    // The one value taken up rather than kept. With the shader's own glow the
    // frame's median luminance comes out at 46, where the backdrop this replaced
    // measured 53 and the concept art 71: the light the concept spreads over the
    // lower half is what the cases and their reflections are seen against.
    // Raised like this the median comes back to 52, and the top of the frame is
    // left where it was — 47, against the concept's 46 and the old backdrop's 37.
    // See `scripts/measure_backdrop.py` for all of it.
    let glow = exp(
        -length((uv - vec2<f32>(0.5, 0.35))
        * vec2<f32>(1.0, 1.5)) * 2.5
    );

    background += vec3<f32>(
        0.05,
        0.09,
        0.26
    ) * glow;

    var waves = vec3<f32>(0.0);

    // Main blue wave layers.
    waves += wave(
        uv, time, 0.2, 0.20,
        0.20, 0.50, 0.10, 15.0,
        false, vec3<f32>(0.04, 0.20, 0.85)
    );

    waves += wave(
        uv, time, 0.4, 0.40,
        0.15, 0.50, 0.10, 17.0,
        false, vec3<f32>(0.02, 0.45, 1.0)
    );

    waves += wave(
        uv, time, 0.3, 0.60,
        0.15, 0.50, 0.05, 23.0,
        false, vec3<f32>(0.10, 0.65, 1.0)
    );

    // Lower flowing cyan layers.
    waves += wave(
        uv, time, 0.1, 0.26,
        0.07, 0.30, 0.10, 17.0,
        true, vec3<f32>(0.02, 0.25, 0.75)
    );

    waves += wave(
        uv, time, 0.3, 0.36,
        0.07, 0.30, 0.10, 17.0,
        true, vec3<f32>(0.02, 0.55, 1.0)
    );

    waves += wave(
        uv, time, 0.5, 0.46,
        0.07, 0.30, 0.05, 23.0,
        true, vec3<f32>(0.10, 0.75, 1.0)
    );

    waves += wave(
        uv, time, 0.2, 0.58,
        0.05, 0.30, 0.20, 15.0,
        true, vec3<f32>(0.15, 0.35, 1.0)
    );

    // Additive blending with the background.
    let final_color = background + waves;

    return vec4<f32>(
        final_color,
        1.0
    );
}
