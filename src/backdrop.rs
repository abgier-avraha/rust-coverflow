//! The backdrop: the lit canvas, geometry, ribbons and dot matrix the cases sit in
//! front of.
//!
//! Split out of `main.rs`, which is app wiring and nothing else.

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy::pbr::{
    Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, NotShadowCaster,
    NotShadowReceiver,
};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::camera::RenderTarget;
use bevy::render::mesh::MeshVertexBufferLayoutRef;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderRef, SpecializedMeshPipelineError,
    TextureDimension, TextureFormat, TextureUsages,
};
use bevy::render::view::RenderLayers;
use bevy::window::PrimaryWindow;

use crate::library::*;
use crate::theme::{CAMERA_FOV, CAMERA_Y, CAMERA_Z, MOBILE};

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

/// The screen's shader: the wave, stretched back over the frame.
pub(crate) const SCREEN_SHADER: &str = "shaders/backdrop_screen.wgsl";

/// Which render layer the wave is painted on, on a phone.
///
/// There it is painted by a camera of its own, into a texture of its own, so the two cameras
/// have to see different things: the wave's camera sees this layer and the sphere on it, and
/// the main camera sees the ordinary one.
const BACKDROP_LAYER: usize = 1;

/// How long the wave's camera keeps painting before the picture is kept, in seconds.
///
/// A frame count is what this was, and a frame count is a race that cannot be won. The wave's
/// pipeline is compiled in the background, and until it is ready the camera's pass is *skipped
/// entirely* — so "three frames" can paint nothing at all, and whether it does comes down to how
/// long a shader compile took. Adding one pass elsewhere in the frame was enough to lose that
/// race here, and losing it does not look like a slow start: it looks like a black backdrop for
/// the whole session, because the camera is switched off having painted nothing.
///
/// Seconds are not beaten by a compile — a second and a half is many frames even at the frame
/// rate a phone starts at — and the cost is the wave's own pass, over the frames the app is
/// opening on, when there is nothing else to be late for. It is painting over a picture nobody
/// has seen yet.
const PAINT_SECONDS: f32 = 1.5;
/// The same, for the repaint a resize needs.
///
/// A resize empties the target again, and by then the pipelines are warm: this only has to
/// cover the frame the camera is woken on and the one after it.
const RESIZE_PAINT_SECONDS: f32 = 0.25;

/// The texture the wave is painted into, and the camera that paints it.
///
/// Only a phone has one: a desk draws the wave straight onto the frame.
#[derive(Resource)]
pub(crate) struct BackdropTarget {
    image: Handle<Image>,
    camera: Entity,
    /// When the wave's camera stops painting, on the app's own clock. It says nothing about
    /// whether the camera has *painted* — see [`PAINT_SECONDS`].
    until: f32,
}

/// The wave, stretched over the frame: one texture fetch per pixel.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub(crate) struct BackdropScreen {
    #[texture(0)]
    #[sampler(1)]
    pub(crate) screen: Handle<Image>,
}

impl Material for BackdropScreen {
    fn fragment_shader() -> ShaderRef {
        SCREEN_SHADER.into()
    }

    fn specialize(
        _pipeline: &MaterialPipeline<Self>,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // The camera sits inside the sphere, so every face it sees is a back face.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// Adds the screen's shader to the app, so the sphere can wear it.
pub(crate) fn backdrop_screen_plugin() -> MaterialPlugin<BackdropScreen> {
    MaterialPlugin::<BackdropScreen>::default()
}

/// Spawn the backdrop: a sphere big enough that the camera sits inside it, wearing the wave.
///
/// The placement is the scene's and is unchanged from the generated sky this replaced — high
/// and back, so its lit side is behind the row rather than underneath it.
///
/// A desk gets the wave drawn straight onto the frame, every frame, animated: the machine can
/// afford it and the motion is part of the picture. A phone gets it painted **once**, at the
/// frame's own size, into a texture, and then kept — the camera is switched off after
/// [`PAINT_SECONDS`] and the display samples what is left. That is the detail view's problem
/// solved: it is the view with the most on screen, and an animated full-screen shader
/// underneath it was the frame it was dropping.
pub(crate) fn spawn_backdrop(
    mut commands: Commands,
    time: Res<Time>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut wave: ResMut<Assets<WaveBackdrop>>,
    mut screen: ResMut<Assets<BackdropScreen>>,
    window: Query<&Window, With<PrimaryWindow>>,
) {
    let sphere = meshes.add(Sphere::new(48.0).mesh().uv(48, 32));
    let place = Transform::from_xyz(0.0, 2.0, -6.0);

    if !MOBILE {
        commands.spawn((
            Mesh3d(sphere),
            MeshMaterial3d(wave.add(WaveBackdrop {})),
            NotShadowCaster,
            NotShadowReceiver,
            place,
        ));
        return;
    }

    let (width, height) = backdrop_size(&window);
    // A float target, not 8-bit: the wave is a dark gradient and eight bits of it would band,
    // which is the one thing a stretched backdrop cannot hide.
    let mut target = Image::new_fill(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[0u8; 8],
        TextureFormat::Rgba16Float,
        RenderAssetUsages::default(),
    );
    target.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
    target.sampler = smooth_sampler();
    let image = images.add(target);

    // The wave, on its own layer, painted by its own camera into the texture.
    commands.spawn((
        Mesh3d(sphere.clone()),
        MeshMaterial3d(wave.add(WaveBackdrop {})),
        NotShadowCaster,
        NotShadowReceiver,
        RenderLayers::layer(BACKDROP_LAYER),
        place,
    ));
    let camera = commands
        .spawn((
            Camera3d::default(),
            Camera {
                // Before the main camera, so the texture is painted before it is sampled —
                // for the few frames it takes to paint it.
                order: -1,
                target: RenderTarget::Image(image.clone()),
                // Straight into the texture, not through an HDR target of Bevy's own: with
                // `hdr` on, the frame is rendered into an intermediate float target and
                // copied out by the tonemapping pass, and that pass has nothing to do when
                // the formats and sizes already match — so the copy is skipped and the
                // texture stays empty.
                hdr: false,
                ..default()
            },
            Projection::Perspective(PerspectiveProjection {
                fov: CAMERA_FOV,
                ..default()
            }),
            // One full-screen shader and nothing else: no edge here needs softening.
            Msaa::Off,
            // The wave decodes to linear and this target is a float texture, so there is
            // nothing to tonemap and no banding for a dither to hide. Both are applied again
            // when the frame is presented, and twice is once too many.
            Tonemapping::None,
            DebandDither::Disabled,
            RenderLayers::layer(BACKDROP_LAYER),
            Transform::from_xyz(0.0, CAMERA_Y, CAMERA_Z),
        ))
        .id();

    // And the sphere the frame actually shows, wearing the texture the wave was painted on.
    commands.spawn((
        Mesh3d(sphere),
        MeshMaterial3d(screen.add(BackdropScreen {
            screen: image.clone(),
        })),
        NotShadowCaster,
        NotShadowReceiver,
        place,
    ));

    commands.insert_resource(BackdropTarget {
        image,
        camera,
        until: time.elapsed_secs() + PAINT_SECONDS,
    });
}

/// The size the wave is painted at: the frame's own pixels, which on a phone is all of them.
fn backdrop_size(window: &Query<&Window, With<PrimaryWindow>>) -> (u32, u32) {
    let window = window.get_single().ok();
    let width = window.map_or(1280, Window::physical_width);
    let height = window.map_or(720, Window::physical_height);
    (width.max(1), height.max(1))
}

/// Paint the wave on a phone, and then leave it alone.
///
/// Three jobs in one, because they are the same job: resize the texture to the frame, let the
/// camera paint it, and switch that camera off once it has. A resize puts the camera back to
/// work, because a resized target is an empty one.
///
/// Both of those are on the clock rather than on a count of frames, and that is the whole of
/// this function's history: a frame count asks the camera to have painted by frame three, which
/// it cannot promise — its pipeline is compiled in the background, and a pass whose pipeline is
/// not ready is skipped rather than delayed. See [`PAINT_SECONDS`].
pub(crate) fn keep_backdrop(
    time: Res<Time>,
    window: Query<&Window, With<PrimaryWindow>>,
    target: Option<ResMut<BackdropTarget>>,
    mut images: ResMut<Assets<Image>>,
    mut cameras: Query<&mut Camera>,
) {
    let Some(mut target) = target else {
        return;
    };

    let (width, height) = backdrop_size(&window);
    // Read before writing: `Assets::get_mut` queues a `Modified` event whether or not anything
    // is written through it, and a recreated render target is one the camera's view races —
    // which is how this kept the backdrop empty the first time it was written.
    let Some(image) = images.get(&target.image) else {
        return;
    };
    let size = image.texture_descriptor.size;
    if size.width != width || size.height != height {
        if let Some(image) = images.get_mut(&target.image) {
            image.resize(Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            });
        }
        target.until = time.elapsed_secs() + RESIZE_PAINT_SECONDS;
        if let Ok(mut camera) = cameras.get_mut(target.camera) {
            camera.is_active = true;
        }
        return;
    }

    if time.elapsed_secs() < target.until {
        return;
    }
    // Guarded, so a camera that has already stopped is not marked changed every frame from now
    // on: the resource stays for the life of the app, and this runs on every frame of it.
    if let Ok(mut camera) = cameras.get_mut(target.camera) {
        if camera.is_active {
            camera.is_active = false;
        }
    }
}
