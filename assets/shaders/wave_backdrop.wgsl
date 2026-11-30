
#import bevy_pbr::{
    mesh_view_bindings::{view, globals},
    forward_io::VertexOutput,
}

// --------------------------------------------------
// FLOWING SILK RIBBON
// --------------------------------------------------

fn ribbon(
    uv: vec2<f32>,
    time: f32,
    base: f32,
    amplitude: f32,
    frequency: f32,
    speed: f32,
    phase: f32,
    width: f32,
    colour: vec3<f32>,
    intensity: f32,
) -> vec3<f32> {

    let x = uv.x;

    // Multiple overlapping waves create organic movement.
    let wave =
        sin(x * frequency + time * speed + phase) * amplitude
        + sin(x * frequency * 0.48 - time * speed * 0.65 + phase) * amplitude * 0.32
        + sin(x * frequency * 1.7 + time * speed * 0.35 + phase) * amplitude * 0.08;

    let curve = base + wave;

    // Distance from the flowing ribbon centre.
    let distance = abs(uv.y - curve);

    // Slight variation in ribbon thickness.
    let local_width = width * (
        0.85 + 0.15 * sin(x * frequency * 0.7 + time * speed + phase)
    );

    // Soft outer atmosphere.
    let halo = exp(
        -pow(distance / (local_width * 3.8), 2.0) * 1.5
    );

    // Wide silky body.
    let body = 1.0 - smoothstep(
        local_width * 0.35,
        local_width * 1.8,
        distance
    );

    // Bright inner surface.
    let inner = 1.0 - smoothstep(
        0.0,
        local_width * 0.55,
        distance
    );

    // Fine luminous centre.
    let core = 1.0 - smoothstep(
        0.0,
        local_width * 0.12,
        distance
    );

    // Softly fade the ends of the ribbons.
    let edge_fade =
        smoothstep(0.0, 0.16, x)
        * (1.0 - smoothstep(0.82, 1.0, x));

    let glow =
        halo * 0.32
        + body * 0.45
        + inner * 0.85
        + core * 1.1;

    // Gentle lighting variation along the ribbon.
    let lighting = 0.78 + 0.22 * sin(
        x * frequency * 0.8 + time * speed + phase
    );

    return colour * glow * lighting * edge_fade * intensity;
}

// --------------------------------------------------
// FRAGMENT SHADER
// --------------------------------------------------

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {

    let resolution = view.viewport.zw;
    let screen = in.position.xy - view.viewport.xy;

    let uv = vec2<f32>(
        screen.x,
        resolution.y - screen.y
    ) / resolution;

    let time = globals.time;

    // --------------------------------------------------
    // DEEP SPACE BACKGROUND
    // --------------------------------------------------

    var colour = vec3<f32>(0.0015, 0.003, 0.015);

    // Subtle central blue atmosphere.
    let atmosphere = exp(
        -length(
            (uv - vec2<f32>(0.48, 0.52))
            * vec2<f32>(1.1, 1.5)
        ) * 2.8
    );

    colour += vec3<f32>(0.008, 0.035, 0.14) * atmosphere;

    // Blue illumination near the bottom.
    let floor_glow = exp(
        -length(
            (uv - vec2<f32>(0.35, 0.05))
            * vec2<f32>(1.7, 3.0)
        ) * 3.0
    );

    colour += vec3<f32>(0.012, 0.065, 0.28) * floor_glow;

    // --------------------------------------------------
    // RIBBON 1 — DEEP ELECTRIC BLUE
    // --------------------------------------------------

    colour += ribbon(
        uv, time,
        0.73,
        0.105,
        5.2,
        0.10,
        0.0,
        0.047,
        vec3<f32>(0.035, 0.16, 0.95),
        1.0
    );

    // --------------------------------------------------
    // RIBBON 2 — VIBRANT BLUE
    // --------------------------------------------------

    colour += ribbon(
        uv, time,
        0.59,
        0.13,
        4.5,
        -0.10,
        1.8,
        0.038,
        vec3<f32>(0.045, 0.30, 1.45),
        1.0
    );

    // --------------------------------------------------
    // RIBBON 3 — BRIGHT CYAN
    // --------------------------------------------------

    colour += ribbon(
        uv, time,
        0.46,
        0.105,
        5.8,
        0.10,
        3.5,
        0.027,
        vec3<f32>(0.06, 0.58, 2.0),
        1.0
    );

    // --------------------------------------------------
    // RIBBON 4 — CYAN / BLUE
    // --------------------------------------------------

    colour += ribbon(
        uv, time,
        0.34,
        0.13,
        4.2,
        -0.10,
        4.8,
        0.034,
        vec3<f32>(0.035, 0.36, 1.65),
        1.0
    );

    // --------------------------------------------------
    // RIBBON 5 — SUBTLE VIOLET ACCENT
    // --------------------------------------------------

    colour += ribbon(
        uv, time,
        0.22,
        0.085,
        5.0,
        0.10,
        5.4,
        0.025,
        vec3<f32>(0.16, 0.12, 0.85),
        0.8
    );

    // --------------------------------------------------
    // AMBIENT BLOOM
    // --------------------------------------------------

    let bloom = exp(
        -pow(
            abs(
                uv.y - (
                    0.48
                    + sin(uv.x * 5.0 + time * 0.25) * 0.12
                )
            ) / 0.24,
            2.0
        )
    );

    colour += vec3<f32>(0.005, 0.025, 0.11) * bloom;

    // --------------------------------------------------
    // CINEMATIC VIGNETTE
    // --------------------------------------------------

    // let centred = length(
    //     (uv - vec2<f32>(0.5, 0.5))
    //     * vec2<f32>(1.15, 1.0)
    // );

    // colour *= mix(
    //     1.0,
    //     0.18,
    //     smoothstep(0.28, 1.0, centred)
    // );

    return vec4<f32>(colour, 1.0);
}
