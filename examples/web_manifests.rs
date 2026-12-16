//! Generates the browser shell's per-example asset manifests (issue #128).
//!
//! ```sh
//! cargo run --release --example web_manifests            # write them
//! cargo run --release --example web_manifests -- --check # fail if stale
//! ```
//!
//! **Why a generator.** The shell has to fetch every file an example reads
//! before it can call that example's `init()`, and the list of files is a
//! property of the code, not of anybody's memory of it. So it is never written
//! by hand: this tool switches the I/O seam's recorder on
//! ([`three_rs::io::start_recording`]), runs each graded example's `init()`
//! natively, and writes down exactly what the loaders asked for. An example
//! that gains a texture gains it in its manifest on the next run, and
//! `--check` fails the build until someone does that run.
//!
//! Same shape as `examples/gallery.rs`, and for the same reason: one tool, one
//! source of truth, output committed. Like the gallery's thumbnails it needs a
//! GPU, because `init()` builds a `Renderer`; that is why the freshness gate
//! CI runs is the `#[test]` at the bottom, which needs neither GPU nor
//! checkout and only asserts that the committed set of manifests is exactly
//! the README's set of graded examples.
//!
//! **Nothing of Three's is committed.** A manifest holds paths relative to the
//! three.js checkout, which is what the shell appends to a pinned
//! `raw.githubusercontent.com` URL; no asset byte ever enters this repository,
//! the same promise `examples/gallery.rs` keeps.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[path = "webgpu_depth_texture.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_depth_texture;

#[path = "webgpu_instance_mesh.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_instance_mesh;

#[path = "webgpu_materials_basic.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_materials_basic;
#[path = "webgpu_materials_displacementmap.rs"]
#[allow(dead_code)]
mod webgpu_materials_displacementmap;
#[path = "webgpu_materials_envmaps_groundprojected.rs"]
#[allow(dead_code)]
mod webgpu_materials_envmaps_groundprojected;
#[path = "webgpu_materials_lightmap.rs"]
#[allow(dead_code)]
mod webgpu_materials_lightmap;
#[path = "webgpu_parallax_uv.rs"]
#[allow(dead_code)]
mod webgpu_parallax_uv;
#[path = "webgpu_tonemapping.rs"]
#[allow(dead_code)]
mod webgpu_tonemapping;
#[path = "webgpu_volume_cloud.rs"]
#[allow(dead_code)]
mod webgpu_volume_cloud;

#[path = "webgpu_rtt.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_rtt;

#[path = "webgpu_lights_phong.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_lights_phong;

#[path = "webgpu_morphtargets.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_morphtargets;
#[path = "webgpu_morphtargets_face.rs"]
#[allow(dead_code)]
mod webgpu_morphtargets_face;

#[path = "webgpu_shadow_contact.rs"]
#[allow(dead_code)]
mod webgpu_shadow_contact;
#[path = "webgpu_shadowmap.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_shadowmap;
#[path = "webgpu_shadowmap_csm.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap_csm;

#[path = "webgpu_lights_physical.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_lights_physical;
#[path = "webgpu_lights_spotlight.rs"]
#[allow(dead_code)]
mod webgpu_lights_spotlight;

#[path = "webgpu_postprocessing_masking.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_masking;

#[path = "webgpu_tsl_galaxy.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_tsl_galaxy;

#[path = "webgpu_skinning.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_skinning;

#[path = "webgpu_mesh_batch.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_mesh_batch;

#[path = "webgpu_postprocessing_radial_blur.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_radial_blur;

#[path = "webgpu_materials.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_materials;

#[path = "webgpu_postprocessing_ao.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_ao;
#[path = "webgpu_postprocessing_ssaa.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_ssaa;
#[path = "webgpu_postprocessing_sss.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_sss;

#[path = "webgpu_pmrem_cubemap.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_pmrem_cubemap;

#[path = "webgpu_postprocessing_bloom_selective.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_bloom_selective;

#[path = "webgpu_compute_geometry.rs"]
#[allow(dead_code)]
mod webgpu_compute_geometry;
#[path = "webgpu_compute_points.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_compute_points;

#[path = "webgpu_lines_fat.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_lines_fat;

#[path = "webgpu_lines_fat_raycasting.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_lines_fat_raycasting;
#[path = "webgpu_lines_fat_wireframe.rs"]
#[allow(dead_code)]
mod webgpu_lines_fat_wireframe;

#[path = "webgpu_pmrem_test.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_pmrem_test;

#[path = "webgpu_postprocessing_difference.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_difference;

#[path = "webgpu_postprocessing_direct.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_direct;

#[path = "webgpu_furnace_test.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_furnace_test;

#[path = "webgpu_postprocessing_anamorphic.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_anamorphic;

#[path = "webgpu_pmrem_scene.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_pmrem_scene;

#[path = "webgpu_postprocessing_bloom.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_bloom;

#[path = "webgpu_materials_envmaps.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_materials_envmaps;
#[path = "webgpu_materials_transmission.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_materials_transmission;

#[path = "webgpu_materials_cubemap_mipmaps.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_materials_cubemap_mipmaps;

#[path = "webgpu_postprocessing_bloom_emissive.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_bloom_emissive;

#[path = "webgpu_instance_uniform.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_instance_uniform;

#[path = "webgpu_tsl_interoperability.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_tsl_interoperability;

#[path = "webgpu_pmrem_equirectangular.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_pmrem_equirectangular;

#[path = "webgpu_postprocessing_ca.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_ca;

#[path = "webgpu_postprocessing_transition.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_transition;

#[path = "webgpu_postprocessing_sobel.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_sobel;

#[path = "webgpu_postprocessing_fxaa.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_fxaa;

#[path = "webgpu_procedural_texture.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_procedural_texture;

#[path = "webgpu_loader_gltf.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_loader_gltf;

#[path = "webgpu_mrt.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_mrt;
#[path = "webgpu_mrt_mask.rs"]
#[allow(dead_code)]
mod webgpu_mrt_mask;

#[path = "webgpu_custom_fog_background.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_custom_fog_background;

#[path = "webgpu_loader_gltf_sheen.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_loader_gltf_sheen;

#[path = "webgpu_deferred.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_deferred;

#[path = "webgpu_loader_gltf_anisotropy.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_loader_gltf_anisotropy;

#[path = "webgpu_loader_gltf_dispersion.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf_dispersion;
#[path = "webgpu_loader_gltf_iridescence.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_loader_gltf_iridescence;
#[path = "webgpu_loader_gltf_transmission.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_loader_gltf_transmission;

#[path = "webgpu_compute_texture.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_compute_texture;
#[path = "webgpu_compute_texture_3d.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_compute_texture_3d;
#[path = "webgpu_materials_texture_manualmipmap.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_materials_texture_manualmipmap;
#[path = "webgpu_textures_2d-array.rs"]
#[allow(dead_code)]
mod webgpu_textures_2d_array;
#[path = "webgpu_textures_2d-array_compressed.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_textures_2d_array_compressed;
#[path = "webgpu_tsl_angular_slicing.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_tsl_angular_slicing;
#[path = "webgpu_tsl_raging_sea.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_tsl_raging_sea;
#[path = "webgpu_tsl_vfx_flames.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_tsl_vfx_flames;
#[path = "webgpu_tsl_vfx_tornado.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_tsl_vfx_tornado;

#[path = "webgpu_shadowmap_vsm.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_shadowmap_vsm;
#[path = "webgpu_volume_perlin.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_volume_perlin;

#[path = "webgpu_shadowmap_pointlight.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_shadowmap_pointlight;
#[path = "webgpu_struct_drawindirect.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_struct_drawindirect;

#[path = "webgpu_animation_retargeting.rs"]
#[allow(dead_code)]
mod webgpu_animation_retargeting;
#[path = "webgpu_animation_retargeting_readyplayer.rs"]
#[allow(dead_code)]
mod webgpu_animation_retargeting_readyplayer;
#[path = "webgpu_backdrop_water.rs"]
#[allow(dead_code)]
mod webgpu_backdrop_water;
#[path = "webgpu_camera_array.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_camera_array;
#[path = "webgpu_caustics.rs"]
#[allow(dead_code)]
mod webgpu_caustics;
#[path = "webgpu_clearcoat.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_clearcoat;
#[path = "webgpu_compute_particles_rain.rs"]
#[allow(dead_code)]
mod webgpu_compute_particles_rain;
#[path = "webgpu_compute_particles_snow.rs"]
#[allow(dead_code)]
mod webgpu_compute_particles_snow;
#[path = "webgpu_compute_water.rs"]
#[allow(dead_code)]
mod webgpu_compute_water;
#[path = "webgpu_cubemap_dynamic.rs"]
#[allow(dead_code)]
mod webgpu_cubemap_dynamic;
#[path = "webgpu_custom_fog_scattering.rs"]
#[allow(dead_code)]
mod webgpu_custom_fog_scattering;
#[path = "webgpu_equirectangular.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_equirectangular;
#[path = "webgpu_fog_height.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_fog_height;
#[path = "webgpu_gaussian_splat.rs"]
#[allow(dead_code)]
mod webgpu_gaussian_splat;
#[path = "webgpu_generator_building.rs"]
#[allow(dead_code)]
mod webgpu_generator_building;
#[path = "webgpu_geometry_loft.rs"]
#[allow(dead_code)]
mod webgpu_geometry_loft;
#[path = "webgpu_instance_points.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_instance_points;
#[path = "webgpu_layers.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_layers;
#[path = "webgpu_lensflares.rs"]
#[allow(dead_code)]
mod webgpu_lensflares;
#[path = "webgpu_lightprobes.rs"]
#[allow(dead_code)]
mod webgpu_lightprobes;
#[path = "webgpu_lightprobes_complex.rs"]
#[allow(dead_code)]
mod webgpu_lightprobes_complex;
#[path = "webgpu_lights_clustered.rs"]
#[allow(dead_code)]
mod webgpu_lights_clustered;
#[path = "webgpu_lights_dynamic.rs"]
#[allow(dead_code)]
mod webgpu_lights_dynamic;
#[path = "webgpu_lights_ies_spotlight.rs"]
#[allow(dead_code)]
mod webgpu_lights_ies_spotlight;
#[path = "webgpu_lights_selective.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_lights_selective;
#[path = "webgpu_lights_sunlight.rs"]
#[allow(dead_code)]
mod webgpu_lights_sunlight;
#[path = "webgpu_loader_gltf_compressed.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_loader_gltf_compressed;
#[path = "webgpu_materials_retroreflection.rs"]
#[allow(dead_code)]
mod webgpu_materials_retroreflection;
#[path = "webgpu_materials_sss.rs"]
#[allow(dead_code)]
mod webgpu_materials_sss;
#[path = "webgpu_materials_toon.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_materials_toon;
#[path = "webgpu_mirror.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_mirror;
#[path = "webgpu_modifier_curve.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_modifier_curve;
#[path = "webgpu_multiple_rendertargets.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_multiple_rendertargets;
#[path = "webgpu_multiple_rendertargets_readback.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_multiple_rendertargets_readback;
#[path = "webgpu_occlusion.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_occlusion;
#[path = "webgpu_particles.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_particles;
#[path = "webgpu_particles_soft.rs"]
#[allow(dead_code)]
mod webgpu_particles_soft;
#[path = "webgpu_postprocessing_fog.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_fog;
#[path = "webgpu_reflection.rs"]
#[allow(dead_code)]
mod webgpu_reflection;
#[path = "webgpu_reflection_blurred.rs"]
#[allow(dead_code)]
mod webgpu_reflection_blurred;
#[path = "webgpu_reflection_roughness.rs"]
#[allow(dead_code)]
mod webgpu_reflection_roughness;
#[path = "webgpu_sculpt.rs"]
#[allow(dead_code)]
mod webgpu_sculpt;
#[path = "webgpu_shadowmap_array.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap_array;
#[path = "webgpu_shadowmap_opacity.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_shadowmap_opacity;
#[path = "webgpu_skinning_instancing.rs"]
#[allow(dead_code)]
mod webgpu_skinning_instancing;
#[path = "webgpu_texturegather.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_texturegather;
#[path = "webgpu_texturegrad.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_texturegrad;
#[path = "webgpu_textures_partialupdate.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_textures_partialupdate;
#[path = "webgpu_tsl_procedural_terrain.rs"]
#[allow(dead_code)]
mod webgpu_tsl_procedural_terrain;
#[path = "webgpu_tsl_wood.rs"]
#[allow(dead_code)]
mod webgpu_tsl_wood;
#[path = "webgpu_volume_caustics.rs"]
#[allow(dead_code)]
mod webgpu_volume_caustics;

#[path = "webgpu_loader_gltf_diffuse_roughness.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_loader_gltf_diffuse_roughness;

#[path = "webgpu_backdrop.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_backdrop;
#[path = "webgpu_backdrop_area.rs"]
#[allow(dead_code)]
mod webgpu_backdrop_area;
#[path = "webgpu_clipping.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_clipping;
#[path = "webgpu_clipping_stencil.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_clipping_stencil;
#[path = "webgpu_cubemap_adjustments.rs"]
#[allow(dead_code)]
mod webgpu_cubemap_adjustments;
#[path = "webgpu_cubemap_mix.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_cubemap_mix;
#[path = "webgpu_display_stereo.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_display_stereo;
#[path = "webgpu_lightprobe.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_lightprobe;
#[path = "webgpu_lightprobe_cubecamera.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_lightprobe_cubecamera;
#[path = "webgpu_ocean.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_ocean;
#[path = "webgpu_oit.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_oit;
#[path = "webgpu_portal.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_portal;
#[path = "webgpu_postprocessing_3dlut.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_3dlut;
#[path = "webgpu_postprocessing_dof_basic.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_dof_basic;
#[path = "webgpu_postprocessing_godrays.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_godrays;
#[path = "webgpu_postprocessing_lensflare.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_lensflare;
#[path = "webgpu_postprocessing_motion_blur.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_motion_blur;
#[path = "webgpu_postprocessing_outline.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_outline;
#[path = "webgpu_postprocessing_ssr.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_postprocessing_ssr;
#[path = "webgpu_sandbox.rs"]
#[allow(dead_code)]
mod webgpu_sandbox;
#[path = "webgpu_sky.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_sky;
#[path = "webgpu_tsl_earth.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_tsl_earth;
#[path = "webgpu_tsl_halftone.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_tsl_halftone;
#[path = "webgpu_water.rs"]
#[allow(dead_code)]
mod webgpu_water;

#[path = "webgpu_instance_sprites.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_instance_sprites;
#[path = "webgpu_skinning_points.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_skinning_points;
#[path = "webgpu_sprites.rs"]
#[allow(dead_code)] // only `init()` is called here
mod webgpu_sprites;

/// Every graded example, in the README's order, paired with a call of its
/// `init()`.
///
/// Hand-maintained, like the viewer's table next door, and checked against the
/// README by [`tests::the_table_is_the_readme_table`] — a `#[path]` attribute
/// takes a string literal, so the module includes above cannot be generated
/// from a list and the list cannot be generated from them.
///
/// The `App` each `init()` returns is dropped immediately: all this tool wants
/// is what the loaders read on the way.
#[allow(clippy::type_complexity)]
const GRADED: &[(&str, fn())] = &[
    (
        "webgpu_depth_texture",
        || drop(webgpu_depth_texture::init()),
    ),
    (
        "webgpu_instance_mesh",
        || drop(webgpu_instance_mesh::init()),
    ),
    ("webgpu_materials_basic", || {
        drop(webgpu_materials_basic::init())
    }),
    ("webgpu_rtt", || drop(webgpu_rtt::init())),
    ("webgpu_lights_phong", || drop(webgpu_lights_phong::init())),
    ("webgpu_morphtargets", || drop(webgpu_morphtargets::init())),
    ("webgpu_shadowmap", || drop(webgpu_shadowmap::init())),
    ("webgpu_lights_physical", || {
        drop(webgpu_lights_physical::init())
    }),
    ("webgpu_postprocessing_masking", || {
        drop(webgpu_postprocessing_masking::init())
    }),
    ("webgpu_tsl_galaxy", || drop(webgpu_tsl_galaxy::init())),
    ("webgpu_skinning", || drop(webgpu_skinning::init())),
    ("webgpu_mesh_batch", || drop(webgpu_mesh_batch::init())),
    ("webgpu_postprocessing_radial_blur", || {
        drop(webgpu_postprocessing_radial_blur::init())
    }),
    ("webgpu_materials", || drop(webgpu_materials::init())),
    ("webgpu_postprocessing_ssaa", || {
        drop(webgpu_postprocessing_ssaa::init())
    }),
    (
        "webgpu_pmrem_cubemap",
        || drop(webgpu_pmrem_cubemap::init()),
    ),
    ("webgpu_postprocessing_bloom_selective", || {
        drop(webgpu_postprocessing_bloom_selective::init())
    }),
    ("webgpu_compute_points", || {
        drop(webgpu_compute_points::init())
    }),
    ("webgpu_lines_fat", || drop(webgpu_lines_fat::init())),
    ("webgpu_lines_fat_raycasting", || {
        drop(webgpu_lines_fat_raycasting::init())
    }),
    ("webgpu_pmrem_test", || drop(webgpu_pmrem_test::init())),
    ("webgpu_postprocessing_difference", || {
        drop(webgpu_postprocessing_difference::init())
    }),
    ("webgpu_postprocessing_direct", || {
        drop(webgpu_postprocessing_direct::init())
    }),
    ("webgpu_furnace_test", || drop(webgpu_furnace_test::init())),
    ("webgpu_postprocessing_anamorphic", || {
        drop(webgpu_postprocessing_anamorphic::init())
    }),
    ("webgpu_pmrem_scene", || drop(webgpu_pmrem_scene::init())),
    ("webgpu_postprocessing_bloom", || {
        drop(webgpu_postprocessing_bloom::init())
    }),
    ("webgpu_materials_envmaps", || {
        drop(webgpu_materials_envmaps::init())
    }),
    ("webgpu_materials_cubemap_mipmaps", || {
        drop(webgpu_materials_cubemap_mipmaps::init())
    }),
    ("webgpu_postprocessing_bloom_emissive", || {
        drop(webgpu_postprocessing_bloom_emissive::init())
    }),
    ("webgpu_instance_uniform", || {
        drop(webgpu_instance_uniform::init())
    }),
    ("webgpu_tsl_interoperability", || {
        drop(webgpu_tsl_interoperability::init())
    }),
    ("webgpu_pmrem_equirectangular", || {
        drop(webgpu_pmrem_equirectangular::init())
    }),
    ("webgpu_postprocessing_ca", || {
        drop(webgpu_postprocessing_ca::init())
    }),
    ("webgpu_loader_gltf", || drop(webgpu_loader_gltf::init())),
    ("webgpu_mrt", || drop(webgpu_mrt::init())),
    ("webgpu_custom_fog_background", || {
        drop(webgpu_custom_fog_background::init())
    }),
    ("webgpu_loader_gltf_sheen", || {
        drop(webgpu_loader_gltf_sheen::init())
    }),
    ("webgpu_deferred", || drop(webgpu_deferred::init())),
    ("webgpu_loader_gltf_anisotropy", || {
        drop(webgpu_loader_gltf_anisotropy::init())
    }),
    ("webgpu_loader_gltf_transmission", || {
        drop(webgpu_loader_gltf_transmission::init())
    }),
    ("webgpu_materials_texture_manualmipmap", || {
        drop(webgpu_materials_texture_manualmipmap::init())
    }),
    ("webgpu_tsl_vfx_flames", || {
        drop(webgpu_tsl_vfx_flames::init())
    }),
    ("webgpu_procedural_texture", || {
        drop(webgpu_procedural_texture::init())
    }),
    ("webgpu_postprocessing_sobel", || {
        drop(webgpu_postprocessing_sobel::init())
    }),
    ("webgpu_postprocessing_transition", || {
        drop(webgpu_postprocessing_transition::init())
    }),
    ("webgpu_tsl_raging_sea", || {
        drop(webgpu_tsl_raging_sea::init())
    }),
    ("webgpu_tsl_angular_slicing", || {
        drop(webgpu_tsl_angular_slicing::init())
    }),
    ("webgpu_textures_2d-array_compressed", || {
        drop(webgpu_textures_2d_array_compressed::init())
    }),
    ("webgpu_compute_texture", || {
        drop(webgpu_compute_texture::init())
    }),
    (
        "webgpu_volume_perlin",
        || drop(webgpu_volume_perlin::init()),
    ),
    (
        "webgpu_shadowmap_vsm",
        || drop(webgpu_shadowmap_vsm::init()),
    ),
    ("webgpu_shadowmap_pointlight", || {
        drop(webgpu_shadowmap_pointlight::init())
    }),
    ("webgpu_struct_drawindirect", || {
        drop(webgpu_struct_drawindirect::init())
    }),
    ("webgpu_particles", || drop(webgpu_particles::init())),
    ("webgpu_clearcoat", || drop(webgpu_clearcoat::init())),
    ("webgpu_modifier_curve", || {
        drop(webgpu_modifier_curve::init())
    }),
    ("webgpu_camera_array", || drop(webgpu_camera_array::init())),
    ("webgpu_sprites", || drop(webgpu_sprites::init())),
    ("webgpu_instance_sprites", || {
        drop(webgpu_instance_sprites::init())
    }),
    ("webgpu_materials_toon", || {
        drop(webgpu_materials_toon::init())
    }),
    ("webgpu_occlusion", || drop(webgpu_occlusion::init())),
    ("webgpu_fog_height", || drop(webgpu_fog_height::init())),
    ("webgpu_shadowmap_opacity", || {
        drop(webgpu_shadowmap_opacity::init())
    }),
    ("webgpu_multiple_rendertargets", || {
        drop(webgpu_multiple_rendertargets::init())
    }),
    ("webgpu_multiple_rendertargets_readback", || {
        drop(webgpu_multiple_rendertargets_readback::init())
    }),
    ("webgpu_texturegrad", || drop(webgpu_texturegrad::init())),
    (
        "webgpu_texturegather",
        || drop(webgpu_texturegather::init()),
    ),
    ("webgpu_postprocessing_fxaa", || {
        drop(webgpu_postprocessing_fxaa::init())
    }),
    ("webgpu_lights_selective", || {
        drop(webgpu_lights_selective::init())
    }),
    ("webgpu_loader_gltf_compressed", || {
        drop(webgpu_loader_gltf_compressed::init())
    }),
    ("webgpu_equirectangular", || {
        drop(webgpu_equirectangular::init())
    }),
    ("webgpu_skinning_points", || {
        drop(webgpu_skinning_points::init())
    }),
    ("webgpu_instance_points", || {
        drop(webgpu_instance_points::init())
    }),
    ("webgpu_textures_partialupdate", || {
        drop(webgpu_textures_partialupdate::init())
    }),
    ("webgpu_layers", || drop(webgpu_layers::init())),
    ("webgpu_loader_gltf_diffuse_roughness", || {
        drop(webgpu_loader_gltf_diffuse_roughness::init())
    }),
    ("webgpu_cubemap_mix", || drop(webgpu_cubemap_mix::init())),
    ("webgpu_mirror", || drop(webgpu_mirror::init())),
    ("webgpu_tsl_halftone", || drop(webgpu_tsl_halftone::init())),
    ("webgpu_tsl_earth", || drop(webgpu_tsl_earth::init())),
    ("webgpu_lightprobe", || drop(webgpu_lightprobe::init())),
    // The one async `init()` (`LightProbeGenerator.fromCubeRenderTarget` reads
    // back from the GPU), driven to completion as the page's own `main()`, the
    // viewer and the e2e rung do. Dropping the bare future ran nothing and
    // recorded an empty manifest (#271).
    ("webgpu_lightprobe_cubecamera", || {
        drop(pollster::block_on(webgpu_lightprobe_cubecamera::init()))
    }),
    ("webgpu_sky", || drop(webgpu_sky::init())),
    ("webgpu_backdrop", || drop(webgpu_backdrop::init())),
    ("webgpu_postprocessing_motion_blur", || {
        drop(webgpu_postprocessing_motion_blur::init())
    }),
    ("webgpu_display_stereo", || {
        drop(webgpu_display_stereo::init())
    }),
    ("webgpu_ocean", || drop(webgpu_ocean::init())),
    ("webgpu_postprocessing_godrays", || {
        drop(webgpu_postprocessing_godrays::init())
    }),
    ("webgpu_postprocessing_lensflare", || {
        drop(webgpu_postprocessing_lensflare::init())
    }),
    ("webgpu_postprocessing_dof_basic", || {
        drop(webgpu_postprocessing_dof_basic::init())
    }),
    ("webgpu_postprocessing_ssr", || {
        drop(webgpu_postprocessing_ssr::init())
    }),
    ("webgpu_postprocessing_3dlut", || {
        drop(webgpu_postprocessing_3dlut::init())
    }),
    ("webgpu_postprocessing_outline", || {
        drop(webgpu_postprocessing_outline::init())
    }),
    ("webgpu_oit", || drop(webgpu_oit::init())),
    ("webgpu_clipping", || drop(webgpu_clipping::init())),
    ("webgpu_clipping_stencil", || {
        drop(webgpu_clipping_stencil::init())
    }),
    ("webgpu_loader_gltf_iridescence", || {
        drop(webgpu_loader_gltf_iridescence::init())
    }),
    ("webgpu_materials_transmission", || {
        drop(webgpu_materials_transmission::init())
    }),
    ("webgpu_portal", || drop(webgpu_portal::init())),
    ("webgpu_lines_fat_wireframe", || {
        drop(webgpu_lines_fat_wireframe::init())
    }),
    ("webgpu_textures_2d-array", || {
        drop(webgpu_textures_2d_array::init())
    }),
    ("webgpu_loader_gltf_dispersion", || {
        drop(webgpu_loader_gltf_dispersion::init())
    }),
    ("webgpu_materials_lightmap", || {
        drop(webgpu_materials_lightmap::init())
    }),
    ("webgpu_materials_displacementmap", || {
        drop(webgpu_materials_displacementmap::init())
    }),
    ("webgpu_parallax_uv", || drop(webgpu_parallax_uv::init())),
    ("webgpu_morphtargets_face", || {
        drop(webgpu_morphtargets_face::init())
    }),
    ("webgpu_tonemapping", || drop(webgpu_tonemapping::init())),
    ("webgpu_volume_cloud", || drop(webgpu_volume_cloud::init())),
    ("webgpu_materials_envmaps_groundprojected", || {
        drop(webgpu_materials_envmaps_groundprojected::init())
    }),
    ("webgpu_mrt_mask", || drop(webgpu_mrt_mask::init())),
    ("webgpu_water", || drop(webgpu_water::init())),
    ("webgpu_postprocessing_ao", || {
        drop(webgpu_postprocessing_ao::init())
    }),
    ("webgpu_postprocessing_sss", || {
        drop(webgpu_postprocessing_sss::init())
    }),
    ("webgpu_sandbox", || drop(webgpu_sandbox::init())),
    (
        "webgpu_backdrop_area",
        || drop(webgpu_backdrop_area::init()),
    ),
    ("webgpu_cubemap_adjustments", || {
        drop(webgpu_cubemap_adjustments::init())
    }),
    ("webgpu_compute_geometry", || {
        drop(webgpu_compute_geometry::init())
    }),
    ("webgpu_tsl_vfx_tornado", || {
        drop(webgpu_tsl_vfx_tornado::init())
    }),
    ("webgpu_compute_texture_3d", || {
        drop(webgpu_compute_texture_3d::init())
    }),
    ("webgpu_shadow_contact", || {
        drop(webgpu_shadow_contact::init())
    }),
    ("webgpu_lights_spotlight", || {
        drop(webgpu_lights_spotlight::init())
    }),
    ("webgpu_reflection_roughness", || {
        drop(webgpu_reflection_roughness::init())
    }),
    ("webgpu_reflection_blurred", || {
        drop(webgpu_reflection_blurred::init())
    }),
    (
        "webgpu_shadowmap_csm",
        || drop(webgpu_shadowmap_csm::init()),
    ),
    ("webgpu_reflection", || drop(webgpu_reflection::init())),
    ("webgpu_shadowmap_array", || {
        drop(webgpu_shadowmap_array::init())
    }),
    ("webgpu_backdrop_water", || {
        drop(webgpu_backdrop_water::init())
    }),
    ("webgpu_particles_soft", || {
        drop(webgpu_particles_soft::init())
    }),
    ("webgpu_postprocessing_fog", || {
        drop(webgpu_postprocessing_fog::init())
    }),
    ("webgpu_compute_particles_snow", || {
        drop(webgpu_compute_particles_snow::init())
    }),
    ("webgpu_compute_particles_rain", || {
        drop(webgpu_compute_particles_rain::init())
    }),
    ("webgpu_lights_dynamic", || {
        drop(webgpu_lights_dynamic::init())
    }),
    ("webgpu_lights_ies_spotlight", || {
        drop(webgpu_lights_ies_spotlight::init())
    }),
    ("webgpu_lights_sunlight", || {
        drop(webgpu_lights_sunlight::init())
    }),
    ("webgpu_tsl_procedural_terrain", || {
        drop(webgpu_tsl_procedural_terrain::init())
    }),
    ("webgpu_lightprobes", || drop(webgpu_lightprobes::init())),
    ("webgpu_lightprobes_complex", || {
        drop(webgpu_lightprobes_complex::init())
    }),
    (
        "webgpu_compute_water",
        || drop(webgpu_compute_water::init()),
    ),
    ("webgpu_tsl_wood", || drop(webgpu_tsl_wood::init())),
    ("webgpu_custom_fog_scattering", || {
        drop(webgpu_custom_fog_scattering::init())
    }),
    ("webgpu_cubemap_dynamic", || {
        drop(webgpu_cubemap_dynamic::init())
    }),
    ("webgpu_skinning_instancing", || {
        drop(webgpu_skinning_instancing::init())
    }),
    ("webgpu_generator_building", || {
        drop(webgpu_generator_building::init())
    }),
    ("webgpu_animation_retargeting", || {
        drop(webgpu_animation_retargeting::init())
    }),
    ("webgpu_caustics", || drop(webgpu_caustics::init())),
    ("webgpu_volume_caustics", || {
        drop(webgpu_volume_caustics::init())
    }),
    ("webgpu_animation_retargeting_readyplayer", || {
        drop(webgpu_animation_retargeting_readyplayer::init())
    }),
    (
        "webgpu_geometry_loft",
        || drop(webgpu_geometry_loft::init()),
    ),
    ("webgpu_lensflares", || drop(webgpu_lensflares::init())),
    ("webgpu_lights_clustered", || {
        drop(webgpu_lights_clustered::init())
    }),
    ("webgpu_materials_retroreflection", || {
        drop(webgpu_materials_retroreflection::init())
    }),
    (
        "webgpu_materials_sss",
        || drop(webgpu_materials_sss::init()),
    ),
    ("webgpu_gaussian_splat", || {
        drop(webgpu_gaussian_splat::init())
    }),
    ("webgpu_sculpt", || drop(webgpu_sculpt::init())),
];

/// Where the committed manifests live, one `<example>.json` each.
fn manifests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("web/manifests")
}

/// One example's manifest: the paths its `init()` read, relative to the
/// three.js checkout, sorted and deduplicated.
///
/// Sorted because a manifest is a set and a diff of one should show what
/// changed rather than what moved; deduplicated because a loader may read the
/// same file twice (a glTF sharing one texture between two materials) and the
/// shell fetches each file once.
fn record(name: &str, init: fn()) -> Vec<String> {
    let three = three_rs::testing::three_js_dir();

    three_rs::io::start_recording();
    init();
    let read = three_rs::io::stop_recording();

    let mut assets = BTreeSet::new();
    for path in read {
        let relative = path.strip_prefix(&three).unwrap_or_else(|_| {
            panic!(
                "{name}: read {}, which is not under THREE_JS_DIR ({}). \n\
                 The shell fetches assets from three.js by relative path, so \n\
                 an example that reads anything else cannot run in the browser.",
                path.display(),
                three.display()
            )
        });
        // Manifest paths are URL fragments on the other side, so `/` — which
        // is also what `Path` gives on every platform this builds on.
        assets.insert(relative.to_string_lossy().replace('\\', "/"));
    }

    assets.into_iter().collect()
}

/// A JSON array of strings, one per line — the shell reads it with
/// `serde_json`, and a human reads the diff.
fn render(assets: &[String]) -> String {
    let mut out = String::from("[\n");
    for (index, asset) in assets.iter().enumerate() {
        let comma = if index + 1 == assets.len() { "" } else { "," };
        out.push_str(&format!("  {}{comma}\n", serde_json::json!(asset)));
    }
    out.push_str("]\n");
    out
}

/// With no filters retain the full CI inventory. Validate every name
/// before opening a device or rewriting any manifest.
fn select(args: impl IntoIterator<Item = String>) -> Result<(bool, BTreeSet<String>), String> {
    let mut check = false;
    let mut names = BTreeSet::new();
    for arg in args {
        if arg == "--check" {
            check = true;
        } else if GRADED.iter().any(|(name, _)| *name == arg) {
            names.insert(arg);
        } else {
            return Err(format!("unknown graded scene or option: {arg}"));
        }
    }
    Ok((check, names))
}

fn main() {
    let (check, names) = select(std::env::args().skip(1)).unwrap_or_else(|error| {
        eprintln!("web_manifests: {error}");
        std::process::exit(2)
    });
    let dir = manifests_dir();
    std::fs::create_dir_all(&dir).expect("web_manifests: cannot create web/manifests");

    let mut stale = Vec::new();

    for (name, init) in GRADED {
        if !names.is_empty() && !names.contains(*name) {
            continue;
        }
        let assets = record(name, *init);
        let rendered = render(&assets);
        let path = dir.join(format!("{name}.json"));

        let committed = std::fs::read_to_string(&path).ok();
        let fresh = committed.as_deref() == Some(rendered.as_str());

        if check {
            if !fresh {
                stale.push(name.to_string());
            }
            println!(
                "{name}: {} asset(s) — {}",
                assets.len(),
                if fresh { "up to date" } else { "STALE" }
            );
        } else {
            std::fs::write(&path, &rendered)
                .unwrap_or_else(|e| panic!("web_manifests: cannot write {}: {e}", path.display()));
            println!("{name}: {} asset(s) -> {}", assets.len(), path.display());
        }
    }

    if !stale.is_empty() {
        eprintln!(
            "\nweb_manifests: {} manifest(s) are stale: {}\n\
             Re-run `cargo run --release --example web_manifests` and commit the result.",
            stale.len(),
            stale.join(", ")
        );
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_scenes_are_validated_before_writing() {
        assert_eq!(select([]).unwrap(), (false, BTreeSet::new()));
        let scene = GRADED[0].0.to_owned();
        let args = [scene.clone(), "--check".into(), scene.clone()];
        assert_eq!(
            select(args).unwrap(),
            (true, BTreeSet::from([scene.clone()]))
        );
        assert!(select([scene, "webgpu_typo".into()]).is_err());
    }

    /// The README's "Examples graded green" table, by name — the same source
    /// of truth `examples/gallery.rs` parses, read the same way.
    fn readme_graded() -> Vec<String> {
        let readme =
            std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md"))
                .expect("web_manifests: cannot read README.md");

        let mut names = Vec::new();
        let mut in_section = false;
        for line in readme.lines() {
            if let Some(heading) = line.strip_prefix("## ") {
                in_section = heading.trim() == "Examples graded green";
                continue;
            }
            if !in_section || !line.trim_start().starts_with('|') {
                continue;
            }
            let cells: Vec<&str> = line
                .trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if (5..=6).contains(&cells.len()) && cells[0].starts_with("webgpu_") {
                names.push(cells[0].to_string());
            }
        }
        assert!(!names.is_empty(), "no graded rows parsed out of the README");
        names
    }

    /// The hand-maintained table above is the README's graded list, exactly.
    /// This is the gate that catches a rung landing a new graded example
    /// without a manifest for the browser shell.
    #[test]
    fn the_table_is_the_readme_table() {
        let listed: Vec<String> = GRADED.iter().map(|(name, _)| name.to_string()).collect();
        assert_eq!(listed, readme_graded());
    }

    /// Every graded example has a committed manifest, and nothing else does.
    /// Needs no GPU and no three.js checkout, so CI runs it; what it cannot
    /// check is a manifest's *contents*, which is `--check`'s job on a machine
    /// with both.
    #[test]
    fn every_graded_example_has_a_committed_manifest() {
        let dir = manifests_dir();
        let mut committed: Vec<String> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter_map(|name| name.strip_suffix(".json").map(str::to_string))
            .collect();
        committed.sort();

        let mut expected: Vec<String> = GRADED.iter().map(|(name, _)| name.to_string()).collect();
        expected.sort();

        assert_eq!(committed, expected);
    }

    /// A manifest is a sorted, deduplicated JSON array of relative paths, and
    /// nothing in it escapes the three.js checkout — the shell turns each
    /// entry into a URL under a pinned r186 tag.
    #[test]
    fn manifests_are_sorted_relative_paths() {
        for (name, _) in GRADED {
            let path = manifests_dir().join(format!("{name}.json"));
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let assets: Vec<String> =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: bad JSON: {e}"));

            let mut sorted = assets.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(
                assets, sorted,
                "{name}: manifest is not sorted and deduplicated"
            );

            for asset in &assets {
                assert!(
                    !asset.starts_with('/') && !asset.contains("..") && !asset.contains('\\'),
                    "{name}: {asset} is not a relative forward-slash path"
                );
            }

            // And it round-trips through the renderer, so `--check` compares
            // like with like.
            assert_eq!(
                render(&assets),
                text,
                "{name}: manifest is not in the generator's format"
            );
        }
    }
}
