// The backdrop: a dark room with bands of blue light in it, painted in screen space.
//
// The camera sits inside a big sphere (see `backdrop::spawn_backdrop`), and this paints
// that sphere by where a fragment lands on the *screen* rather than by where it sits on the
// sphere. The light is a flat sheet behind the interface that way: it does not slide
// sideways as the row moves, it has no seam where the sphere's UVs meet, and it resizes
// with the window without being told.
//
// Three things make the picture, and their strengths are deliberately unequal:
//
//   * a near-black navy field, which is most of the frame, darker at the corners;
//   * a wide pool of blue lying on the floor behind the row — the brightest thing here,
//     and the light the case and its reflection are seen against;
//   * a few broad shafts crossing the upper half at a tilt, each with a bright core and a
//     soft skirt, added on top of all of it.
//
// Heights are in screen units with y up: 0.0 is the bottom edge of the frame, 0.5 its
// middle, and the floor line the row stands on is around 0.22. Colours are allowed well
// past 1.0 on purpose — the camera is HDR and its bloom is thresholded, so a core that
// reaches 2.0 is what makes a shaft read as light rather than as paint.

#import bevy_pbr::{
    mesh_view_bindings::{view, globals},
    forward_io::VertexOutput,
}

/// One shaft of light: a line of the given `slope` through `height`, `width` tall where it
/// is soft and a fraction of that where it is bright.
///
/// The tilt is taken about the middle of the frame, so a slope turns the shaft rather than
/// also lifting or dropping it.
fn shaft(
    uv: vec2<f32>,
    slope: f32,
    height: f32,
    width: f32,
    sharpness: f32,
    colour: vec3<f32>,
) -> vec3<f32> {
    let distance = abs(uv.y - (height + slope * (uv.x - 0.5)));

    let skirt = 1.0 - smoothstep(0.0, width, distance);
    let core = 1.0 - smoothstep(0.0, width * 0.22, distance);

    return colour * (pow(clamp(skirt, 0.0, 1.0), sharpness) * 0.40 + core * 1.05);
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // The fragment's own position in the render target, and the viewport in the same
    // pixels. Both are physical pixels, so the light is the same shape at any window size.
    let resolution = view.viewport.zw;
    let screen = in.position.xy - view.viewport.xy;

    // y up, to match the heights below.
    let uv = vec2<f32>(screen.x, resolution.y - screen.y) / resolution;
    let time = globals.time;

    // The field: almost black, and blue rather than grey, so everything added to it reads
    // as light rather than as haze over a grey room.
    var colour = vec3<f32>(0.002, 0.005, 0.018);

    // The pool: an ellipse lying low and left of centre, narrow enough that the corners of the
    // frame stay dark — it is the light the row stands in, not a wash over the room. Breathing
    // slowly, which is the only motion the floor has.
    let breath = 1.0 + 0.10 * sin(time * 0.35);
    let pool = exp(-length((uv - vec2<f32>(0.34, 0.02)) * vec2<f32>(2.2, 3.6)) * 3.0) * breath;
    colour += vec3<f32>(0.020, 0.150, 0.660) * pool;

    // A softer fill behind the panel, right of centre, so that the glass has light behind it
    // rather than being a hole in the picture.
    let fill = exp(-length((uv - vec2<f32>(0.78, 0.42)) * vec2<f32>(1.1, 1.2)) * 3.2);
    colour += vec3<f32>(0.008, 0.038, 0.170) * fill;

    // Two shafts crossing the upper half, and one lying on the floor line. Light in a few
    // places and darkness between them is what the reference has, and what a vignette alone
    // cannot do. Both upper ones are brightest at the left and fade out to the right.
    let drift = 0.012 * sin(time * 0.12);
    let leftward = mix(0.30, 1.0, 1.0 - smoothstep(0.15, 0.95, uv.x));
    colour += shaft(uv, 0.30, 0.66 + drift, 0.045, 2.4, vec3<f32>(0.090, 0.480, 1.700)) * leftward;
    colour += shaft(uv, 0.20, 0.45 - drift, 0.030, 2.8, vec3<f32>(0.160, 0.720, 2.300)) * leftward;

    // The floor line: a soft, bright band lying where a case's feet are. It is the light the
    // case and its reflection are standing in, so it has to sit at the feet rather than below
    // them — 0.28 up the frame, which is where the details put the foot of the case.
    colour += shaft(uv, 0.0, 0.28, 0.020, 2.0, vec3<f32>(0.140, 0.520, 1.300));

    // Vignette: the corners fall away, which is what keeps the field from reading as a flat
    // sheet of navy. Centred a little above the middle, where the row is.
    let centred = length((uv - vec2<f32>(0.5, 0.55)) * vec2<f32>(1.15, 1.0));
    colour *= mix(1.0, 0.16, smoothstep(0.25, 1.05, centred));

    return vec4<f32>(colour, 1.0);
}