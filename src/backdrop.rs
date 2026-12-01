//! The backdrop: the lit canvas, geometry, ribbons and dot matrix the cases sit in
//! front of.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::pbr::{
    Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, NotShadowCaster,
    NotShadowReceiver,
};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderRef, SpecializedMeshPipelineError,
};

/// The backdrop, in `assets/shaders/wave_backdrop.wgsl`.
///
/// Everything the backdrop looks like is in that file — the palette, the top-right
/// geometry, the ribbons and the bottom-left dot matrix. It is the web build's shader, kept
/// in step with it, and decodes to linear so Bevy's sRGB target draws the web's own pixels.
/// Nothing about it is a knob
/// on this side, because nothing about it is worth changing at runtime: it is painted in
/// screen space from the viewport, so it needs no uniform of its own, no texture, and no
/// per-frame update. `scripts/measure_backdrop.py` is how its brightness is checked
/// against the concept art.
pub(crate) const WAVE_SHADER: &str = "shaders/wave_backdrop.wgsl";

/// The wave, as a material. Carries no data: it is a shader and nothing else, so
/// the empty braces are the whole of it — the `AsBindGroup` derive wants named
/// fields even when there are none.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub(crate) struct WaveBackdrop {}

impl Material for WaveBackdrop {
    fn fragment_shader() -> ShaderRef {
        WAVE_SHADER.into()
    }

    /// Turn culling off, which is what makes this sphere usable at all.
    ///
    /// The camera sits *inside* the backdrop, so every face it can see is a back
    /// face: with the default front-face culling the whole sky is thrown away and
    /// the frame goes to the clear colour. `StandardMaterial` said the same thing
    /// with `cull_mode: None`; a custom material has no such field and has to say
    /// it here, in the pipeline descriptor.
    fn specialize(
        _pipeline: &MaterialPipeline<Self>,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Adds the wave's shader to the app, so the sphere below can wear it.
pub(crate) fn wave_backdrop_plugin() -> MaterialPlugin<WaveBackdrop> {
    MaterialPlugin::<WaveBackdrop>::default()
}

/// Spawn the backdrop: a sphere big enough that the camera sits inside it,
/// wearing the wave.
///
/// The placement is the scene's and is unchanged from the generated sky this
/// replaced — high and back, so its lit side is behind the row rather than
/// underneath it. It is its own system rather than part of `scene::setup` only
/// because the wave brings a material collection of its own with it.
pub(crate) fn spawn_backdrop(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<WaveBackdrop>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(48.0).mesh().uv(48, 32))),
        MeshMaterial3d(materials.add(WaveBackdrop {})),
        NotShadowCaster,
        NotShadowReceiver,
        Transform::from_xyz(0.0, 2.0, -6.0),
    ));
}
