
#import bevy_pbr::{
    mesh_view_bindings::{view, globals},
    forward_io::VertexOutput,
}

/// A straight light shaft with a soft outer glow and bright inner core.
/// The entire shaft moves vertically without bending.
fn shaft(
    uv: vec2<f32>,
    slope: f32,
    height: f32,
    width: f32,
    sharpness: f32,
    colour: vec3<f32>,
    intensity: f32,
) -> vec3<f32> {
    let distance = abs(uv.y - (height + slope * (uv.x - 0.5)));

    let skirt = 1.0 - smoothstep(0.0, width * 2.3, distance);
    let core = 1.0 - smoothstep(0.0, width * 0.19, distance);
    let inner = 1.0 - smoothstep(0.0, width * 0.55, distance);

    // Wide atmospheric glow.
    let halo = exp(-pow(distance / (width * 1.7), 2.0) * 2.0);

    // Brightness fades towards the right.
    let fade = mix(
        0.42,
        1.0,
        1.0 - smoothstep(0.12, 0.96, uv.x)
    );

    let glow =
        pow(clamp(skirt, 0.0, 1.0), sharpness) * 0.50
        + inner * 0.55
        + core * 1.35
        + halo * 0.65;

    return colour * glow * fade * intensity;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let resolution = view.viewport.zw;
    let screen = in.position.xy - view.viewport.xy;

    // Screen-space coordinates, Y up.
    let uv = vec2<f32>(
        screen.x,
        resolution.y - screen.y
    ) / resolution;

    let time = globals.time;

    // --------------------------------------------------
    // BASE ENVIRONMENT
    // --------------------------------------------------

    var colour = vec3<f32>(0.002, 0.004, 0.016);

    // Breathing blue floor illumination.
    let breath = 1.0 + 0.10 * sin(time * 0.35);

    let pool = exp(
        -length(
            (uv - vec2<f32>(0.34, 0.02))
            * vec2<f32>(2.2, 3.6)
        ) * 3.0
    ) * breath;

    colour += vec3<f32>(0.025, 0.180, 0.800) * pool;

    // Subtle illumination behind the interface.
    let fill = exp(
        -length(
            (uv - vec2<f32>(0.78, 0.42))
            * vec2<f32>(1.1, 1.2)
        ) * 3.2
    );

    colour += vec3<f32>(0.008, 0.045, 0.200) * fill;

    // --------------------------------------------------
    // SIX INDEPENDENTLY MOVING LIGHT BANDS
    // --------------------------------------------------

    // Band 1: Upper blue shaft.
    let drift1 = 0.055 * sin(time * 0.55);

    colour += shaft(
        uv,
        0.27,
        0.70 + drift1,
        0.040,
        2.3,
        vec3<f32>(0.10, 0.48, 1.65),
        1.0
    );

    // Band 2: Bright cyan shaft.
    let drift2 = 0.070 * sin(time * -0.46 + 1.7);

    colour += shaft(
        uv,
        0.17,
        0.57 + drift2,
        0.030,
        2.5,
        vec3<f32>(0.12, 0.65, 2.25),
        1.15
    );

    // Band 3: Middle blue shaft.
    let drift3 = 0.060 * sin(time * 0.42 + 3.2);

    colour += shaft(
        uv,
        -0.10,
        0.43 + drift3,
        0.032,
        2.2,
        vec3<f32>(0.12, 0.42, 1.55),
        1.05
    );

    // Band 4: Bright cyan shaft.
    let drift4 = 0.075 * sin(time * -0.38 + 4.1);

    colour += shaft(
        uv,
        0.19,
        0.35 + drift4,
        0.026,
        2.7,
        vec3<f32>(0.10, 0.62, 2.10),
        1.10
    );

    // Band 5: Lower blue shaft.
    let drift5 = 0.045 * sin(time * 0.50 + 2.5);

    colour += shaft(
        uv,
        -0.04,
        0.25 + drift5,
        0.023,
        2.5,
        vec3<f32>(0.08, 0.38, 1.80),
        1.10
    );

    // Band 6: Bottom atmospheric shaft.
    let drift6 = 0.065 * sin(time * -0.32 + 5.1);

    colour += shaft(
        uv,
        0.06,
        0.15 + drift6,
        0.034,
        2.0,
        vec3<f32>(0.10, 0.52, 1.80),
        1.0
    );

    // --------------------------------------------------
    // VIGNETTE
    // --------------------------------------------------

    let centred = length(
        (uv - vec2<f32>(0.5, 0.55))
        * vec2<f32>(1.15, 1.0)
    );

    colour *= mix(
        1.0,
        0.16,
        smoothstep(0.25, 1.05, centred)
    );
    
    colour *= 0.2;

    return vec4<f32>(colour, 1.0);
}
