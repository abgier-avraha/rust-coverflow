// The backdrop, stretched over the frame.
//
// On a phone the wave is painted once into a texture — see `backdrop.rs` — and this is what
// puts it on the screen: one texture fetch per pixel, at the frame's own resolution. That is
// the whole of the saving. The expensive shader runs once rather than every frame, and this
// one, which is a fetch and nothing else, runs in its place.
//
// The sample is filtered, so a static gradient stretched over the frame reads as a gradient
// rather than as blocks. `smooth_sampler` in `library.rs` is where the filter is asked for.

#import bevy_pbr::{
    mesh_view_bindings::view,
    forward_io::VertexOutput,
}

@group(2) @binding(0) var screen_texture: texture_2d<f32>;
@group(2) @binding(1) var screen_sampler: sampler;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    // The fragment's position in the view, 0..1. Both this and the wave work from the same
    // convention — screen space, y down — so the two line up without a flip.
    let uv = in.position.xy / view.viewport.zw;
    return textureSample(screen_texture, screen_sampler, uv);
}
