//! An interactive viewer for the ported examples: a winit window, a wgpu
//! surface on the renderer's own adapter, the examples' own `OrbitControls`
//! and real time.
//!
//! ```text
//! cargo run --release --bin viewer -- --list
//! cargo run --release --bin viewer -- webgpu_lights_physical
//! cargo run --release --bin viewer -- lights_phong --headless --frames 60
//! ```
//!
//! Every example the e2e grader runs is here, in the README's order, named on
//! the command line with or without its `webgpu_` prefix or by its index in
//! that table; `--list` prints it. `[` and `]` step to the previous and next
//! example, and Esc quits. Everything else the pointer and the keyboard do is
//! the example's own [`OrbitControls`]: left-drag orbits, right-drag pans, the
//! wheel dollies and the arrow keys pan — on the examples whose page creates
//! controls, and on no others, because the page cannot be dragged either.
//!
//! # What this file is not
//!
//! It is not a second copy of the examples. Each one is included as a module
//! (exactly as `tests/e2e/main.rs` and `web/src/shell.rs` do) and the viewer
//! only ever calls the four functions every example exposes: `init()`,
//! `animate()`, `resize()` and `controls()`. It knows no example's scene
//! graph, no example's clock and no example's camera target. Frames come from
//! [`three_rs::utils::now_ms()`], which is the same clock the browser shell
//! and the pages run on, so the window needs to pin nothing and restate
//! nothing.
//!
//! # Frame time
//!
//! The window prints one line a second to stdout:
//!
//! ```text
//! webgpu_lights_phong — 1000x625 — 59.9 fps — render mean 1.61 ms max 1.79 ms (last 60 frames, after 10 warm-up)
//! ```
//!
//! `render` is the CPU side of a frame — the example's `animate()` from its
//! first line to the command buffer being submitted — which is where a
//! per-frame regression on the CPU (the 250 ms cache-key bug, issue #55) shows
//! up. Under vsync the presented frame time is pinned to the display, so it is
//! not what is reported. `--headless --frames N` renders N frames with no
//! window and no vsync, waits for the GPU after each, and reports the same
//! mean/max over the *whole* frame, CPU and GPU; that is what the e2e
//! harness's steady-frame ceiling is compared against, and what the README's
//! steady-frame column is measured with.
//!
//! The mean and max are over the last [`FrameTimer::WINDOW`] frames once
//! [`FrameTimer::WARMUP`] frames have gone by, so the first frame's program
//! builds and uploads never count.

#[path = "viewer_cli.rs"]
mod cli;

use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use three_rs::addons::controls::{
    Key as OrbitKey, KeyEvent, MouseButton as OrbitButton, OrbitControls, PointerEvent,
    PointerType, TransformPointerEvent, WheelDelta, WheelEvent,
};
use three_rs::cameras::CameraMut;
use three_rs::Renderer;

use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

// The SDF text examples are not here: they live in `sdf-text/examples/`,
// because that crate depends on three-rs and three-rs cannot depend back on
// it (`Cargo.toml` explains the publish cycle).

// ---------------------------------------------------------------- the scenes

/// An example's three.js name: its module's, unless the table gives one.
/// Three's `webgpu_textures_2d-array_compressed` has a hyphen, which a Rust
/// module name cannot.
macro_rules! example_name {
    ($module:ident) => {
        stringify!($module)
    };
    ($module:ident $name:literal) => {
        $name
    };
}

/// The example's `init()`, driven to completion when it is `async` — a row
/// that ends in `await`, for a page whose `init()` awaits something. Native
/// code can block, and the futures a port's `init()` awaits (a readback) are
/// already finished natively, so blocking on them is free.
macro_rules! example_init {
    ($module:ident) => {
        $module::init()
    };
    ($module:ident await) => {
        pollster::block_on($module::init())
    };
}

/// Declares the viewer's whole knowledge of the examples: one line per
/// example, giving its enum name, its module and the file to include.
///
/// Everything else — the [`Which`] table, the [`Example`] enum and every
/// dispatch on it — is generated from that one list, so adding an example to
/// the viewer is adding a line and nothing else. Before the examples grew
/// `resize()` and `controls()` this could not be done: the viewer restated
/// each example's `animate()` and carried a table of their camera targets and
/// renderer options, and each of those was a place to get an example wrong.
macro_rules! examples {
    ( $( $variant:ident , $module:ident , $path:literal $( , $name:literal )? $( , $aw:ident )? ; )* ) => {
        $(
            #[path = $path]
            #[allow(dead_code)] // each module's `main()` is unused here
            mod $module;
        )*

        /// Which ported example is on screen — the README's table, in its
        /// order.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        enum Which {
            $( $variant, )*
        }

        /// The built example. One variant per module, holding that module's
        /// own `App`.
        #[allow(clippy::large_enum_variant)] // internal to the viewer binary; not worth an indirection for a debug tool
        enum Example {
            $( $variant($module::App), )*
        }

        impl Which {
            /// Every graded example, in README order.
            const ALL: [Which; [$( stringify!($variant) ),*].len()] = [
                $( Self::$variant, )*
            ];

            fn name(self) -> &'static str {
                match self {
                    $( Self::$variant => example_name!($module $( $name )?), )*
                }
            }
        }

        impl Example {
            /// Builds the example's scene through its own `init()`.
            fn build_raw(which: Which) -> Self {
                match which {
                    $( Which::$variant => Example::$variant(example_init!($module $( $aw )?)), )*
                }
            }

            fn renderer(&mut self) -> &mut Renderer {
                match self {
                    $( Example::$variant(app) => &mut app.renderer, )*
                }
            }

            /// The example's own `animate()`, unchanged and unassisted. Every
            /// clock it reads is the real one.
            fn animate(&mut self) {
                match self {
                    $( Example::$variant(app) => $module::animate(app), )*
                }
            }

            /// The example's own `resize()` — its page's `onWindowResize()`.
            fn resize_example(&mut self, width: f64, height: f64) {
                match self {
                    $( Example::$variant(app) => $module::resize(app, width, height), )*
                }
            }

            /// The example's own `OrbitControls`, if its page creates any.
            fn controls(&mut self) -> Option<&mut OrbitControls> {
                match self {
                    $( Example::$variant(app) => $module::controls(app), )*
                }
            }

            /// The controls and the camera at once, which every event handler
            /// needs: the JS holds the camera as `this.object` and Rust cannot,
            /// so `pointer_move` and friends take it as an argument.
            ///
            /// They are two fields of one `App` and borrowing both is
            /// perfectly sound, but only the example can say so — a host
            /// holding `&mut App` and calling two accessors cannot. Hence a
            /// second uniform function on every example rather than a cast
            /// here.
            fn controls_and_camera(
                &mut self,
            ) -> Option<(&mut OrbitControls, CameraMut<'_>)> {
                match self {
                    $( Example::$variant(app) => $module::controls_and_camera(app)
                        .map(|(controls, camera)| (controls, camera.into())), )*
                }
            }
        }
    };
}

examples! {
DepthTexture, webgpu_depth_texture, "../../examples/webgpu_depth_texture.rs";
InstanceMesh, webgpu_instance_mesh, "../../examples/webgpu_instance_mesh.rs";
MaterialsBasic, webgpu_materials_basic, "../../examples/webgpu_materials_basic.rs";
Tonemapping, webgpu_tonemapping, "../../examples/webgpu_tonemapping.rs";
ParallaxUv, webgpu_parallax_uv, "../../examples/webgpu_parallax_uv.rs";
MaterialsDisplacementmap, webgpu_materials_displacementmap, "../../examples/webgpu_materials_displacementmap.rs";
MaterialsLightmap, webgpu_materials_lightmap, "../../examples/webgpu_materials_lightmap.rs";
Rtt, webgpu_rtt, "../../examples/webgpu_rtt.rs";
LightsPhong, webgpu_lights_phong, "../../examples/webgpu_lights_phong.rs";
LightsPointlights, webgpu_lights_pointlights, "../../examples/webgpu_lights_pointlights.rs";
Morphtargets, webgpu_morphtargets, "../../examples/webgpu_morphtargets.rs";
MorphtargetsFace, webgpu_morphtargets_face, "../../examples/webgpu_morphtargets_face.rs";
Shadowmap, webgpu_shadowmap, "../../examples/webgpu_shadowmap.rs";
ShadowmapCsm, webgpu_shadowmap_csm, "../../examples/webgpu_shadowmap_csm.rs";
ShadowmapArray, webgpu_shadowmap_array, "../../examples/webgpu_shadowmap_array.rs";
ShadowContact, webgpu_shadow_contact, "../../examples/webgpu_shadow_contact.rs";
LightsPhysical, webgpu_lights_physical, "../../examples/webgpu_lights_physical.rs";
LightsRectarealight, webgpu_lights_rectarealight, "../../examples/webgpu_lights_rectarealight.rs";
MaterialsEnvmapsBpcem, webgpu_materials_envmaps_bpcem, "../../examples/webgpu_materials_envmaps_bpcem.rs";
TslComputeAttractorsParticles, webgpu_tsl_compute_attractors_particles, "../../examples/webgpu_tsl_compute_attractors_particles.rs";
ComputeBirds, webgpu_compute_birds, "../../examples/webgpu_compute_birds.rs";
ComputeReduce, webgpu_compute_reduce, "../../examples/webgpu_compute_reduce.rs";
ComputeCloth, webgpu_compute_cloth, "../../examples/webgpu_compute_cloth.rs";
TslVfxLinkedparticles, webgpu_tsl_vfx_linkedparticles, "../../examples/webgpu_tsl_vfx_linkedparticles.rs";
MaterialsMatcap, webgpu_materials_matcap, "../../examples/webgpu_materials_matcap.rs";
LoaderTextureKtx2, webgpu_loader_texture_ktx2, "../../examples/webgpu_loader_texture_ktx2.rs";
MaterialxNoise, webgpu_materialx_noise, "../../examples/webgpu_materialx_noise.rs";
ComputeRasterizer, webgpu_compute_rasterizer, "../../examples/webgpu_compute_rasterizer.rs";
CustomFog, webgpu_custom_fog, "../../examples/webgpu_custom_fog.rs";
InstancingMorph, webgpu_instancing_morph, "../../examples/webgpu_instancing_morph.rs";
VolumeLighting, webgpu_volume_lighting, "../../examples/webgpu_volume_lighting.rs";
VolumeLightingRectarea, webgpu_volume_lighting_rectarea, "../../examples/webgpu_volume_lighting_rectarea.rs";
VolumeLightingTraa, webgpu_volume_lighting_traa, "../../examples/webgpu_volume_lighting_traa.rs";
Hdr, webgpu_hdr, "../../examples/webgpu_hdr.rs";
SkinningInstancingIndividual, webgpu_skinning_instancing_individual, "../../examples/webgpu_skinning_instancing_individual.rs";
VolumeFire, webgpu_volume_fire, "../../examples/webgpu_volume_fire.rs";
CameraLogarithmicdepthbuffer, webgpu_camera_logarithmicdepthbuffer, "../../examples/webgpu_camera_logarithmicdepthbuffer.rs";
ReversedDepthBuffer, webgpu_reversed_depth_buffer, "../../examples/webgpu_reversed_depth_buffer.rs";
MaterialsVideo, webgpu_materials_video, "../../examples/webgpu_materials_video.rs";
GeneratorCity, webgpu_generator_city, "../../examples/webgpu_generator_city.rs";
Shadertoy, webgpu_shadertoy, "../../examples/webgpu_shadertoy.rs";
ComputeParticlesFluid, webgpu_compute_particles_fluid, "../../examples/webgpu_compute_particles_fluid.rs";
LightprobesSponza, webgpu_lightprobes_sponza, "../../examples/webgpu_lightprobes_sponza.rs";
Rendertarget2dArray3d, webgpu_rendertarget_2d_array_3d, "../../examples/webgpu_rendertarget_2d-array_3d.rs", "webgpu_rendertarget_2d-array_3d";
ShadowmapProgressive, webgpu_shadowmap_progressive, "../../examples/webgpu_shadowmap_progressive.rs";
ComputeRasterizerIbl, webgpu_compute_rasterizer_ibl, "../../examples/webgpu_compute_rasterizer_ibl.rs";
PostprocessingSsgiBallpool, webgpu_postprocessing_ssgi_ballpool, "../../examples/webgpu_postprocessing_ssgi_ballpool.rs";
MaterialsTextureHtml, webgpu_materials_texture_html, "../../examples/webgpu_materials_texture_html.rs";
LoaderMaterialx, webgpu_loader_materialx, "../../examples/webgpu_loader_materialx.rs";
Vxgi, webgpu_vxgi, "../../examples/webgpu_vxgi.rs";
VxgiSponza, webgpu_vxgi_sponza, "../../examples/webgpu_vxgi_sponza.rs";
LightsProjector, webgpu_lights_projector, "../../examples/webgpu_lights_projector.rs";
LightsSpotlight, webgpu_lights_spotlight, "../../examples/webgpu_lights_spotlight.rs";
PostprocessingMasking, webgpu_postprocessing_masking, "../../examples/webgpu_postprocessing_masking.rs";
TslGalaxy, webgpu_tsl_galaxy, "../../examples/webgpu_tsl_galaxy.rs";
Skinning, webgpu_skinning, "../../examples/webgpu_skinning.rs";
MeshBatch, webgpu_mesh_batch, "../../examples/webgpu_mesh_batch.rs";
PostprocessingRadialBlur, webgpu_postprocessing_radial_blur, "../../examples/webgpu_postprocessing_radial_blur.rs";
Materials, webgpu_materials, "../../examples/webgpu_materials.rs";
PostprocessingSsaa, webgpu_postprocessing_ssaa, "../../examples/webgpu_postprocessing_ssaa.rs";
PmremCubemap, webgpu_pmrem_cubemap, "../../examples/webgpu_pmrem_cubemap.rs";
PostprocessingBloomSelective, webgpu_postprocessing_bloom_selective, "../../examples/webgpu_postprocessing_bloom_selective.rs";
ComputePoints, webgpu_compute_points, "../../examples/webgpu_compute_points.rs";
ComputeGeometry, webgpu_compute_geometry, "../../examples/webgpu_compute_geometry.rs";
ComputeParticles, webgpu_compute_particles, "../../examples/webgpu_compute_particles.rs";
LinesFat, webgpu_lines_fat, "../../examples/webgpu_lines_fat.rs";
LinesFatRaycasting, webgpu_lines_fat_raycasting, "../../examples/webgpu_lines_fat_raycasting.rs";
LinesFatWireframe, webgpu_lines_fat_wireframe, "../../examples/webgpu_lines_fat_wireframe.rs";
PmremTest, webgpu_pmrem_test, "../../examples/webgpu_pmrem_test.rs";
PostprocessingDifference, webgpu_postprocessing_difference, "../../examples/webgpu_postprocessing_difference.rs";
PostprocessingDirect, webgpu_postprocessing_direct, "../../examples/webgpu_postprocessing_direct.rs";
FurnaceTest, webgpu_furnace_test, "../../examples/webgpu_furnace_test.rs";
PostprocessingAnamorphic, webgpu_postprocessing_anamorphic, "../../examples/webgpu_postprocessing_anamorphic.rs";
PmremScene, webgpu_pmrem_scene, "../../examples/webgpu_pmrem_scene.rs";
PostprocessingBloom, webgpu_postprocessing_bloom, "../../examples/webgpu_postprocessing_bloom.rs";
MaterialsEnvmaps, webgpu_materials_envmaps, "../../examples/webgpu_materials_envmaps.rs";
MaterialsEnvmapsGroundprojected, webgpu_materials_envmaps_groundprojected, "../../examples/webgpu_materials_envmaps_groundprojected.rs";
MaterialsCubemapMipmaps, webgpu_materials_cubemap_mipmaps, "../../examples/webgpu_materials_cubemap_mipmaps.rs";
PostprocessingBloomEmissive, webgpu_postprocessing_bloom_emissive, "../../examples/webgpu_postprocessing_bloom_emissive.rs";
InstanceUniform, webgpu_instance_uniform, "../../examples/webgpu_instance_uniform.rs";
TslInteroperability, webgpu_tsl_interoperability, "../../examples/webgpu_tsl_interoperability.rs";
PmremEquirectangular, webgpu_pmrem_equirectangular, "../../examples/webgpu_pmrem_equirectangular.rs";
PostprocessingCa, webgpu_postprocessing_ca, "../../examples/webgpu_postprocessing_ca.rs";
LoaderGltf, webgpu_loader_gltf, "../../examples/webgpu_loader_gltf.rs";
Mrt, webgpu_mrt, "../../examples/webgpu_mrt.rs";
MrtMask, webgpu_mrt_mask, "../../examples/webgpu_mrt_mask.rs";
CustomFogBackground, webgpu_custom_fog_background, "../../examples/webgpu_custom_fog_background.rs";
LoaderGltfSheen, webgpu_loader_gltf_sheen, "../../examples/webgpu_loader_gltf_sheen.rs";
Deferred, webgpu_deferred, "../../examples/webgpu_deferred.rs";
LoaderGltfAnisotropy, webgpu_loader_gltf_anisotropy, "../../examples/webgpu_loader_gltf_anisotropy.rs";
LoaderGltfTransmission, webgpu_loader_gltf_transmission, "../../examples/webgpu_loader_gltf_transmission.rs";
LoaderGltfDispersion, webgpu_loader_gltf_dispersion, "../../examples/webgpu_loader_gltf_dispersion.rs";
MaterialsTextureManualmipmap, webgpu_materials_texture_manualmipmap, "../../examples/webgpu_materials_texture_manualmipmap.rs";
TslVfxFlames, webgpu_tsl_vfx_flames, "../../examples/webgpu_tsl_vfx_flames.rs";
ComputeSortBitonic, webgpu_compute_sort_bitonic, "../../examples/webgpu_compute_sort_bitonic.rs";
StorageBuffer, webgpu_storage_buffer, "../../examples/webgpu_storage_buffer.rs";
TslVfxTornado, webgpu_tsl_vfx_tornado, "../../examples/webgpu_tsl_vfx_tornado.rs";
ProceduralTexture, webgpu_procedural_texture, "../../examples/webgpu_procedural_texture.rs";
PostprocessingSobel, webgpu_postprocessing_sobel, "../../examples/webgpu_postprocessing_sobel.rs";
PostprocessingFxaa, webgpu_postprocessing_fxaa, "../../examples/webgpu_postprocessing_fxaa.rs";
PostprocessingTransition, webgpu_postprocessing_transition, "../../examples/webgpu_postprocessing_transition.rs";
TslRagingSea, webgpu_tsl_raging_sea, "../../examples/webgpu_tsl_raging_sea.rs";
TslAngularSlicing, webgpu_tsl_angular_slicing, "../../examples/webgpu_tsl_angular_slicing.rs";
Textures2dArrayCompressed, webgpu_textures_2d_array_compressed, "../../examples/webgpu_textures_2d-array_compressed.rs", "webgpu_textures_2d-array_compressed";
Textures2dArray, webgpu_textures_2d_array, "../../examples/webgpu_textures_2d-array.rs", "webgpu_textures_2d-array";
ComputeTexture3d, webgpu_compute_texture_3d, "../../examples/webgpu_compute_texture_3d.rs";
ComputeTexture, webgpu_compute_texture, "../../examples/webgpu_compute_texture.rs";
VolumePerlin, webgpu_volume_perlin, "../../examples/webgpu_volume_perlin.rs";
VolumeCloud, webgpu_volume_cloud, "../../examples/webgpu_volume_cloud.rs";
ShadowmapVsm, webgpu_shadowmap_vsm, "../../examples/webgpu_shadowmap_vsm.rs";
ShadowmapPointlight, webgpu_shadowmap_pointlight, "../../examples/webgpu_shadowmap_pointlight.rs";
StructDrawindirect, webgpu_struct_drawindirect, "../../examples/webgpu_struct_drawindirect.rs";
Particles, webgpu_particles, "../../examples/webgpu_particles.rs";
Clearcoat, webgpu_clearcoat, "../../examples/webgpu_clearcoat.rs";
ModifierCurve, webgpu_modifier_curve, "../../examples/webgpu_modifier_curve.rs";
CentroidSampling, webgpu_centroid_sampling, "../../examples/webgpu_centroid_sampling.rs";
CameraArray, webgpu_camera_array, "../../examples/webgpu_camera_array.rs";
Sprites, webgpu_sprites, "../../examples/webgpu_sprites.rs";
InstanceSprites, webgpu_instance_sprites, "../../examples/webgpu_instance_sprites.rs";
MaterialsToon, webgpu_materials_toon, "../../examples/webgpu_materials_toon.rs";
Occlusion, webgpu_occlusion, "../../examples/webgpu_occlusion.rs";
FogHeight, webgpu_fog_height, "../../examples/webgpu_fog_height.rs";
ShadowmapOpacity, webgpu_shadowmap_opacity, "../../examples/webgpu_shadowmap_opacity.rs";
MultipleRendertargets, webgpu_multiple_rendertargets, "../../examples/webgpu_multiple_rendertargets.rs";
MultipleRendertargetsReadback, webgpu_multiple_rendertargets_readback, "../../examples/webgpu_multiple_rendertargets_readback.rs";
Texturegrad, webgpu_texturegrad, "../../examples/webgpu_texturegrad.rs";
Texturegather, webgpu_texturegather, "../../examples/webgpu_texturegather.rs";
LightsSelective, webgpu_lights_selective, "../../examples/webgpu_lights_selective.rs";
LoaderGltfCompressed, webgpu_loader_gltf_compressed, "../../examples/webgpu_loader_gltf_compressed.rs";
Equirectangular, webgpu_equirectangular, "../../examples/webgpu_equirectangular.rs";
SkinningPoints, webgpu_skinning_points, "../../examples/webgpu_skinning_points.rs";
InstancePoints, webgpu_instance_points, "../../examples/webgpu_instance_points.rs";
TexturesPartialupdate, webgpu_textures_partialupdate, "../../examples/webgpu_textures_partialupdate.rs";
Layers, webgpu_layers, "../../examples/webgpu_layers.rs";
LoaderGltfDiffuseRoughness, webgpu_loader_gltf_diffuse_roughness, "../../examples/webgpu_loader_gltf_diffuse_roughness.rs";
CubemapMix, webgpu_cubemap_mix, "../../examples/webgpu_cubemap_mix.rs";
CubemapAdjustments, webgpu_cubemap_adjustments, "../../examples/webgpu_cubemap_adjustments.rs";
Mirror, webgpu_mirror, "../../examples/webgpu_mirror.rs";
Sculpt, webgpu_sculpt, "../../examples/webgpu_sculpt.rs";
GaussianSplat, webgpu_gaussian_splat, "../../examples/webgpu_gaussian_splat.rs";
MaterialsSss, webgpu_materials_sss, "../../examples/webgpu_materials_sss.rs";
MaterialsRetroreflection, webgpu_materials_retroreflection, "../../examples/webgpu_materials_retroreflection.rs";
LightsClustered, webgpu_lights_clustered, "../../examples/webgpu_lights_clustered.rs";
Lensflares, webgpu_lensflares, "../../examples/webgpu_lensflares.rs";
GeometryLoft, webgpu_geometry_loft, "../../examples/webgpu_geometry_loft.rs";
AnimationRetargetingReadyplayer, webgpu_animation_retargeting_readyplayer, "../../examples/webgpu_animation_retargeting_readyplayer.rs";
VolumeCaustics, webgpu_volume_caustics, "../../examples/webgpu_volume_caustics.rs";
Caustics, webgpu_caustics, "../../examples/webgpu_caustics.rs";
AnimationRetargeting, webgpu_animation_retargeting, "../../examples/webgpu_animation_retargeting.rs";
GeneratorBuilding, webgpu_generator_building, "../../examples/webgpu_generator_building.rs";
SkinningInstancing, webgpu_skinning_instancing, "../../examples/webgpu_skinning_instancing.rs";
CubemapDynamic, webgpu_cubemap_dynamic, "../../examples/webgpu_cubemap_dynamic.rs";
CustomFogScattering, webgpu_custom_fog_scattering, "../../examples/webgpu_custom_fog_scattering.rs";
TslWood, webgpu_tsl_wood, "../../examples/webgpu_tsl_wood.rs";
ComputeWater, webgpu_compute_water, "../../examples/webgpu_compute_water.rs";
LightprobesComplex, webgpu_lightprobes_complex, "../../examples/webgpu_lightprobes_complex.rs";
Lightprobes, webgpu_lightprobes, "../../examples/webgpu_lightprobes.rs";
TslProceduralTerrain, webgpu_tsl_procedural_terrain, "../../examples/webgpu_tsl_procedural_terrain.rs";
LightsSunlight, webgpu_lights_sunlight, "../../examples/webgpu_lights_sunlight.rs";
LightsDynamic, webgpu_lights_dynamic, "../../examples/webgpu_lights_dynamic.rs";
LightsIesSpotlight, webgpu_lights_ies_spotlight, "../../examples/webgpu_lights_ies_spotlight.rs";
ComputeParticlesRain, webgpu_compute_particles_rain, "../../examples/webgpu_compute_particles_rain.rs";
ComputeParticlesSnow, webgpu_compute_particles_snow, "../../examples/webgpu_compute_particles_snow.rs";
PostprocessingFog, webgpu_postprocessing_fog, "../../examples/webgpu_postprocessing_fog.rs";
ParticlesSoft, webgpu_particles_soft, "../../examples/webgpu_particles_soft.rs";
BackdropWater, webgpu_backdrop_water, "../../examples/webgpu_backdrop_water.rs";
Reflection, webgpu_reflection, "../../examples/webgpu_reflection.rs";
ReflectionBlurred, webgpu_reflection_blurred, "../../examples/webgpu_reflection_blurred.rs";
ReflectionRoughness, webgpu_reflection_roughness, "../../examples/webgpu_reflection_roughness.rs";
TslHalftone, webgpu_tsl_halftone, "../../examples/webgpu_tsl_halftone.rs";
TslEarth, webgpu_tsl_earth, "../../examples/webgpu_tsl_earth.rs";
Lightprobe, webgpu_lightprobe, "../../examples/webgpu_lightprobe.rs";
LightprobeCubecamera, webgpu_lightprobe_cubecamera, "../../examples/webgpu_lightprobe_cubecamera.rs", await;
Sky, webgpu_sky, "../../examples/webgpu_sky.rs";
Backdrop, webgpu_backdrop, "../../examples/webgpu_backdrop.rs";
BackdropArea, webgpu_backdrop_area, "../../examples/webgpu_backdrop_area.rs";
PostprocessingMotionBlur, webgpu_postprocessing_motion_blur, "../../examples/webgpu_postprocessing_motion_blur.rs";
Portal, webgpu_portal, "../../examples/webgpu_portal.rs";
PostprocessingTraa, webgpu_postprocessing_traa, "../../examples/webgpu_postprocessing_traa.rs";
DisplayStereo, webgpu_display_stereo, "../../examples/webgpu_display_stereo.rs";
Ocean, webgpu_ocean, "../../examples/webgpu_ocean.rs";
Sandbox, webgpu_sandbox, "../../examples/webgpu_sandbox.rs";
Water, webgpu_water, "../../examples/webgpu_water.rs";
PostprocessingAo, webgpu_postprocessing_ao, "../../examples/webgpu_postprocessing_ao.rs";
PostprocessingGodrays, webgpu_postprocessing_godrays, "../../examples/webgpu_postprocessing_godrays.rs";
PostprocessingLensflare, webgpu_postprocessing_lensflare, "../../examples/webgpu_postprocessing_lensflare.rs";
PostprocessingDofBasic, webgpu_postprocessing_dof_basic, "../../examples/webgpu_postprocessing_dof_basic.rs";
PostprocessingDof, webgpu_postprocessing_dof, "../../examples/webgpu_postprocessing_dof.rs";
PostprocessingSsr, webgpu_postprocessing_ssr, "../../examples/webgpu_postprocessing_ssr.rs";
PostprocessingSmaa, webgpu_postprocessing_smaa, "../../examples/webgpu_postprocessing_smaa.rs";
PostprocessingPixel, webgpu_postprocessing_pixel, "../../examples/webgpu_postprocessing_pixel.rs";
PostprocessingSsgi, webgpu_postprocessing_ssgi, "../../examples/webgpu_postprocessing_ssgi.rs";
PostprocessingSss, webgpu_postprocessing_sss, "../../examples/webgpu_postprocessing_sss.rs";
Postprocessing3dlut, webgpu_postprocessing_3dlut, "../../examples/webgpu_postprocessing_3dlut.rs";
PostprocessingOutline, webgpu_postprocessing_outline, "../../examples/webgpu_postprocessing_outline.rs";
Oit, webgpu_oit, "../../examples/webgpu_oit.rs";
PostprocessingRetro, webgpu_postprocessing_retro, "../../examples/webgpu_postprocessing_retro.rs";
PostprocessingSsrDenoise, webgpu_postprocessing_ssr_denoise, "../../examples/webgpu_postprocessing_ssr_denoise.rs";
UpscalingFsr1, webgpu_upscaling_fsr1, "../../examples/webgpu_upscaling_fsr1.rs";
Clipping, webgpu_clipping, "../../examples/webgpu_clipping.rs";
ClippingStencil, webgpu_clipping_stencil, "../../examples/webgpu_clipping_stencil.rs";
LoaderGltfIridescence, webgpu_loader_gltf_iridescence, "../../examples/webgpu_loader_gltf_iridescence.rs";
MaterialsTransmission, webgpu_materials_transmission, "../../examples/webgpu_materials_transmission.rs";
UpscalingTaau, webgpu_upscaling_taau, "../../examples/webgpu_upscaling_taau.rs";}

#[derive(Clone, Copy)]
enum Direction {
    Previous,
    Next,
}

impl Which {
    /// The name with or without its `webgpu_` prefix, or its 1-based index in
    /// the table.
    fn parse(name: &str) -> Option<Self> {
        let trimmed = name.trim_start_matches("webgpu_");
        if let Some(index) = name.parse::<usize>().ok().filter(|i| *i >= 1) {
            return Self::ALL.get(index - 1).copied();
        }
        Self::ALL
            .into_iter()
            .find(|which| which.short_name() == trimmed)
    }

    fn short_name(self) -> &'static str {
        self.name().trim_start_matches("webgpu_")
    }

    /// Keep asset checks available after installation, when the source
    /// checkout and the browser manifests may no longer exist.
    fn check_assets(self) -> Result<(), String> {
        if matches!(self, Self::LoaderMaterialx) {
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/materialx");
            let files = [
                "materials.json",
                "tangents.bin",
                "Images/brass_color.jpg",
                "Images/brass_roughness.jpg",
                "Images/brick_base_gray.jpg",
                "Images/brick_dirt_mask.jpg",
                "Images/brick_mask.jpg",
                "Images/brick_normal.jpg",
                "Images/brick_roughness.jpg",
                "Images/brick_variation_mask.jpg",
                "Images/wood_color.jpg",
                "Images/wood_roughness.jpg",
            ];
            if files.iter().any(|file| !root.join(file).is_file()) {
                return Err(format!(
                    "{} requires python3 tools/prepare-materialx.py",
                    self.name()
                ));
            }
        }
        if matches!(self, Self::MaterialsTextureHtml) {
            let modules = three_rs::testing::three_js_dir().join("node_modules");
            if !modules.join("puppeteer-core").is_dir()
                || !modules.join("puppeteer").is_dir()
                || !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tools/html-texture.mjs")
                    .is_file()
                || !std::env::var_os("PATH").is_some_and(|paths| {
                    std::env::split_paths(&paths).any(|dir| {
                        dir.join(if cfg!(windows) { "node.exe" } else { "node" })
                            .is_file()
                    })
                })
            {
                return Err(format!(
                    "{} needs the source checkout, Node, Chrome and npm ci in THREE_JS_DIR",
                    self.name()
                ));
            }
        }
        if matches!(self, Self::ComputeRasterizerIbl)
            && !std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target/helmet-ibl/meshlets.bin")
                .is_file()
        {
            return Err(format!(
                "{} requires node tools/prepare-rasterizer-ibl.mjs",
                self.name()
            ));
        }
        // Files outside the three.js checkout are prepared separately.
        if matches!(self, Self::LightprobesSponza | Self::VxgiSponza) {
            let manifest: std::collections::BTreeMap<String, String> =
                serde_json::from_str(include_str!("../../tools/sponza.sha256.json"))
                    .map_err(|e| e.to_string())?;
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/sponza/glTF");
            if manifest.keys().any(|file| !root.join(file).is_file()) {
                return Err(format!(
                    "{} requires node tools/prepare-sponza.mjs",
                    self.name()
                ));
            }
        }
        if matches!(self, Self::MaterialsVideo)
            && !std::env::var_os("PATH").is_some_and(|paths| {
                std::env::split_paths(&paths).any(|dir| {
                    dir.join(if cfg!(windows) {
                        "ffmpeg.exe"
                    } else {
                        "ffmpeg"
                    })
                    .is_file()
                })
            })
        {
            return Err(format!("{} needs FFmpeg on PATH", self.name()));
        }
        type Assets = std::collections::BTreeMap<&'static str, Vec<&'static str>>;
        static ASSETS: std::sync::LazyLock<Result<Assets, String>> =
            std::sync::LazyLock::new(|| {
                serde_json::from_str(include_str!("viewer_assets.json"))
                    .map_err(|e| format!("invalid viewer asset list: {e}"))
            });
        let files = ASSETS
            .as_ref()
            .map_err(String::clone)?
            .get(self.name())
            .ok_or_else(|| format!("no asset list for {}", self.name()))?;
        if files.is_empty() {
            return Ok(());
        }
        if std::env::var("THREE_JS_DIR").is_err() && std::env::var("HOME").is_err() {
            return Err(format!(
                "{} needs {}. Set THREE_JS_DIR to the three.js checkout or try shadowmap.",
                self.name(),
                files[0]
            ));
        }
        let three = three_rs::testing::three_js_dir();
        for file in files {
            let path = three.join(file);
            if !path.is_file() {
                return Err(format!(
                    "{} needs {}. Set THREE_JS_DIR to the three.js checkout or try shadowmap.",
                    self.name(),
                    path.display()
                ));
            }
        }
        Ok(())
    }

    /// Skip scenes with missing assets when cycling. An explicitly requested
    /// scene still reports the first missing file on startup.
    fn neighbor(self, direction: Direction, available: impl Fn(Self) -> bool) -> Option<Self> {
        let start = Self::ALL.iter().position(|&w| w == self).unwrap();
        let len = Self::ALL.len();
        (1..len)
            .map(|offset| match direction {
                Direction::Next => Self::ALL[(start + offset) % len],
                Direction::Previous => Self::ALL[(start + len - offset) % len],
            })
            .find(|&which| available(which))
    }

    fn list() -> String {
        Self::ALL
            .iter()
            .enumerate()
            .map(|(index, which)| format!("  {:>2}  {}", index + 1, which.name()))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Example {
    /// Initialize on the display instance from the start. A scene may
    /// have already allocated and written textures by the time init returns.
    fn build(which: Which, instance: Option<wgpu::Instance>) -> Self {
        match instance {
            Some(instance) => Renderer::with_default_instance(instance, || Self::build_raw(which)),
            None => Self::build_raw(which),
        }
    }

    /// A window resize: the example's own `onWindowResize()`, and then the
    /// element size its controls measure drags against.
    fn set_size(&mut self, width: u32, height: u32) {
        let (w, h) = (width.max(1) as f64, height.max(1) as f64);
        self.resize_example(w, h);
        if let Some(controls) = self.controls() {
            controls.set_element_size(w, h);
        }
    }
}

// ------------------------------------------------------------ frame timer

/// Steady-state frame time: the mean and max of the last [`Self::WINDOW`]
/// samples, reported only once [`Self::WARMUP`] frames have gone by, so the
/// first frames' program builds and texture uploads never count.
struct FrameTimer {
    /// Every sample so far, capped at `WINDOW` in a ring.
    samples: Vec<Duration>,
    next: usize,
    /// How many frames have been recorded in total.
    frames: u64,
}

impl FrameTimer {
    /// Frames ignored before any number is reported.
    const WARMUP: u64 = 10;
    /// Frames the mean and max are over.
    const WINDOW: usize = 60;

    fn new() -> Self {
        Self {
            samples: Vec::with_capacity(Self::WINDOW),
            next: 0,
            frames: 0,
        }
    }

    fn record(&mut self, sample: Duration) {
        self.frames += 1;
        if self.frames <= Self::WARMUP {
            return;
        }
        if self.samples.len() < Self::WINDOW {
            self.samples.push(sample);
        } else {
            self.samples[self.next] = sample;
        }
        self.next = (self.next + 1) % Self::WINDOW;
    }

    /// `(mean, max, count)` over the window, or `None` during the warm-up.
    fn steady(&self) -> Option<(Duration, Duration, usize)> {
        if self.samples.is_empty() {
            return None;
        }
        let total: Duration = self.samples.iter().sum();
        let max = *self.samples.iter().max().unwrap();
        Some((total / self.samples.len() as u32, max, self.samples.len()))
    }

    /// The report line's tail: `mean 1.83 ms max 2.41 ms (last 60 frames, after
    /// 10 warm-up)`, or a note that the warm-up is still running.
    fn report(&self) -> String {
        match self.steady() {
            Some((mean, max, count)) => format!(
                "mean {:.2} ms max {:.2} ms (last {count} frames, after {} warm-up)",
                mean.as_secs_f64() * 1e3,
                max.as_secs_f64() * 1e3,
                Self::WARMUP
            ),
            None => format!("warming up ({} of {} frames)", self.frames, Self::WARMUP),
        }
    }
}

// ---------------------------------------------------- winit to the controls

/// Turns a winit pointer position and button into the [`PointerEvent`] the
/// controls expect.
///
/// The controls take element-relative coordinates with y downwards, which is
/// what winit's `CursorMoved` already reports, so this is only a rename. The
/// pointer id is constant because a mouse is one pointer; the JS counts
/// fingers by distinct ids and this viewer has none.
fn pointer_event(
    cursor: (f64, f64),
    button: Option<MouseButton>,
    modifiers: (bool, bool),
) -> PointerEvent {
    PointerEvent {
        pointer_id: 1,
        button: match button {
            Some(MouseButton::Left) | None => OrbitButton::Left,
            Some(MouseButton::Middle) => OrbitButton::Middle,
            Some(MouseButton::Right) => OrbitButton::Right,
            Some(_) => OrbitButton::Other,
        },
        client_x: cursor.0,
        client_y: cursor.1,
        ctrl_key: modifiers.0,
        meta_key: false,
        shift_key: modifiers.1,
    }
}

// ------------------------------------------------------------------ the app

struct Gpu {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    format: wgpu::TextureFormat,
    size: (u32, u32),
}

struct Viewer {
    which: Which,
    instance: Option<wgpu::Instance>,
    scene: Option<Example>,
    gpu: Option<Gpu>,

    requested_size: (u32, u32),
    frames: u32,
    last_report: Instant,
    /// The CPU side of each frame (`Example::animate()`), for the report line.
    timer: FrameTimer,

    cursor: (f64, f64),
    dragging: Option<MouseButton>,
    /// Ctrl and Shift, which the controls' default bindings read off a
    /// pointer event to turn a left drag into a pan.
    modifiers: (bool, bool),

    autoswitch: Option<f64>,
    last_switch: Instant,
}

impl Viewer {
    fn configure_surface(&mut self) {
        let Some(gpu) = &mut self.gpu else { return };
        let scene = self.scene.as_mut().unwrap();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: gpu.format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            view_formats: vec![gpu.format],
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            width: gpu.size.0.max(1),
            height: gpu.size.1.max(1),
            desired_maximum_frame_latency: 2,
            present_mode: wgpu::PresentMode::AutoVsync,
        };
        gpu.surface.configure(scene.renderer().device(), &config);
    }

    fn switch(&mut self, direction: Direction) {
        let Some(which) = self.which.neighbor(direction, |w| w.check_assets().is_ok()) else {
            eprintln!("viewer: no other scene has all its assets. Set THREE_JS_DIR to the three.js checkout.");
            return;
        };
        println!("switching to {}", which.name());
        self.which = which;
        // Drop the old scene (and its device) before the new one is built.
        self.scene = None;
        let instance = self.instance.clone();
        let mut scene = Example::build(which, instance);
        let size = self
            .gpu
            .as_ref()
            .map(|g| g.size)
            .unwrap_or(self.requested_size);
        scene.set_size(size.0, size.1);
        self.scene = Some(scene);
        self.timer = FrameTimer::new();
        self.configure_surface();
        println!("{}", self.adapter_line());
    }

    fn adapter_line(&mut self) -> String {
        let info = self.scene.as_mut().unwrap().renderer().adapter_info();
        format!(
            "adapter: {} ({:?}, {:?}) — {}",
            info.name, info.device_type, info.backend, info.driver
        )
    }

    fn redraw(&mut self) {
        let Some(scene) = self.scene.as_mut() else {
            return;
        };

        let t0 = Instant::now();
        scene.animate();
        let t_animate = t0.elapsed();
        self.timer.record(t_animate);
        let t1 = Instant::now();

        if let Some(gpu) = &mut self.gpu {
            let surface_texture = match gpu.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(texture) => texture,
                wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                    drop(texture);
                    self.configure_surface();
                    return;
                }
                wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                    return
                }
                wgpu::CurrentSurfaceTexture::Outdated => {
                    self.configure_surface();
                    return;
                }
                wgpu::CurrentSurfaceTexture::Lost => {
                    gpu.surface = self
                        .instance
                        .as_ref()
                        .unwrap()
                        .create_surface(gpu.window.clone())
                        .unwrap();
                    self.configure_surface();
                    return;
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    panic!("three-rs viewer: surface validation error")
                }
            };

            let view = surface_texture
                .texture
                .create_view(&wgpu::TextureViewDescriptor {
                    format: Some(gpu.format),
                    ..Default::default()
                });

            // The canvas holds sRGB-encoded bytes, so `gpu.format` is the
            // non-srgb view of the surface and the blit writes them verbatim.
            let presented = scene.renderer().present(&view, gpu.format);
            assert!(presented, "three-rs viewer: nothing to present");

            gpu.window.pre_present_notify();
            scene.renderer().queue().present(surface_texture);
        }

        if std::env::var("VIEWER_TRACE").is_ok() {
            eprintln!(
                "frame {}: animate {:?} present {:?}",
                self.frames,
                t_animate,
                t1.elapsed()
            );
        }

        self.frames += 1;
        if self.last_report.elapsed().as_secs_f64() >= 1.0 {
            let fps = self.frames as f64 / self.last_report.elapsed().as_secs_f64();
            let (w, h) = self.gpu.as_ref().map(|g| g.size).unwrap_or((0, 0));
            println!(
                "{} — {w}x{h} — {fps:.1} fps — render {}",
                self.which.name(),
                self.timer.report()
            );
            self.frames = 0;
            self.last_report = Instant::now();
        }
    }
}

impl ApplicationHandler for Viewer {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_some() {
            return;
        }

        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title(format!("three-rs — {}", self.which.name()))
                        .with_inner_size(winit::dpi::LogicalSize::new(
                            self.requested_size.0,
                            self.requested_size.1,
                        )),
                )
                .expect("three-rs viewer: cannot create a window"),
        );

        // The window surface needs the instance to carry the display handle, so
        // the instance is created here and handed to the renderer.
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: three_rs::BACKENDS,
            ..wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
                event_loop.owned_display_handle(),
            ))
        });

        let surface = instance
            .create_surface(window.clone())
            .expect("three-rs viewer: cannot create a surface");

        let mut scene = Example::build(self.which, Some(instance.clone()));

        let caps = surface.get_capabilities(scene.renderer().adapter());
        let preferred = caps.formats[0];
        // Present to a NON-srgb format: the canvas texture already holds
        // sRGB-encoded bytes, and an `-srgb` view would encode them twice.
        let linear = preferred.remove_srgb_suffix();
        let format = if caps.formats.contains(&linear) {
            linear
        } else {
            preferred
        };
        println!("surface formats: {:?} — using {format:?}", caps.formats);

        let size = window.inner_size();
        let size = (size.width.max(1), size.height.max(1));
        scene.set_size(size.0, size.1);

        self.instance = Some(instance);
        self.scene = Some(scene);
        self.gpu = Some(Gpu {
            window: window.clone(),
            surface,
            format,
            size,
        });
        self.requested_size = size;
        self.configure_surface();

        println!("{}", self.adapter_line());
        println!(
            "controls: left-drag orbit, right-drag pan, wheel dolly, arrows pan, \
             [ and ] switch example, Esc quit"
        );
        println!("{}", Which::list());

        window.request_redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),

            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                self.modifiers = (state.control_key(), state.shift_key());
            }

            WindowEvent::CursorLeft { .. } => {
                if let Some(Example::Sculpt(app)) = self.scene.as_mut() {
                    webgpu_sculpt::pointer_leave(app);
                }
            }
            WindowEvent::Focused(false) => {
                self.dragging = None;
                match self.scene.as_mut() {
                    Some(Example::Sculpt(app)) => webgpu_sculpt::pointer_cancel(app),
                    Some(Example::PostprocessingSsgiBallpool(app)) => app.pointer_down = false,
                    _ => {}
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    if let Some(key) = event.text.as_deref() {
                        match self.scene.as_mut() {
                            Some(Example::Vxgi(app)) if !event.repeat => webgpu_vxgi::key(app, key),
                            Some(Example::VxgiSponza(app)) if !event.repeat => {
                                webgpu_vxgi_sponza::key(app, key)
                            }
                            Some(Example::MaterialsTextureHtml(app)) if !self.modifiers.0 => {
                                webgpu_materials_texture_html::key(app, key)
                            }
                            Some(Example::LoaderMaterialx(app)) => match key {
                                "1" => webgpu_loader_materialx::set_visibility(app, true, true),
                                "2" => webgpu_loader_materialx::set_visibility(app, true, false),
                                "3" => webgpu_loader_materialx::set_visibility(app, false, true),
                                _ => {}
                            },
                            _ => {}
                        }
                    }
                }
                if event.state == ElementState::Pressed && !event.repeat {
                    if let (Some(Example::Sculpt(app)), Some(key)) =
                        (self.scene.as_mut(), event.text.as_deref())
                    {
                        if webgpu_sculpt::key(app, key) {
                            return;
                        }
                    }
                }
                if let Some(scene) = self.scene.as_mut() {
                    use three_rs::addons::controls::KeyCode as FirstPersonKey;
                    use winit::keyboard::{KeyCode, PhysicalKey};
                    if let PhysicalKey::Code(code) = event.physical_key {
                        let key = match code {
                            KeyCode::KeyW => FirstPersonKey::KeyW,
                            KeyCode::KeyS => FirstPersonKey::KeyS,
                            KeyCode::KeyA => FirstPersonKey::KeyA,
                            KeyCode::KeyD => FirstPersonKey::KeyD,
                            KeyCode::KeyR => FirstPersonKey::KeyR,
                            KeyCode::KeyF => FirstPersonKey::KeyF,
                            KeyCode::ArrowUp => FirstPersonKey::ArrowUp,
                            KeyCode::ArrowDown => FirstPersonKey::ArrowDown,
                            KeyCode::ArrowLeft => FirstPersonKey::ArrowLeft,
                            KeyCode::ArrowRight => FirstPersonKey::ArrowRight,
                            KeyCode::KeyQ => FirstPersonKey::KeyQ,
                            KeyCode::KeyE => FirstPersonKey::KeyE,
                            KeyCode::ShiftLeft => FirstPersonKey::ShiftLeft,
                            KeyCode::ShiftRight => FirstPersonKey::ShiftRight,
                            _ => FirstPersonKey::Other,
                        };
                        let down = event.state == ElementState::Pressed;
                        match scene {
                            Example::LightsSunlight(app) => {
                                if down {
                                    app.controls.key_down(key);
                                } else {
                                    app.controls.key_up(key);
                                }
                            }
                            Example::VxgiSponza(app) => {
                                if down {
                                    app.controls.key_down(key);
                                } else {
                                    app.controls.key_up(key);
                                }
                            }
                            Example::LightprobesSponza(app) => {
                                if down {
                                    app.controls.key_down(key);
                                } else {
                                    app.controls.key_up(key);
                                }
                            }
                            Example::ComputeRasterizer(app) => {
                                if down {
                                    app.controls.key_down(key);
                                } else {
                                    app.controls.key_up(key);
                                }
                            }
                            Example::ComputeRasterizerIbl(app) => {
                                if down {
                                    app.controls.key_down(key);
                                } else {
                                    app.controls.key_up(key);
                                }
                            }
                            Example::GeneratorCity(app) => {
                                if down {
                                    app.controls.key_down(key);
                                } else {
                                    app.controls.key_up(key);
                                }
                            }
                            Example::Lensflares(app) => {
                                if down {
                                    app.controls.key_down(key, false);
                                } else {
                                    app.controls.key_up(key);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                if event.state == ElementState::Released {
                    return;
                }
                // Esc and the two switch keys are the viewer's; every other
                // key the controls bind is the example's.
                match event.logical_key.as_ref() {
                    Key::Character("h" | "H")
                        if !event.repeat && matches!(self.scene, Some(Example::Hdr(_))) =>
                    {
                        if let Some(Example::Hdr(app)) = self.scene.as_mut() {
                            webgpu_hdr::toggle_highlights(app);
                        }
                    }
                    Key::Character("h" | "H")
                        if !event.repeat
                            && matches!(self.scene, Some(Example::AnimationRetargeting(_))) =>
                    {
                        if let Some(Example::AnimationRetargeting(app)) = self.scene.as_mut() {
                            let mut helpers = app.helpers.borrow_mut();
                            helpers.visible = !helpers.visible;
                        }
                    }
                    Key::Named(NamedKey::Escape) => event_loop.exit(),
                    Key::Character("[") => self.switch(Direction::Previous),
                    Key::Character("]") => self.switch(Direction::Next),
                    key => {
                        let arrow = match key {
                            Key::Named(NamedKey::ArrowLeft) => Some(OrbitKey::ArrowLeft),
                            Key::Named(NamedKey::ArrowUp) => Some(OrbitKey::ArrowUp),
                            Key::Named(NamedKey::ArrowRight) => Some(OrbitKey::ArrowRight),
                            Key::Named(NamedKey::ArrowDown) => Some(OrbitKey::ArrowDown),
                            _ => None,
                        };
                        let (Some(arrow), Some(scene)) = (arrow, self.scene.as_mut()) else {
                            return;
                        };
                        let event = KeyEvent {
                            key: arrow,
                            ctrl_key: self.modifiers.0,
                            meta_key: false,
                            shift_key: self.modifiers.1,
                        };
                        if let Some((controls, mut camera)) = scene.controls_and_camera() {
                            controls.key(&mut camera, &event);
                        }
                    }
                }
            }

            WindowEvent::Resized(size) => {
                let size = (size.width.max(1), size.height.max(1));
                if let Some(gpu) = &mut self.gpu {
                    gpu.size = size;
                }
                if let Some(scene) = self.scene.as_mut() {
                    scene.set_size(size.0, size.1);
                }
                self.configure_surface();
            }

            WindowEvent::MouseInput { state, button, .. } => {
                let pressed = state == ElementState::Pressed;
                self.dragging = pressed.then_some(button);
                let event = pointer_event(self.cursor, Some(button), self.modifiers);
                let Some(scene) = self.scene.as_mut() else {
                    return;
                };
                match scene {
                    Example::Lensflares(app) => {
                        if pressed {
                            app.controls.pointer_down(event.button);
                        } else {
                            app.controls.pointer_up(event.button);
                        }
                    }
                    Example::VxgiSponza(app) => {
                        if pressed {
                            app.controls
                                .pointer_down(event.button, event.client_x, event.client_y);
                        } else {
                            app.controls.pointer_up(event.button);
                        }
                    }
                    Example::LightprobesSponza(app) => {
                        if pressed {
                            app.controls
                                .pointer_down(event.button, event.client_x, event.client_y);
                        } else {
                            app.controls.pointer_up(event.button);
                        }
                    }
                    Example::ComputeRasterizer(app) => {
                        if pressed {
                            app.controls
                                .pointer_down(event.button, event.client_x, event.client_y);
                        } else {
                            app.controls.pointer_up(event.button);
                        }
                    }
                    Example::ComputeRasterizerIbl(app) => {
                        if pressed {
                            app.controls
                                .pointer_down(event.button, event.client_x, event.client_y);
                        } else {
                            app.controls.pointer_up(event.button);
                        }
                    }
                    Example::Sculpt(app) if button == MouseButton::Left => {
                        let (x, y) = self.cursor;
                        if pressed {
                            webgpu_sculpt::pointer_down(app, x, y);
                        } else {
                            webgpu_sculpt::pointer_up(app, x, y);
                        }
                    }
                    Example::MaterialsTextureHtml(app)
                        if button == MouseButton::Left && pressed =>
                    {
                        webgpu_materials_texture_html::pointer(
                            app,
                            self.cursor.0,
                            self.cursor.1,
                            true,
                        )
                    }
                    Example::GaussianSplat(app) if button == MouseButton::Left => {
                        let (x, y) = self.cursor;
                        if pressed {
                            webgpu_gaussian_splat::pointer_down(app, x, y)
                        } else {
                            webgpu_gaussian_splat::pointer_up(app, x, y)
                        }
                    }
                    Example::PostprocessingSsgiBallpool(app) if button == MouseButton::Left => {
                        app.pointer_down = pressed
                    }
                    Example::GeneratorCity(app) => {
                        if pressed {
                            app.controls
                                .pointer_down(event.button, event.client_x, event.client_y);
                        } else {
                            app.controls.pointer_up(event.button);
                        }
                    }
                    Example::LightsSunlight(app) => {
                        if pressed {
                            app.controls
                                .pointer_down(event.button, event.client_x, event.client_y);
                        } else {
                            app.controls.pointer_up(event.button);
                        }
                    }
                    Example::VolumeFire(app) if button == MouseButton::Left => {
                        if pressed {
                            webgpu_volume_fire::pointer_down(app, self.cursor.0, self.cursor.1);
                        } else {
                            webgpu_volume_fire::pointer_up(app);
                        }
                    }
                    Example::ComputeWater(app) if button == MouseButton::Left => {
                        if pressed {
                            webgpu_compute_water::pointer_move(app, self.cursor.0, self.cursor.1);
                            webgpu_compute_water::pointer_down(app);
                        } else {
                            webgpu_compute_water::pointer_up(app);
                        }
                    }
                    Example::TslProceduralTerrain(app) if button == MouseButton::Left => {
                        if pressed {
                            webgpu_tsl_procedural_terrain::pointer_down(app);
                        } else {
                            webgpu_tsl_procedural_terrain::pointer_up(app);
                        }
                    }
                    _ => {}
                }
                if let (Example::ShadowmapProgressive(app), MouseButton::Left) =
                    (&mut *scene, button)
                {
                    let transform = TransformPointerEvent {
                        pointer_type: PointerType::Mouse,
                        button: 0,
                        x: self.cursor.0,
                        y: self.cursor.1,
                    };
                    if pressed {
                        webgpu_shadowmap_progressive::pointer_down(app, &transform);
                    } else {
                        webgpu_shadowmap_progressive::pointer_up(app, &transform);
                    }
                }
                if let (Example::TslComputeAttractorsParticles(app), MouseButton::Left) =
                    (&mut *scene, button)
                {
                    let transform = TransformPointerEvent {
                        pointer_type: PointerType::Mouse,
                        button: 0,
                        x: self.cursor.0,
                        y: self.cursor.1,
                    };
                    if pressed {
                        webgpu_tsl_compute_attractors_particles::pointer_down(app, &transform);
                    } else {
                        webgpu_tsl_compute_attractors_particles::pointer_up(app, &transform);
                    }
                }
                if let Some((controls, mut camera)) = scene.controls_and_camera() {
                    if pressed {
                        controls.pointer_down(&mut camera, &event);
                    } else {
                        controls.pointer_up(&event);
                    }
                }
            }

            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
                let event = pointer_event(self.cursor, self.dragging, self.modifiers);
                let Some(scene) = self.scene.as_mut() else {
                    return;
                };
                if let Some(gpu) = &self.gpu {
                    let (x, y) = self.cursor;
                    let (w, h) = (f64::from(gpu.size.0), f64::from(gpu.size.1));
                    match scene {
                        Example::VxgiSponza(app) => app.controls.pointer_move(x, y),
                        Example::LightprobesSponza(app) => app.controls.pointer_move(x, y),
                        Example::ComputeRasterizer(app) => app.controls.pointer_move(x, y),
                        Example::ComputeRasterizerIbl(app) => app.controls.pointer_move(x, y),
                        Example::GeneratorCity(app) => app.controls.pointer_move(x, y),
                        Example::Lensflares(app) => app.controls.pointer_move(x, y),
                        Example::LightsSunlight(app) => app.controls.pointer_move(x, y),
                        Example::MaterialsVideo(app) => {
                            webgpu_materials_video::pointer_move(app, x, y)
                        }
                        Example::CameraLogarithmicdepthbuffer(app) => {
                            if self.dragging == Some(MouseButton::Left) {
                                webgpu_camera_logarithmicdepthbuffer::set_split(app, x / w.max(1.));
                            } else {
                                webgpu_camera_logarithmicdepthbuffer::pointer_move(app, x, y);
                            }
                        }
                        Example::ComputeParticlesFluid(app) => {
                            webgpu_compute_particles_fluid::pointer_move(app, x, y)
                        }
                        Example::PostprocessingSsgiBallpool(app) => {
                            webgpu_postprocessing_ssgi_ballpool::pointer_move(
                                app,
                                2. * x / w - 1.,
                                1. - 2. * y / h,
                            )
                        }
                        Example::Sculpt(app) => {
                            webgpu_sculpt::pointer_move(app, x, y, self.dragging.is_some())
                        }
                        Example::MaterialsTextureHtml(app) => {
                            webgpu_materials_texture_html::pointer(app, x, y, false)
                        }
                        Example::Hdr(app) => webgpu_hdr::pointer_move(app, x, y),
                        Example::ComputeWater(app) => webgpu_compute_water::pointer_move(app, x, y),
                        Example::TslProceduralTerrain(app) => {
                            webgpu_tsl_procedural_terrain::pointer_move(app, x, y, w, h)
                        }
                        Example::TslVfxLinkedparticles(app) => {
                            webgpu_tsl_vfx_linkedparticles::pointer_move(app, x, y, w, h)
                        }
                        Example::ComputeReduce(app) => {
                            webgpu_compute_reduce::pointer_move(app, x, y)
                        }
                        _ => {}
                    }
                }
                if let (None, Some(gpu)) = (self.dragging, &self.gpu) {
                    let (x, y) = self.cursor;
                    let (w, h) = (f64::from(gpu.size.0), f64::from(gpu.size.1));
                    match scene {
                        Example::ComputeGeometry(app) => {
                            webgpu_compute_geometry::pointer_move(app, x, y, w, h)
                        }
                        Example::ComputeBirds(app) => webgpu_compute_birds::pointer_move(app, x, y),
                        Example::ComputeParticles(app) => {
                            webgpu_compute_particles::pointer_move(app, x, y, w, h)
                        }
                        Example::LinesFatRaycasting(app) => {
                            webgpu_lines_fat_raycasting::pointer_move(app, x, y, w, h)
                        }
                        Example::PostprocessingOutline(app) => {
                            webgpu_postprocessing_outline::pointer_move(app, x, y, w, h)
                        }
                        _ => {}
                    }
                }
                if let Example::VolumeFire(app) = scene {
                    webgpu_volume_fire::pointer_move(app, self.cursor.0, self.cursor.1);
                }
                if let Example::ShadowmapProgressive(app) = scene {
                    webgpu_shadowmap_progressive::pointer_move(
                        app,
                        &TransformPointerEvent {
                            pointer_type: PointerType::Mouse,
                            button: -1,
                            x: self.cursor.0,
                            y: self.cursor.1,
                        },
                    );
                }
                if let Example::TslComputeAttractorsParticles(app) = scene {
                    webgpu_tsl_compute_attractors_particles::pointer_move(
                        app,
                        &TransformPointerEvent {
                            pointer_type: PointerType::Mouse,
                            button: -1,
                            x: self.cursor.0,
                            y: self.cursor.1,
                        },
                    );
                }
                if let Some((controls, mut camera)) = scene.controls_and_camera() {
                    controls.pointer_move(&mut camera, &event);
                }
            }

            WindowEvent::MouseWheel { delta, .. } => {
                // winit reports a line count or a pixel count; the DOM reports
                // the same two through `deltaMode`, which the controls already
                // normalise, so each maps straight across. The sign is the
                // same as the DOM's: scrolling away from you is negative.
                let (delta_y, delta_mode) = match delta {
                    MouseScrollDelta::LineDelta(_, y) => (-y as f64, WheelDelta::Line),
                    MouseScrollDelta::PixelDelta(p) => (-p.y, WheelDelta::Pixel),
                };
                let event = WheelEvent {
                    client_x: self.cursor.0,
                    client_y: self.cursor.1,
                    delta_y,
                    delta_mode,
                    ctrl_key: self.modifiers.0,
                };
                let Some(scene) = self.scene.as_mut() else {
                    return;
                };
                if let Example::CameraLogarithmicdepthbuffer(app) = scene {
                    webgpu_camera_logarithmicdepthbuffer::wheel(app, delta_y);
                }
                if let Example::LoaderTextureKtx2(app) = scene {
                    let pixels = if matches!(event.delta_mode, WheelDelta::Line) {
                        event.delta_y * 24.
                    } else {
                        event.delta_y
                    };
                    webgpu_loader_texture_ktx2::scroll_by(app, pixels.round() as i32);
                }
                if let Some((controls, mut camera)) = scene.controls_and_camera() {
                    controls.wheel(&mut camera, &event);
                }
            }

            WindowEvent::RedrawRequested => {
                // `VIEWER_AUTOSWITCH=<seconds>` cycles the examples on a timer,
                // which is how the key-switching path gets exercised from a
                // script.
                if let Some(period) = self.autoswitch {
                    if self.last_switch.elapsed().as_secs_f64() >= period {
                        self.last_switch = Instant::now();
                        self.switch(Direction::Next);
                    }
                }
                self.redraw();
                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
            }

            _ => {}
        }
    }
}

// ------------------------------------------------------------ headless mode

fn presentation_path(shot: &str) -> String {
    let stem = shot.strip_suffix(".png").unwrap_or(shot);
    format!("{stem}.present.png")
}

// The two images already exist when the diagnostic strip runs. Comparing
// file identities also covers hard links, which have different canonical paths.
fn aliases_frame(strip: &std::path::Path, shot: &str) -> std::io::Result<bool> {
    Ok(same_file::is_same_file(strip, shot)?
        || same_file::is_same_file(strip, presentation_path(shot))?)
}

#[cfg(test)]
#[test]
fn protects_both_saved_images_from_strip_aliases() {
    use std::fs;
    let dir = std::env::temp_dir().join(format!("three-rs-strip-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let primary = dir.join("out.png");
    let shot = primary.to_str().unwrap();
    let present = std::path::PathBuf::from(presentation_path(shot));
    let strip = dir.join("strip.png");
    fs::write(&primary, b"canvas").unwrap();
    fs::write(&present, b"present").unwrap();
    fs::write(&strip, b"other").unwrap();
    assert!(!aliases_frame(&strip, shot).unwrap());
    fs::remove_file(&strip).unwrap();
    for file in [&primary, &present] {
        assert!(aliases_frame(file, shot).unwrap());
        fs::hard_link(file, &strip).unwrap();
        assert!(aliases_frame(&strip, shot).unwrap());
        fs::remove_file(&strip).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(file, &strip).unwrap();
            assert!(aliases_frame(&strip, shot).unwrap());
            fs::remove_file(&strip).unwrap();
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

/// The count half of the performance ladder: three more frames of the example,
/// tiled into `target/e2e/<example>/strip.png` with each frame's draw calls and
/// build counts in the gutter under it (issue #68).
///
/// It goes beside the time the caller has just printed, and for the same
/// reason: the time says a frame is cheap, the counts say why — a frame that
/// re-uploads a live geometry or rebuilds a program shows an orange line here
/// while staying well inside the time ceiling.
fn write_strip(
    which: Which,
    scene: &mut Example,
    screenshot: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::Path::new("target/e2e").join(which.name());
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join("strip.png");
    if path.try_exists()? {
        if !path.is_file() {
            return Err(format!("cannot write strip to {}", path.display()).into());
        }
        if let Some(shot) = screenshot {
            if aliases_frame(&path, shot)? {
                eprintln!("viewer: skipping the strip to preserve the saved images for {shot}");
                return Ok(());
            }
        }
    }
    let strip = three_rs::testing::strip(
        scene,
        |scene| scene.renderer(),
        &mut |scene: &mut Example| scene.animate(),
        &mut [
            ("", &mut |_: &mut Example| {}),
            ("", &mut |_: &mut Example| {}),
        ],
    )?;

    for (index, frame) in strip.frames.iter().enumerate() {
        println!(
            "{}: strip frame {} — {}",
            which.name(),
            index + 1,
            frame.info
        );
    }

    strip
        .try_write_png(path.to_str().expect("the example name is UTF-8"))
        .map_err(|e| format!("cannot write strip {}: {e}", path.display()))?;
    println!("{}: wrote {}", which.name(), path.display());
    Ok(())
}

/// Drives `--orbit` / `--zoom` / `--pan` through the example's own controls,
/// as synthetic events, so that what a flag renders is exactly what the same
/// drag on the window would.
fn drive(
    scene: &mut Example,
    size: (u32, u32),
    orbit: (f64, f64),
    zoom: f64,
    pan: (f64, f64),
) -> Result<(), &'static str> {
    if orbit == (0.0, 0.0) && zoom == 0.0 && pan == (0.0, 0.0) {
        return Ok(());
    }

    let centre = (size.0 as f64 / 2.0, size.1 as f64 / 2.0);
    let (controls, mut camera) = scene
        .controls_and_camera()
        .ok_or("this example has no OrbitControls for --orbit, --zoom or --pan")?;
    if !controls.enabled {
        return Err("this example disables OrbitControls");
    }
    if orbit != (0.0, 0.0) && !controls.enable_rotate {
        return Err("this example disables --orbit");
    }
    if zoom != 0.0 && !controls.enable_zoom {
        return Err("this example disables --zoom");
    }
    if pan != (0.0, 0.0) && !controls.enable_pan {
        return Err("this example disables --pan");
    }

    let at = |button: OrbitButton, x: f64, y: f64| PointerEvent {
        pointer_id: 1,
        button,
        client_x: x,
        client_y: y,
        ctrl_key: false,
        meta_key: false,
        shift_key: false,
    };

    if orbit != (0.0, 0.0) {
        controls.pointer_down(&mut camera, &at(OrbitButton::Left, centre.0, centre.1));
        controls.pointer_move(
            &mut camera,
            &at(OrbitButton::Left, centre.0 + orbit.0, centre.1 + orbit.1),
        );
        controls.pointer_up(&at(
            OrbitButton::Left,
            centre.0 + orbit.0,
            centre.1 + orbit.1,
        ));
    }

    if zoom != 0.0 {
        // One notch of a mouse wheel is 120 pixels' worth of `deltaY`, and the
        // page's `_getZoomScale` reads it that way; `--zoom N` is N notches
        // towards the scene.
        controls.wheel(
            &mut camera,
            &WheelEvent {
                client_x: centre.0,
                client_y: centre.1,
                delta_y: -120.0 * zoom,
                delta_mode: WheelDelta::Pixel,
                ctrl_key: false,
            },
        );
    }

    if pan != (0.0, 0.0) {
        controls.pointer_down(&mut camera, &at(OrbitButton::Right, centre.0, centre.1));
        controls.pointer_move(
            &mut camera,
            &at(OrbitButton::Right, centre.0 + pan.0, centre.1 + pan.1),
        );
        controls.pointer_up(&at(OrbitButton::Right, centre.0 + pan.0, centre.1 + pan.1));
    }
    Ok(())
}

// Report filesystem and PNG errors to the caller,
// including errors on the final flush, before claiming that the file exists.
fn save_png(path: &str, width: u32, height: u32, pixels: &[u8]) -> Result<(), String> {
    three_rs::testing::try_write_png(path, width, height, pixels)
        .map_err(|e| format!("cannot write screenshot {path:?}: {e}"))
}

/// Renders `frames` frames headless, reporting the steady-state frame time
/// (`--headless`), and with `path` also writes the canvas as a PNG plus the
/// result of `Renderer::present()` into an off-screen `bgra8unorm` texture, so
/// the blit the window uses is covered too (`--screenshot`).
fn screenshot(options: cli::Options) -> Result<(), Box<dyn std::error::Error>> {
    let cli::Options {
        which,
        size,
        frames,
        shot,
        orbit,
        zoom,
        pan,
        pinned,
        series,
        ..
    } = options;
    let path = shot.as_deref();
    if !pinned.is_empty() {
        for (index, (label, time)) in pinned.iter().enumerate() {
            // `--time` / `--times`: the page's clock stands still at T, which
            // is exactly what three.js' `deterministic-injection.js` does to
            // the page, except at T instead of 0. The example reads it through
            // `now_ms()` / `date_now_ms()` and so does the renderer's
            // `NodeFrame`, so nothing here has to know which clock the example
            // uses.
            //
            // A fresh scene per time, not just a fresh renderer: `range()`'s
            // draws from the deterministic `Math.random` are consumed per
            // render in this port, so a second render in the same renderer
            // would see a different sequence than three.js' first frame does.
            three_rs::testing::pin_time(Some(time * 1000.0));
            let mut scene = Example::build(which, None);
            if index == 0 {
                println!(
                    "adapter: {:?}",
                    scene.renderer().adapter_info().name.clone()
                );
            }
            scene.set_size(size.0, size.1);
            drive(&mut scene, size, orbit, zoom, pan)?;

            for _ in 0..frames {
                scene.animate();
            }

            let Some(path) = path else {
                scene
                    .renderer()
                    .device()
                    .poll(wgpu::PollType::wait_indefinitely())?;
                println!(
                    "{}: rendered {frames} frame(s) at pinned t={time}s",
                    which.name()
                );
                continue;
            };
            let (width, height, pixels) = scene.renderer().read_canvas_pixels()?;
            let out = if !series {
                path.to_string()
            } else {
                format!("{}_{label}.png", path.strip_suffix(".png").unwrap_or(path))
            };
            save_png(&out, width, height, &pixels)?;
            println!(
                "wrote {out} ({width}x{height}) at pinned t={time}s \
                 (Date.now() = performance.now() = {}ms)",
                time * 1000.0
            );
        }

        three_rs::testing::pin_time(None);
        return Ok(());
    }

    let mut scene = Example::build(which, None);
    println!(
        "adapter: {:?}",
        scene.renderer().adapter_info().name.clone()
    );
    scene.set_size(size.0, size.1);
    drive(&mut scene, size, orbit, zoom, pan)?;

    // Each frame is timed from the example's `animate()` to the GPU finishing
    // it — there is no vsync here, so this is the whole cost of a frame, the
    // number the e2e harness's steady-frame ceiling is compared against. The
    // clock runs, so the example animates exactly as it does in the window.
    let mut timer = FrameTimer::new();
    for frame in 0..frames {
        let t0 = Instant::now();
        scene.animate();
        scene
            .renderer()
            .device()
            .poll(wgpu::PollType::wait_indefinitely())?;
        let elapsed = t0.elapsed();
        timer.record(elapsed);
        if std::env::var("VIEWER_TRACE").is_ok() {
            eprintln!("frame {frame}: {:.2} ms", elapsed.as_secs_f64() * 1e3);
        }
    }
    println!(
        "{} — {}x{} — {frames} frame(s) headless — frame {}",
        which.name(),
        size.0,
        size.1,
        timer.report()
    );

    // The diagnostic strip animates three more frames. Save the requested
    // frame and its presentation first, while they still show frame N.
    if let Some(path) = path {
        save_frame(&mut scene, path, frames)?;
    }
    write_strip(which, &mut scene, path)
}

fn save_frame(
    scene: &mut Example,
    path: &str,
    frames: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let (width, height, pixels) = scene.renderer().read_canvas_pixels()?;
    let present_path = presentation_path(path);
    let check_distinct = || -> Result<(), Box<dyn std::error::Error>> {
        if std::path::Path::new(&present_path).try_exists()?
            && same_file::is_same_file(path, &present_path)?
        {
            return Err(
                format!("presentation output {present_path} aliases screenshot {path}").into(),
            );
        }
        Ok(())
    };
    // A dangling symlink may only start resolving when we create the first PNG.
    let existed = std::path::Path::new(path).try_exists()?;
    if existed {
        check_distinct()?;
    }
    save_png(path, width, height, &pixels)?;
    if !existed {
        check_distinct()?;
    }
    println!("wrote {path} ({width}x{height}) after {frames} frame(s)");

    // And the present path, into the format a Wayland surface hands out.
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let device = scene.renderer().device().clone();
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("viewer present check"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    if !scene.renderer().present(&view, format) {
        return Err("nothing to present for screenshot".into());
    }

    let bytes_per_row = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("viewer present readback"),
        size: (bytes_per_row * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    scene.renderer().queue().submit(Some(encoder.finish()));

    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let padded = slice.get_mapped_range()?.to_vec();
    buffer.unmap();

    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * bytes_per_row) as usize;
        for px in 0..width as usize {
            let p = start + px * 4;
            rgba.extend_from_slice(&[padded[p + 2], padded[p + 1], padded[p], padded[p + 3]]);
        }
    }

    save_png(&present_path, width, height, &rgba)?;
    println!("wrote {present_path} (the blit Renderer::present() does)");
    Ok(())
}

/// The viewer's entry point; `src/bin/viewer.rs` calls it on every target but
/// wasm32.
pub fn main() -> ExitCode {
    let options = match cli::parse() {
        Ok(Some(options)) => options,
        Ok(None) => return ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("viewer: {err}\nTry viewer --help");
            return ExitCode::from(2);
        }
    };
    if let Err(err) = options.which.check_assets() {
        eprintln!("viewer: {err}");
        return ExitCode::FAILURE;
    }
    let result = if options.headless {
        screenshot(options)
    } else {
        window(options.which, options.size)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("viewer: {err}");
            ExitCode::FAILURE
        }
    }
}

fn window(which: Which, size: (u32, u32)) -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let now = Instant::now();
    let mut viewer = Viewer {
        which,
        instance: None,
        scene: None,
        gpu: None,
        requested_size: size,
        frames: 0,
        last_report: now,
        timer: FrameTimer::new(),
        cursor: (0.0, 0.0),
        dragging: None,
        modifiers: (false, false),
        autoswitch: std::env::var("VIEWER_AUTOSWITCH")
            .ok()
            .and_then(|v| v.parse().ok()),
        last_switch: now,
    };

    event_loop.run_app(&mut viewer)?;
    Ok(())
}

#[cfg(test)]
mod asset_tests {
    use super::{Direction, Example, Which};
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    #[test]
    fn viewer_instance_keeps_the_cloud_computed_during_init() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: three_rs::BACKENDS,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        three_rs::testing::pin_time(Some(0.));
        let mut scene = Example::build(Which::ComputeTexture3d, Some(instance));
        assert_eq!(scene.renderer().info().compute.calls, 1);
        three_rs::testing::pin_time(Some(500.));
        scene.animate();
        assert_eq!(scene.renderer().info().compute.calls, 2);
        assert_eq!(scene.renderer().node_frame().time, 0.5);
        let (w, h, pixels) = scene.renderer().read_canvas_pixels().unwrap();
        assert_eq!((w, h, pixels.len()), (800, 500, 800 * 500 * 4));
        three_rs::testing::pin_time(Some(0.));
    }

    fn web_assets(name: &str) -> Option<Vec<String>> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("web/manifests")
            .join(format!("{name}.json"));
        match std::fs::read(&path) {
            Ok(bytes) => Some(serde_json::from_slice(&bytes).unwrap()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => panic!("{}: {e}", path.display()),
        }
    }

    #[test]
    fn cycling_skips_missing_assets_in_both_directions_and_wraps() {
        let assets: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("viewer_assets.json")).unwrap();
        let local = |scene: Which| assets[scene.name()].is_empty();
        let first = Which::DepthTexture;
        let next = Which::Morphtargets;
        assert!(local(first));
        assert_eq!(first.neighbor(Direction::Next, local), Some(next));
        assert_eq!(next.neighbor(Direction::Previous, local), Some(first));
        let last = first.neighbor(Direction::Previous, local).unwrap();
        assert_eq!(last.neighbor(Direction::Next, local), Some(first));
        assert_eq!(first.neighbor(Direction::Next, |s| s == first), None);
    }

    #[test]
    fn all_viewer_scenes_have_assets_and_match_the_browser_when_graded() {
        let assets: BTreeMap<String, Vec<String>> =
            serde_json::from_str(include_str!("viewer_assets.json")).unwrap();
        assert_eq!(assets.len(), Which::ALL.len());
        for which in Which::ALL {
            let name = which.name();
            let files = &assets[name];
            if let Some(expected) = web_assets(name) {
                assert_eq!(files, &expected, "{name}");
            }
            for file in files {
                assert!(
                    file.starts_with("examples/") && !file.contains(".."),
                    "{file}"
                );
            }
        }
    }

    // The browser manifest generator only covers graded scenes. Reuse those
    // manifests and trace the other examples with the same IO recorder.
    #[test]
    #[ignore = "requires a GPU and a three.js checkout"]
    fn generate_viewer_assets() {
        let three = three_rs::testing::three_js_dir();
        let mut assets = BTreeMap::new();
        for which in Which::ALL {
            if matches!(which, Which::LightprobesSponza | Which::VxgiSponza) {
                // Every asset comes from the pinned Khronos manifest.
                assets.insert(which.name(), Vec::<String>::new());
                continue;
            }
            if matches!(which, Which::ComputeRasterizerIbl) {
                // The meshlet stream is generated outside the upstream checkout.
                let mut files = [
                    "DamagedHelmet.bin",
                    "DamagedHelmet.gltf",
                    "Default_AO.jpg",
                    "Default_albedo.jpg",
                    "Default_emissive.jpg",
                    "Default_metalRoughness.jpg",
                    "Default_normal.jpg",
                ]
                .map(|name| format!("examples/models/gltf/DamagedHelmet/glTF/{name}"))
                .to_vec();
                files.push(
                    "examples/textures/equirectangular/royal_esplanade_2k.hdr.jpg".to_owned(),
                );
                assets.insert(which.name(), files);
                continue;
            }
            if matches!(which, Which::LoaderMaterialx) {
                assets.insert(
                    which.name(),
                    [
                        "materialx/resources/Images/grid.png",
                        "models/gltf/ShaderBall.glb",
                        "textures/brick_bump.jpg",
                        "textures/brick_diffuse.jpg",
                        "textures/brick_roughness.jpg",
                        "textures/equirectangular/san_giuseppe_bridge_2k.hdr",
                    ]
                    .map(|f| format!("examples/{f}"))
                    .to_vec(),
                );
                continue;
            }
            if matches!(which, Which::MaterialsTextureHtml) {
                assets.insert(
                    which.name(),
                    [
                        "textures/758px-Canestra_di_frutta_(Caravaggio).jpg",
                        "webgpu_materials_texture_html.html",
                    ]
                    .map(|f| format!("examples/{f}"))
                    .to_vec(),
                );
                continue;
            }
            let files = web_assets(which.name()).unwrap_or_else(|| {
                three_rs::io::start_recording();
                let _scene = Example::build_raw(which);
                let paths = three_rs::io::stop_recording();
                let files: BTreeSet<_> = paths
                    .iter()
                    .map(|path| {
                        path.strip_prefix(&three)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/")
                    })
                    .collect();
                files.into_iter().collect()
            });
            assets.insert(which.name(), files);
        }
        std::fs::create_dir_all("target").unwrap();
        std::fs::write(
            "target/viewer_assets.json",
            serde_json::to_string_pretty(&assets).unwrap() + "\n",
        )
        .unwrap();
    }
}
