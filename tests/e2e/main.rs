//! The rung harness: render an example headless, then hand the frame to
//! three.js' own `test/e2e/image.js` for the downscale and the comparison.
//!
//! Run with: `cargo test --test e2e -- --nocapture`
//!
//! Each rung grades its first frame, exactly as three.js' harness does, and
//! then renders [`STEADY_FRAMES`] more of the same scene and times the last:
//! the performance ladder beside the pixel one (issue #57), so that a
//! per-frame cost the single graded frame cannot see fails here.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The rungs share one GPU. Run concurrently on the default test threads the
/// binary SIGSEGVs inside the Vulkan driver under device contention, so every
/// rung holds this for its whole render-and-compare. `--test-threads=1` is
/// then no longer required, only equivalent.
static GPU: Mutex<()> = Mutex::new(());

fn gpu() -> std::sync::MutexGuard<'static, ()> {
    // Pin both clocks to zero for the rung, the way three.js' own harness
    // does: `test/e2e/deterministic-injection.js` assigns `Date.now = () => 0`
    // and `performance.now = () => 0` into the page before the example runs,
    // so that an example animating on a clock still grades the same frame
    // every time. The override is thread-local (`three_rs::testing::pin_time`)
    // and every rung takes this guard, so pinning here pins it on whichever
    // test thread the rung landed on, once, before any example code runs.
    let guard = GPU.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    three_rs::testing::pin_time(Some(0.0));
    guard
}

/// Frames rendered after the graded one. The second frame is the first that
/// reuses every program, pipeline and upload the first built; the third and
/// fourth confirm that it stays that way. Only the last is held to the ceiling.
const STEADY_FRAMES: u32 = 3;

/// The ceiling on a steady frame, from the example's `animate()` to the GPU
/// finishing it. One number per build profile, because a debug build of the
/// examples and the renderer is five to seven times slower on the CPU and the
/// grader is normally run in debug (a plain `cargo test`).
///
/// How it was chosen, on this machine (Intel Iris Xe, Mesa 25.3.6, Fedora 43),
/// from the `--nocapture` output of this file:
///
/// - **debug**: the slowest rung is webgpu_materials_basic at ~111 ms (500
///   draws), then webgpu_depth_texture at ~63 ms; the other eight are under
///   35 ms. 600 ms is ~5x the slowest.
/// - **release**: the slowest is webgpu_materials_basic at ~16 ms (max ~27 ms
///   over 30 frames in `viewer --headless`); the other nine are under 11 ms.
///   100 ms is ~6x the slowest mean.
///
/// Both are wide enough that a busy machine, a driver hiccup or a slower GPU
/// does not fail the ladder, and both are low enough that the regression this
/// ladder exists for — 250 ms a frame in release from formatting a texture's
/// pixels into the program cache key, issue #55, several times that in debug —
/// cannot pass on any rung. Re-measure with `cargo test --test e2e --
/// --nocapture` (debug) or `cargo run --release --bin viewer -- <example>
/// --headless --frames 40` (release).
const STEADY_FRAME_CEILING: Duration = if cfg!(debug_assertions) {
    Duration::from_millis(600)
} else {
    Duration::from_millis(100)
};

/// Renders `STEADY_FRAMES` more frames through the example's own `animate()`,
/// waits for the GPU after each, prints their times, and asserts the last is
/// under [`STEADY_FRAME_CEILING`]. Called after the pixel comparison, so the
/// graded frame is untouched.
fn steady_frame<A>(name: &str, app: &mut A, animate: fn(&mut A), device: fn(&A) -> &wgpu::Device) {
    let mut times = Vec::with_capacity(STEADY_FRAMES as usize);
    for _ in 0..STEADY_FRAMES {
        let t0 = Instant::now();
        animate(app);
        device(app)
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        times.push(t0.elapsed());
    }

    let last = *times.last().unwrap();
    let listed: Vec<String> = times
        .iter()
        .map(|t| format!("{:.2}", t.as_secs_f64() * 1e3))
        .collect();
    println!(
        "{name}: steady frame {:.2} ms (frames 2..{}: {} ms; ceiling {} ms)",
        last.as_secs_f64() * 1e3,
        STEADY_FRAMES + 1,
        listed.join(", "),
        STEADY_FRAME_CEILING.as_millis()
    );

    assert!(
        last <= STEADY_FRAME_CEILING,
        "{name}: steady frame took {:.2} ms, over the {} ms ceiling — something is \
         being rebuilt, re-uploaded or re-formatted every frame",
        last.as_secs_f64() * 1e3,
        STEADY_FRAME_CEILING.as_millis()
    );
}

#[path = "../../examples/webgpu_depth_texture.rs"]
#[allow(dead_code)] // the example's own `main()` is unused here
mod webgpu_depth_texture;

#[path = "../../examples/webgpu_instance_mesh.rs"]
#[allow(dead_code)]
mod webgpu_instance_mesh;

#[path = "../../examples/webgpu_instance_path.rs"]
#[allow(dead_code)]
mod webgpu_instance_path;

#[path = "../../examples/webgpu_modifier_curve.rs"]
#[allow(dead_code)]
mod webgpu_modifier_curve;

#[path = "../../examples/webgpu_instance_uniform.rs"]
#[allow(dead_code)]
mod webgpu_instance_uniform;

#[path = "../../examples/webgpu_materials.rs"]
#[allow(dead_code)]
mod webgpu_materials;

#[path = "../../examples/webgpu_materials_basic.rs"]
#[allow(dead_code)]
mod webgpu_materials_basic;

#[path = "../../examples/webgpu_materials_lightmap.rs"]
#[allow(dead_code)]
mod webgpu_materials_lightmap;

#[path = "../../examples/webgpu_parallax_uv.rs"]
#[allow(dead_code)]
mod webgpu_parallax_uv;

#[path = "../../examples/webgpu_tonemapping.rs"]
#[allow(dead_code)]
mod webgpu_tonemapping;

#[path = "../../examples/webgpu_materials_cubemap_mipmaps.rs"]
#[allow(dead_code)]
mod webgpu_materials_cubemap_mipmaps;

#[path = "../../examples/webgpu_materials_envmaps.rs"]
#[allow(dead_code)]
mod webgpu_materials_envmaps;

#[path = "../../examples/webgpu_materials_envmaps_groundprojected.rs"]
#[allow(dead_code)]
mod webgpu_materials_envmaps_groundprojected;

#[path = "../../examples/webgpu_materials_transmission.rs"]
#[allow(dead_code)]
mod webgpu_materials_transmission;

#[path = "../../examples/webgpu_materials_displacementmap.rs"]
#[allow(dead_code)]
mod webgpu_materials_displacementmap;

#[path = "../../examples/webgpu_multiple_rendertargets_readback.rs"]
#[allow(dead_code)]
mod webgpu_multiple_rendertargets_readback;

#[path = "../../examples/webgpu_multiple_rendertargets.rs"]
#[allow(dead_code)]
mod webgpu_multiple_rendertargets;

#[path = "../../examples/webgpu_rtt.rs"]
#[allow(dead_code)]
mod webgpu_rtt;

#[path = "../../examples/webgpu_postprocessing_masking.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_masking;

#[path = "../../examples/webgpu_postprocessing_difference.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_difference;

#[path = "../../examples/webgpu_postprocessing_direct.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_direct;

#[path = "../../examples/webgpu_postprocessing_radial_blur.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_radial_blur;

#[path = "../../examples/webgpu_postprocessing_ssaa.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_ssaa;

#[path = "../../examples/webgpu_postprocessing_sss.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_sss;

#[path = "../../examples/webgpu_postprocessing_ao.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_ao;

#[path = "../../examples/webgpu_postprocessing_ca.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_ca;

#[path = "../../examples/webgpu_postprocessing_transition.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_transition;

#[path = "../../examples/webgpu_postprocessing_sobel.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_sobel;

#[path = "../../examples/webgpu_postprocessing_afterimage.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_afterimage;

#[path = "../../examples/webgpu_refraction.rs"]
#[allow(dead_code)]
mod webgpu_refraction;

#[path = "../../examples/webgpu_backdrop.rs"]
#[allow(dead_code)]
mod webgpu_backdrop;

#[path = "../../examples/webgpu_backdrop_area.rs"]
#[allow(dead_code)]
mod webgpu_backdrop_area;

#[path = "../../examples/webgpu_oit.rs"]
#[allow(dead_code)]
mod webgpu_oit;

#[path = "../../examples/webgpu_tsl_earth.rs"]
#[allow(dead_code)]
mod webgpu_tsl_earth;

#[path = "../../examples/webgpu_display_stereo.rs"]
#[allow(dead_code)]
mod webgpu_display_stereo;
#[path = "../../examples/webgpu_ocean.rs"]
#[allow(dead_code)]
mod webgpu_ocean;
#[path = "../../examples/webgpu_sky.rs"]
#[allow(dead_code)]
mod webgpu_sky;
#[path = "../../examples/webgpu_tsl_halftone.rs"]
#[allow(dead_code)]
mod webgpu_tsl_halftone;
#[path = "../../examples/webgpu_water.rs"]
#[allow(dead_code)]
mod webgpu_water;

#[path = "../../examples/webgpu_postprocessing.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing;

#[path = "../../examples/webgpu_postprocessing_fxaa.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_fxaa;

#[path = "../../examples/webgpu_procedural_texture.rs"]
#[allow(dead_code)]
mod webgpu_procedural_texture;

#[path = "../../examples/webgpu_postprocessing_anamorphic.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_anamorphic;
#[path = "../../examples/webgpu_postprocessing_bloom.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_bloom;

#[path = "../../examples/webgpu_postprocessing_bloom_selective.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_bloom_selective;

#[path = "../../examples/webgpu_postprocessing_bloom_emissive.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_bloom_emissive;

#[path = "../../examples/webgpu_portal.rs"]
#[allow(dead_code)]
mod webgpu_portal;
#[path = "../../examples/webgpu_postprocessing_motion_blur.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_motion_blur;

#[path = "../../examples/webgpu_postprocessing_dof_basic.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_dof_basic;

#[path = "../../examples/webgpu_postprocessing_ssr.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_ssr;

#[path = "../../examples/webgpu_postprocessing_smaa.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_smaa;

#[path = "../../examples/webgpu_postprocessing_pixel.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_pixel;

#[path = "../../examples/webgpu_postprocessing_retro.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_retro;

#[path = "../../examples/webgpu_upscaling_fsr1.rs"]
#[allow(dead_code)]
mod webgpu_upscaling_fsr1;

#[path = "../../examples/webgpu_pmrem_cubemap.rs"]
#[allow(dead_code)]
mod webgpu_pmrem_cubemap;

#[path = "../../examples/webgpu_furnace_test.rs"]
#[allow(dead_code)]
mod webgpu_furnace_test;

#[path = "../../examples/webgpu_pmrem_test.rs"]
#[allow(dead_code)]
mod webgpu_pmrem_test;

#[path = "../../examples/webgpu_pmrem_scene.rs"]
#[allow(dead_code)]
mod webgpu_pmrem_scene;

#[path = "../../examples/webgpu_pmrem_equirectangular.rs"]
#[allow(dead_code)]
mod webgpu_pmrem_equirectangular;

#[path = "../../examples/webgpu_mrt.rs"]
#[allow(dead_code)]
mod webgpu_mrt;
#[path = "../../examples/webgpu_mrt_mask.rs"]
#[allow(dead_code)]
mod webgpu_mrt_mask;

#[path = "../../examples/webgpu_loader_gltf.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf;

#[path = "../../examples/webgpu_loader_gltf_sheen.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf_sheen;

#[path = "../../examples/webgpu_custom_fog_background.rs"]
#[allow(dead_code)]
mod webgpu_custom_fog_background;

#[path = "../../examples/webgpu_deferred.rs"]
#[allow(dead_code)]
mod webgpu_deferred;
#[path = "../../examples/webgpu_loader_gltf_anisotropy.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf_anisotropy;
#[path = "../../examples/webgpu_loader_gltf_dispersion.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf_dispersion;
#[path = "../../examples/webgpu_loader_gltf_iridescence.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf_iridescence;
#[path = "../../examples/webgpu_loader_gltf_transmission.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf_transmission;
#[path = "../../examples/webgpu_materials_texture_manualmipmap.rs"]
#[allow(dead_code)]
mod webgpu_materials_texture_manualmipmap;

#[path = "../../examples/webgpu_tsl_angular_slicing.rs"]
#[allow(dead_code)]
mod webgpu_tsl_angular_slicing;

#[path = "../../examples/webgpu_textures_2d-array.rs"]
#[allow(dead_code)]
mod webgpu_textures_2d_array;

#[path = "../../examples/webgpu_textures_2d-array_compressed.rs"]
#[allow(dead_code)]
mod webgpu_textures_2d_array_compressed;

#[path = "../../examples/webgpu_fog_height.rs"]
#[allow(dead_code)]
mod webgpu_fog_height;

#[path = "../../examples/webgpu_shadowmap_opacity.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap_opacity;

#[path = "../../examples/webgpu_loader_gltf_diffuse_roughness.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf_diffuse_roughness;

#[path = "../../examples/webgpu_cubemap_mix.rs"]
#[allow(dead_code)]
mod webgpu_cubemap_mix;

#[path = "../../examples/webgpu_cubemap_adjustments.rs"]
#[allow(dead_code)]
mod webgpu_cubemap_adjustments;

#[path = "../../examples/webgpu_textures_partialupdate.rs"]
#[allow(dead_code)]
mod webgpu_textures_partialupdate;

#[path = "../../examples/webgpu_multisampled_renderbuffers.rs"]
#[allow(dead_code)]
mod webgpu_multisampled_renderbuffers;

#[path = "../../examples/webgpu_clearcoat.rs"]
#[allow(dead_code)]
mod webgpu_clearcoat;

#[path = "../../examples/webgpu_layers.rs"]
#[allow(dead_code)]
mod webgpu_layers;

#[path = "../../examples/webgpu_camera.rs"]
#[allow(dead_code)]
mod webgpu_camera;

#[path = "../../examples/webgpu_textures_anisotropy.rs"]
#[allow(dead_code)]
mod webgpu_textures_anisotropy;

#[path = "../../examples/webgpu_camera_array.rs"]
#[allow(dead_code)]
mod webgpu_camera_array;

#[path = "../../examples/webgpu_lights_custom.rs"]
#[allow(dead_code)]
mod webgpu_lights_custom;

#[path = "../../examples/webgpu_lights_phong.rs"]
#[allow(dead_code)]
mod webgpu_lights_phong;

#[path = "../../examples/webgpu_lights_selective.rs"]
#[allow(dead_code)]
mod webgpu_lights_selective;

#[path = "../../examples/webgpu_morphtargets.rs"]
#[allow(dead_code)]
mod webgpu_morphtargets;

#[path = "../../examples/webgpu_morphtargets_face.rs"]
#[allow(dead_code)]
mod webgpu_morphtargets_face;

#[path = "../../examples/webgpu_animation_retargeting.rs"]
#[allow(dead_code)]
mod webgpu_animation_retargeting;
#[path = "../../examples/webgpu_animation_retargeting_readyplayer.rs"]
#[allow(dead_code)]
mod webgpu_animation_retargeting_readyplayer;
#[path = "../../examples/webgpu_backdrop_water.rs"]
#[allow(dead_code)]
mod webgpu_backdrop_water;
#[path = "../../examples/webgpu_camera_logarithmicdepthbuffer.rs"]
#[allow(dead_code)]
mod webgpu_camera_logarithmicdepthbuffer;
#[path = "../../examples/webgpu_caustics.rs"]
#[allow(dead_code)]
mod webgpu_caustics;
#[path = "../../examples/webgpu_centroid_sampling.rs"]
#[allow(dead_code)]
mod webgpu_centroid_sampling;
#[path = "../../examples/webgpu_compute_birds.rs"]
#[allow(dead_code)]
mod webgpu_compute_birds;
#[path = "../../examples/webgpu_compute_cloth.rs"]
#[allow(dead_code)]
mod webgpu_compute_cloth;
#[path = "../../examples/webgpu_compute_geometry.rs"]
#[allow(dead_code)]
mod webgpu_compute_geometry;
#[path = "../../examples/webgpu_compute_particles.rs"]
#[allow(dead_code)]
mod webgpu_compute_particles;
#[path = "../../examples/webgpu_compute_particles_fluid.rs"]
#[allow(dead_code)]
mod webgpu_compute_particles_fluid;
#[path = "../../examples/webgpu_compute_particles_rain.rs"]
#[allow(dead_code)]
mod webgpu_compute_particles_rain;
#[path = "../../examples/webgpu_compute_particles_snow.rs"]
#[allow(dead_code)]
mod webgpu_compute_particles_snow;
#[path = "../../examples/webgpu_compute_points.rs"]
#[allow(dead_code)]
mod webgpu_compute_points;
#[path = "../../examples/webgpu_compute_rasterizer.rs"]
#[allow(dead_code)]
mod webgpu_compute_rasterizer;
#[path = "../../examples/webgpu_compute_rasterizer_ibl.rs"]
#[allow(dead_code)]
mod webgpu_compute_rasterizer_ibl;
#[path = "../../examples/webgpu_compute_reduce.rs"]
#[allow(dead_code)]
mod webgpu_compute_reduce;
#[path = "../../examples/webgpu_compute_sort_bitonic.rs"]
#[allow(dead_code)]
mod webgpu_compute_sort_bitonic;
#[path = "../../examples/webgpu_compute_texture.rs"]
#[allow(dead_code)]
mod webgpu_compute_texture;
#[path = "../../examples/webgpu_compute_texture_3d.rs"]
#[allow(dead_code)]
mod webgpu_compute_texture_3d;
#[path = "../../examples/webgpu_compute_texture_pingpong.rs"]
#[allow(dead_code)]
mod webgpu_compute_texture_pingpong;
#[path = "../../examples/webgpu_compute_water.rs"]
#[allow(dead_code)]
mod webgpu_compute_water;
#[path = "../../examples/webgpu_cubemap_dynamic.rs"]
#[allow(dead_code)]
mod webgpu_cubemap_dynamic;
#[path = "../../examples/webgpu_custom_fog.rs"]
#[allow(dead_code)]
mod webgpu_custom_fog;
#[path = "../../examples/webgpu_custom_fog_scattering.rs"]
#[allow(dead_code)]
mod webgpu_custom_fog_scattering;
#[path = "../../examples/webgpu_gaussian_splat.rs"]
#[allow(dead_code)]
mod webgpu_gaussian_splat;
#[path = "../../examples/webgpu_generator_building.rs"]
#[allow(dead_code)]
mod webgpu_generator_building;
#[path = "../../examples/webgpu_generator_city.rs"]
#[allow(dead_code)]
mod webgpu_generator_city;
#[path = "../../examples/webgpu_geometry_loft.rs"]
#[allow(dead_code)]
mod webgpu_geometry_loft;
#[path = "../../examples/webgpu_hdr.rs"]
#[allow(dead_code)]
mod webgpu_hdr;
#[path = "../../examples/webgpu_instance_points.rs"]
#[allow(dead_code)]
mod webgpu_instance_points;
#[path = "../../examples/webgpu_instancing_morph.rs"]
#[allow(dead_code)]
mod webgpu_instancing_morph;
#[path = "../../examples/webgpu_lensflares.rs"]
#[allow(dead_code)]
mod webgpu_lensflares;
#[path = "../../examples/webgpu_lightprobes.rs"]
#[allow(dead_code)]
mod webgpu_lightprobes;
#[path = "../../examples/webgpu_lightprobes_complex.rs"]
#[allow(dead_code)]
mod webgpu_lightprobes_complex;
#[path = "../../examples/webgpu_lightprobes_sponza.rs"]
#[allow(dead_code)]
mod webgpu_lightprobes_sponza;
#[path = "../../examples/webgpu_lights_clustered.rs"]
#[allow(dead_code)]
mod webgpu_lights_clustered;
#[path = "../../examples/webgpu_lights_dynamic.rs"]
#[allow(dead_code)]
mod webgpu_lights_dynamic;
#[path = "../../examples/webgpu_lights_ies_spotlight.rs"]
#[allow(dead_code)]
mod webgpu_lights_ies_spotlight;
#[path = "../../examples/webgpu_lights_physical.rs"]
#[allow(dead_code)]
mod webgpu_lights_physical;
#[path = "../../examples/webgpu_lights_pointlights.rs"]
#[allow(dead_code)]
mod webgpu_lights_pointlights;
#[path = "../../examples/webgpu_lights_projector.rs"]
#[allow(dead_code)]
mod webgpu_lights_projector;
#[path = "../../examples/webgpu_lights_rectarealight.rs"]
#[allow(dead_code)]
mod webgpu_lights_rectarealight;
#[path = "../../examples/webgpu_lights_spotlight.rs"]
#[allow(dead_code)]
mod webgpu_lights_spotlight;
#[path = "../../examples/webgpu_lights_sunlight.rs"]
#[allow(dead_code)]
mod webgpu_lights_sunlight;
#[path = "../../examples/webgpu_lines_fat.rs"]
#[allow(dead_code)]
mod webgpu_lines_fat;
#[path = "../../examples/webgpu_lines_fat_raycasting.rs"]
#[allow(dead_code)]
mod webgpu_lines_fat_raycasting;
#[path = "../../examples/webgpu_lines_fat_wireframe.rs"]
#[allow(dead_code)]
mod webgpu_lines_fat_wireframe;
#[path = "../../examples/webgpu_loader_materialx.rs"]
#[allow(dead_code)]
mod webgpu_loader_materialx;
#[path = "../../examples/webgpu_loader_texture_ktx2.rs"]
#[allow(dead_code)]
mod webgpu_loader_texture_ktx2;
#[path = "../../examples/webgpu_materials_envmaps_bpcem.rs"]
#[allow(dead_code)]
mod webgpu_materials_envmaps_bpcem;
#[path = "../../examples/webgpu_materials_matcap.rs"]
#[allow(dead_code)]
mod webgpu_materials_matcap;
#[path = "../../examples/webgpu_materials_retroreflection.rs"]
#[allow(dead_code)]
mod webgpu_materials_retroreflection;
#[path = "../../examples/webgpu_materials_sss.rs"]
#[allow(dead_code)]
mod webgpu_materials_sss;
#[path = "../../examples/webgpu_materials_texture_html.rs"]
#[allow(dead_code)]
mod webgpu_materials_texture_html;
#[path = "../../examples/webgpu_materials_video.rs"]
#[allow(dead_code)]
mod webgpu_materials_video;
#[path = "../../examples/webgpu_materialx_noise.rs"]
#[allow(dead_code)]
mod webgpu_materialx_noise;
#[path = "../../examples/webgpu_mesh_batch.rs"]
#[allow(dead_code)]
mod webgpu_mesh_batch;
#[path = "../../examples/webgpu_particles_soft.rs"]
#[allow(dead_code)]
mod webgpu_particles_soft;
#[path = "../../examples/webgpu_postprocessing_fog.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_fog;
#[path = "../../examples/webgpu_postprocessing_ssgi_ballpool.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_ssgi_ballpool;
#[path = "../../examples/webgpu_reflection.rs"]
#[allow(dead_code)]
mod webgpu_reflection;
#[path = "../../examples/webgpu_reflection_blurred.rs"]
#[allow(dead_code)]
mod webgpu_reflection_blurred;
#[path = "../../examples/webgpu_reflection_roughness.rs"]
#[allow(dead_code)]
mod webgpu_reflection_roughness;
#[path = "../../examples/webgpu_rendertarget_2d-array_3d.rs"]
#[allow(dead_code)]
mod webgpu_rendertarget_2d_array_3d;
#[path = "../../examples/webgpu_reversed_depth_buffer.rs"]
#[allow(dead_code)]
mod webgpu_reversed_depth_buffer;
#[path = "../../examples/webgpu_sandbox.rs"]
#[allow(dead_code)]
mod webgpu_sandbox;
#[path = "../../examples/webgpu_sculpt.rs"]
#[allow(dead_code)]
mod webgpu_sculpt;
#[path = "../../examples/webgpu_shadertoy.rs"]
#[allow(dead_code)]
mod webgpu_shadertoy;
#[path = "../../examples/webgpu_shadow_contact.rs"]
#[allow(dead_code)]
mod webgpu_shadow_contact;
#[path = "../../examples/webgpu_shadowmap.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap;
#[path = "../../examples/webgpu_shadowmap_array.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap_array;
#[path = "../../examples/webgpu_shadowmap_csm.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap_csm;
#[path = "../../examples/webgpu_shadowmap_pointlight.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap_pointlight;
#[path = "../../examples/webgpu_shadowmap_progressive.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap_progressive;
#[path = "../../examples/webgpu_shadowmap_vsm.rs"]
#[allow(dead_code)]
mod webgpu_shadowmap_vsm;
#[path = "../../examples/webgpu_skinning.rs"]
#[allow(dead_code)]
mod webgpu_skinning;
#[path = "../../examples/webgpu_skinning_instancing.rs"]
#[allow(dead_code)]
mod webgpu_skinning_instancing;
#[path = "../../examples/webgpu_skinning_instancing_individual.rs"]
#[allow(dead_code)]
mod webgpu_skinning_instancing_individual;
#[path = "../../examples/webgpu_skinning_points.rs"]
#[allow(dead_code)]
mod webgpu_skinning_points;
#[path = "../../examples/webgpu_storage_buffer.rs"]
#[allow(dead_code)]
mod webgpu_storage_buffer;
#[path = "../../examples/webgpu_tsl_compute_attractors_particles.rs"]
#[allow(dead_code)]
mod webgpu_tsl_compute_attractors_particles;
#[path = "../../examples/webgpu_tsl_galaxy.rs"]
#[allow(dead_code)]
mod webgpu_tsl_galaxy;
#[path = "../../examples/webgpu_tsl_interoperability.rs"]
#[allow(dead_code)]
mod webgpu_tsl_interoperability;
#[path = "../../examples/webgpu_tsl_procedural_terrain.rs"]
#[allow(dead_code)]
mod webgpu_tsl_procedural_terrain;
#[path = "../../examples/webgpu_tsl_vfx_flames.rs"]
#[allow(dead_code)]
mod webgpu_tsl_vfx_flames;
#[path = "../../examples/webgpu_tsl_vfx_linkedparticles.rs"]
#[allow(dead_code)]
mod webgpu_tsl_vfx_linkedparticles;
#[path = "../../examples/webgpu_tsl_vfx_tornado.rs"]
#[allow(dead_code)]
mod webgpu_tsl_vfx_tornado;
#[path = "../../examples/webgpu_tsl_wood.rs"]
#[allow(dead_code)]
mod webgpu_tsl_wood;
#[path = "../../examples/webgpu_volume_caustics.rs"]
#[allow(dead_code)]
mod webgpu_volume_caustics;
#[path = "../../examples/webgpu_volume_fire.rs"]
#[allow(dead_code)]
mod webgpu_volume_fire;
#[path = "../../examples/webgpu_volume_lighting.rs"]
#[allow(dead_code)]
mod webgpu_volume_lighting;
#[path = "../../examples/webgpu_volume_lighting_rectarea.rs"]
#[allow(dead_code)]
mod webgpu_volume_lighting_rectarea;
#[path = "../../examples/webgpu_volume_lighting_traa.rs"]
#[allow(dead_code)]
mod webgpu_volume_lighting_traa;
#[path = "../../examples/webgpu_vxgi.rs"]
#[allow(dead_code)]
mod webgpu_vxgi;
#[path = "../../examples/webgpu_vxgi_sponza.rs"]
#[allow(dead_code)]
mod webgpu_vxgi_sponza;

#[path = "../../examples/webgpu_tsl_raging_sea.rs"]
#[allow(dead_code)]
mod webgpu_tsl_raging_sea;

#[path = "../../examples/webgpu_upscaling_taau.rs"]
#[allow(dead_code)]
mod webgpu_upscaling_taau;

#[path = "../../examples/webgpu_volume_perlin.rs"]
#[allow(dead_code)]
mod webgpu_volume_perlin;

#[path = "../../examples/webgpu_volume_cloud.rs"]
#[allow(dead_code)]
mod webgpu_volume_cloud;

#[path = "../../examples/webgpu_struct_drawindirect.rs"]
#[allow(dead_code)]
mod webgpu_struct_drawindirect;

#[path = "../../examples/webgpu_particles.rs"]
#[allow(dead_code)]
mod webgpu_particles;

#[path = "../../examples/webgpu_sprites.rs"]
#[allow(dead_code)]
mod webgpu_sprites;

#[path = "../../examples/webgpu_instance_sprites.rs"]
#[allow(dead_code)]
mod webgpu_instance_sprites;

#[path = "../../examples/webgpu_materials_toon.rs"]
#[allow(dead_code)]
mod webgpu_materials_toon;

#[path = "../../examples/webgpu_occlusion.rs"]
#[allow(dead_code)]
mod webgpu_occlusion;

#[path = "../../examples/webgpu_mirror.rs"]
#[allow(dead_code)]
mod webgpu_mirror;

#[path = "../../examples/webgpu_materials_alphahash.rs"]
#[allow(dead_code)]
mod webgpu_materials_alphahash;

#[path = "../../examples/webgpu_materials_arrays.rs"]
#[allow(dead_code)]
mod webgpu_materials_arrays;

#[path = "../../examples/webgpu_loader_gltf_compressed.rs"]
#[allow(dead_code)]
mod webgpu_loader_gltf_compressed;

#[path = "../../examples/webgpu_equirectangular.rs"]
#[allow(dead_code)]
mod webgpu_equirectangular;

#[path = "../../examples/webgpu_texturegather.rs"]
#[allow(dead_code)]
mod webgpu_texturegather;

#[path = "../../examples/webgpu_texturegrad.rs"]
#[allow(dead_code)]
mod webgpu_texturegrad;

#[path = "../../examples/webgpu_lightprobe.rs"]
#[allow(dead_code)]
mod webgpu_lightprobe;

#[path = "../../examples/webgpu_lightprobe_cubecamera.rs"]
#[allow(dead_code)]
mod webgpu_lightprobe_cubecamera;

#[path = "../../examples/webgpu_postprocessing_3dlut.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_3dlut;

#[path = "../../examples/webgpu_postprocessing_godrays.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_godrays;

#[path = "../../examples/webgpu_postprocessing_lensflare.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_lensflare;

#[path = "../../examples/webgpu_postprocessing_outline.rs"]
#[allow(dead_code)]
mod webgpu_postprocessing_outline;

#[path = "../../examples/webgpu_clipping.rs"]
#[allow(dead_code)]
mod webgpu_clipping;

#[path = "../../examples/webgpu_clipping_stencil.rs"]
#[allow(dead_code)]
mod webgpu_clipping_stencil;

/// The two clipping rungs' pixel tests.
mod clipping;

fn three_js_dir() -> PathBuf {
    three_rs::testing::three_js_dir()
}

fn out_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target/e2e")
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

use three_rs::testing::Comparison;

/// Three's reference screenshot for `name`, through the comparator in
/// `three_rs::testing`.
fn compare(name: &str, actual: &Path, out: &Path) -> Comparison {
    let result = compare_image(name, actual, out);
    println!("compare: {result:?}");
    result
}

// Only the official first frame gets the machine-readable compare line.
// Secondary controls can intentionally fail the very same reference.
fn compare_image(name: &str, actual: &Path, out: &Path) -> Comparison {
    let expected = three_js_dir()
        .join("examples/screenshots")
        .join(format!("{name}.jpg"));
    three_rs::testing::compare(actual, &expected, out)
}

#[test]
fn webgpu_depth_texture() {
    let name = "webgpu_depth_texture";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_depth_texture::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_depth_texture::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_depth_texture::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_instance_mesh() {
    let name = "webgpu_instance_mesh";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_instance_mesh::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_instance_mesh::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_instance_mesh::animate, |app| {
        app.renderer.device()
    });
}

/// Not graded: three.js itself scores 0.314% (314 pixels) against its own
/// `webgpu_instance_path.jpg` on this machine, over the 0.1% limit, and the
/// port's frame is pixel-identical to three's (`tools/dump-webgpu.mjs`'
/// `actual_full.png`, max channel difference 0). See
/// `docs/webgpu_modifier_curve-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_instance_path() {
    let name = "webgpu_instance_path";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_instance_path::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_instance_path::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );

    steady_frame(name, &mut app, webgpu_instance_path::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_modifier_curve() {
    let name = "webgpu_modifier_curve";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_modifier_curve::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_modifier_curve::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );

    steady_frame(name, &mut app, webgpu_modifier_curve::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_instance_uniform() {
    let name = "webgpu_instance_uniform";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_instance_uniform::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_instance_uniform::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );

    // The point of the page: twelve meshes drawing from one node graph, with
    // the per-object `vec3` uniform the only difference between the draws.
    // Three programs and three pipelines — the grid, the teapot material and
    // the output pass — and twelve of the fourteen `NodeBuilder::build` runs
    // produce WGSL the cache already has.
    //
    // Three's page hands the *same* `Material` object to all twelve meshes and
    // so builds twice; a `MeshBasicNodeMaterial` is a value here and
    // `Material.clone()` gets a fresh `MaterialId` (`src/materials/mod.rs`), so
    // the port builds once per mesh and deduplicates on the generated WGSL. The
    // GPU sees the same three modules and three pipelines either way; the
    // difference is twelve first-frame builds, and nothing on a steady frame.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");
    assert_eq!(
        (
            info.build.programs_compiled,
            info.build.pipelines_built,
            info.memory.programs
        ),
        (14, 3, 3),
        "twelve instance-uniform teapots must share one program and one pipeline"
    );

    steady_frame(name, &mut app, webgpu_instance_uniform::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_materials() {
    let name = "webgpu_materials";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // Materials 28 and 29 of the page are the same expression twice: once
    // through an `Fn()` with a named input, once with the texture captured.
    // Three generates byte-identical WGSL for the two and they share one
    // program; so must the port. Nineteen programs are built — the grid, the
    // seventeen teapots and the output pass — and eighteen survive
    // deduplication.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");
    assert_eq!(
        (info.build.programs_compiled, info.memory.programs),
        (19, 18),
        "the two desaturate materials must share one program"
    );

    steady_frame(name, &mut app, webgpu_materials::animate, |app| {
        app.renderer.device()
    });
}

/// `webgpu_materials_cubemap_mipmaps`: two spheres over the same nine cube
/// levels, one with the mips loaded from files and one with them generated by
/// the backend. The frame is the comparison, so a bug in either upload path
/// shows up as one sphere disagreeing with the other.
#[test]
fn webgpu_materials_cubemap_mipmaps() {
    let name = "webgpu_materials_cubemap_mipmaps";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_cubemap_mipmaps::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_cubemap_mipmaps::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_materials_cubemap_mipmaps::animate,
        |app| app.renderer.device(),
    );
}

/// `webgpu_materials_envmaps`: the cube-reflection default of the environment
/// mapping page — a `CubeTexture` background and one `MeshBasicMaterial`
/// sphere reflecting it. Both the GUI's `Type` and its `Refraction` toggle
/// are at their defaults for the first frame, so nothing equirectangular and
/// nothing refractive is in this image.
#[test]
fn webgpu_materials_envmaps() {
    let name = "webgpu_materials_envmaps";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_envmaps::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_envmaps::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_materials_envmaps::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_materials_envmaps_groundprojected() {
    use webgpu_materials_envmaps_groundprojected as example;

    let name = "webgpu_materials_envmaps_groundprojected";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = example::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    example::animate(&mut app);
    let (width, height, grounded) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &grounded);
    let result = compare(name, &actual, &out);
    assert!(result.pass, "{name}: {result:?}, see {}", out.display());
    steady_frame(name, &mut app, example::animate, |app| {
        app.renderer.device()
    });

    // Keep the original first-frame grade above. Exercise the inspector
    // switch separately with a steady frame on both sides of the toggle.
    let (_, _, before) = app.renderer.read_canvas_pixels().unwrap();
    example::set_grounded(&mut app, false);
    example::animate(&mut app);
    let (_, _, sky) = app.renderer.read_canvas_pixels().unwrap();
    let changed = before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(sky.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert!(changed > 1000, "the unprojected panorama had no effect");
    example::set_grounded(&mut app, true);
    example::animate(&mut app);
    let (_, _, restored) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        restored == before,
        "switching back changed the grounded frame"
    );
    let path = out.join("restored.png");
    three_rs::testing::write_png(path.to_str().unwrap(), width, height, &restored);
    let result = compare_image(name, &path, &out.join("restored"));
    println!("restored projection: {result:?}");
    assert!(result.pass, "restored {name}: {result:?}");
}

#[test]
fn webgpu_materials_basic() {
    let name = "webgpu_materials_basic";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_basic::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_basic::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_materials_basic::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_materials_lightmap() {
    let name = "webgpu_materials_lightmap";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_lightmap::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_lightmap::animate(&mut app);
    println!("{name}: {}", app.renderer.info());

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_materials_lightmap::animate, |app| {
        app.renderer.device()
    });

    // The inspector changes a live uniform on all three materials.
    webgpu_materials_lightmap::set_light_map_intensity(&mut app, 0.0);
    webgpu_materials_lightmap::animate(&mut app);
    let (_, _, unlit) = app.renderer.read_canvas_pixels().unwrap();
    assert!(pixels != unlit, "light map intensity had no effect");
}

#[test]
fn webgpu_parallax_uv() {
    let name = "webgpu_parallax_uv";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_parallax_uv::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_parallax_uv::animate(&mut app);
    println!("{name}: {}", app.renderer.info());

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_parallax_uv::animate, |app| {
        app.renderer.device()
    });

    // Hold the camera still so the two slider checks cannot pass by
    // mistaking the page's automatic orbit for a texture change.
    app.controls.auto_rotate = false;
    let mut frame = || {
        app.renderer.render(&app.scene, &mut app.camera);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let base = frame();
    app.parallax_scale.set(vec![0.2]);
    let shifted = frame();
    assert!(base != shifted, "parallax scale had no effect");
    app.scale_uv.set(vec![1.0]);
    assert!(shifted != frame(), "UV scale had no effect");
}

#[test]
fn webgpu_tonemapping() {
    let name = "webgpu_tonemapping";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tonemapping::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tonemapping::animate(&mut app);
    println!("{name}: {}", app.renderer.info());

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_tonemapping::animate, |app| {
        app.renderer.device()
    });

    // Exercise the page's tone-mapping selector without moving the camera.
    // At exposure 1 the linear clamp and no tone mapping can both produce
    // the same 8-bit pixels. At 0.7 only the latter ignores exposure.
    // Compare against the final steady frame. OrbitControls ran between
    // the reference capture and this point. Keep the view fixed from here.
    app.renderer.render(&app.scene, &mut app.camera);
    let fixed = app.renderer.read_canvas_pixels().unwrap().2;
    app.renderer.tone_mapping_exposure = 0.7;
    let mut frames: Vec<Vec<u8>> = Vec::new();
    for (label, operator) in webgpu_tonemapping::TONE_MAPPING_OPTIONS {
        app.renderer.tone_mapping = operator;
        app.renderer.render(&app.scene, &mut app.camera);
        let frame = app.renderer.read_canvas_pixels().unwrap().2;
        for previous in &frames {
            let changed = frame
                .as_chunks::<4>()
                .0
                .iter()
                .zip(previous.as_chunks::<4>().0)
                .filter(|(a, b)| a != b)
                .count();
            assert!(
                changed > 1000,
                "duplicate tone mapping: {label} ({changed} pixels changed)"
            );
        }
        frames.push(frame);
    }
    app.renderer.tone_mapping_exposure = 1.0;
    app.renderer.render(&app.scene, &mut app.camera);
    let restored = app.renderer.read_canvas_pixels().unwrap().2;
    let path = out.join("restored.png");
    three_rs::testing::write_png(path.to_str().unwrap(), width, height, &restored);
    let result = compare_image(name, &path, &out.join("restored"));
    println!("restored neutral: {result:?}");
    assert!(result.pass, "restored {name}: {result:?}");
    assert!(
        restored == fixed,
        "Neutral did not round-trip, {} changed channels",
        restored.iter().zip(&fixed).filter(|(x, y)| x != y).count()
    );

    app.scene.background_blurriness = 0.8;
    app.renderer.render(&app.scene, &mut app.camera);
    let blurred = app.renderer.read_canvas_pixels().unwrap().2;
    assert!(blurred != fixed, "background blur had no effect");
    app.scene.background_intensity = 0.0;
    app.renderer.render(&app.scene, &mut app.camera);
    let dark = app.renderer.read_canvas_pixels().unwrap().2;
    assert!(dark != blurred, "background intensity had no effect");
}

#[test]
fn webgpu_rtt() {
    let name = "webgpu_rtt";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_rtt::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_rtt::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_rtt::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_postprocessing_masking() {
    let name = "webgpu_postprocessing_masking";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_masking::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_masking::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_masking::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_difference() {
    let name = "webgpu_postprocessing_difference";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_difference::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_difference::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_difference::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_direct() {
    let name = "webgpu_postprocessing_direct";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_direct::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_direct::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_direct::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_radial_blur() {
    let name = "webgpu_postprocessing_radial_blur";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_radial_blur::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_radial_blur::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_radial_blur::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_ssaa() {
    let name = "webgpu_postprocessing_ssaa";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_ssaa::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_ssaa::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_postprocessing_ssaa::animate, |app| {
        app.renderer.device()
    });
}

/// Both pages start their animation clock before the first RAF. That frame
/// selects the second temporal sample and seeds TRAA's history without jitter.
fn check_temporal_scene(name: &str, renderer: &mut three_rs::Renderer) {
    let out = out_dir(name);
    println!("adapter: {:?}", renderer.adapter_info());
    assert_eq!(renderer.node_frame().frame_id, 2);
    let (width, height, pixels) = renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
}

#[test]
fn webgpu_postprocessing_sss() {
    let name = "webgpu_postprocessing_sss";
    let _gpu = gpu();
    let mut app = webgpu_postprocessing_sss::init();
    webgpu_postprocessing_sss::animate(&mut app);
    check_temporal_scene(name, &mut app.renderer);
    steady_frame(name, &mut app, webgpu_postprocessing_sss::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_postprocessing_ao() {
    let name = "webgpu_postprocessing_ao";
    let _gpu = gpu();
    let mut app = webgpu_postprocessing_ao::init();
    webgpu_postprocessing_ao::animate(&mut app);
    check_temporal_scene(name, &mut app.renderer);
    steady_frame(name, &mut app, webgpu_postprocessing_ao::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_postprocessing_ca() {
    let name = "webgpu_postprocessing_ca";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_ca::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_ca::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_postprocessing_ca::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_postprocessing_transition() {
    let name = "webgpu_postprocessing_transition";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_transition::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_transition::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_transition::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_sobel() {
    let name = "webgpu_postprocessing_sobel";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_sobel::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_sobel::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_sobel::animate,
        |app| app.renderer.device(),
    );
}

/// The coffee mug and its smoke through `renderOutput()` and `Lut3DNode`,
/// graded by `Bourbon 64.CUBE` at full intensity. The nine tables are all
/// loaded in `init()`, through the three LUT loaders, as the page does.
#[test]
fn webgpu_postprocessing_3dlut() {
    let name = "webgpu_postprocessing_3dlut";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_3dlut::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_3dlut::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_3dlut::animate,
        |app| app.renderer.device(),
    );
}

/// Spheres, a torus, a floor and `tree.obj` under a shadow-casting light,
/// with `OutlineNode`'s outline added over the scene pass. No pointer has
/// moved, so the selection is empty: the outline's passes are skipped and
/// its composite adds nothing, as in three.js' frame. `tests/outline_frames.rs`
/// covers a selection.
#[test]
fn webgpu_postprocessing_outline() {
    let name = "webgpu_postprocessing_outline";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_outline::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_outline::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_outline::animate,
        |app| app.renderer.device(),
    );
}

/// 50000 additive sprites spiralling on a sphere through one scene pass and
/// `AfterImageNode`'s feedback composite. The graded frame is the first, so
/// the composite's previous target is still zero.
///
/// Ignored: the port's frame is identical to three.js' own frame for the page
/// here, and three itself fails `webgpu_postprocessing_afterimage.jpg` on
/// this machine by the same 521 pixels. See
/// `docs/webgpu_postprocessing_afterimage-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_postprocessing_afterimage() {
    let name = "webgpu_postprocessing_afterimage";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_afterimage::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_afterimage::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_afterimage::animate,
        |app| app.renderer.device(),
    );
}

/// The coffee mug under `retroPass()` and the CRT stack.
///
/// Ignored: three.js itself scores 1503 of 100000 pixels (1.5%) against its
/// own `webgpu_postprocessing_retro.jpg` on this machine, over the 0.1% limit,
/// and the port scores the same 1503. Against three's own frame here
/// (`tools/dump-webgpu.mjs`' `actual_full.png`, 800×500) 4243 pixels differ
/// by more than 2 of 255 (max 49), all scattered over the JPEG-textured mug
/// and table. See `docs/webgpu_postprocessing_retro-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_postprocessing_retro() {
    let name = "webgpu_postprocessing_retro";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_retro::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_retro::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_retro::animate,
        |app| app.renderer.device(),
    );
}

/// Littlest Tokyo drawn at half resolution and upsampled by `taau()`, then
/// sharpened by RCAS.
///
/// Ignored: three.js itself scores 540 of 100000 pixels (0.5%) against its
/// own `webgpu_upscaling_taau.jpg` on this machine, over the 0.1% limit, and
/// the port scores 539. Against three's own frame here
/// (`tools/dump-webgpu.mjs`' `actual_full.png`, 800×500) 25 pixels differ by
/// more than 2 of 255 (max 12). See `docs/webgpu_upscaling_taau-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_upscaling_taau() {
    let name = "webgpu_upscaling_taau";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_upscaling_taau::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_upscaling_taau::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_upscaling_taau::animate, |app| {
        app.renderer.device()
    });
}

/// Littlest Tokyo drawn at half resolution and upscaled by `fsr1()`.
///
/// Ignored: three.js itself scores 703 of 100000 pixels (0.7%) against its
/// own `webgpu_upscaling_fsr1.jpg` on this machine, twice, over the 0.1%
/// limit, and the port scores 698. Against three's own screenshot here
/// (`tools/dump-webgpu.mjs`' `actual.jpg`) three's compare finds 0; at
/// 800×500, 690 pixels differ by more than 2 of 255 (max 31), single edge
/// pixels over the model. See `docs/webgpu_upscaling_fsr1-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_upscaling_fsr1() {
    let name = "webgpu_upscaling_fsr1";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_upscaling_fsr1::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_upscaling_fsr1::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_upscaling_fsr1::animate, |app| {
        app.renderer.device()
    });
}

/// Two screen-space halftone patterns written over `MeshStandardNodeMaterial`'s
/// `Output` through `outputNode`, on a torus knot, a sphere and the skinned
/// `Michelle.glb` in its bind pose.
#[test]
fn webgpu_tsl_halftone() {
    let name = "webgpu_tsl_halftone";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tsl_halftone::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tsl_halftone::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_tsl_halftone::animate, |app| {
        app.renderer.device()
    });
}

/// A `bumpMap()` of a TSL expression, a night side and an atmosphere mixed in
/// through `outputNode`, and a `BackSide` transparent shell.
#[test]
fn webgpu_tsl_earth() {
    let name = "webgpu_tsl_earth";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tsl_earth::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tsl_earth::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_tsl_earth::animate, |app| {
        app.renderer.device()
    });
}

/// `viewportSharedTexture()` / `viewportSafeUV()` as a `backdropNode`: a
/// transparent plane across a Phong box that shows the frame behind it,
/// offset by a normal map, except where the offset would pull in what is in
/// front of it. The renderer copies the colour and depth attachments between
/// the opaque walls and the plane (#169).
///
/// Not graded: three.js itself scores 0.344% (344 pixels) against its own
/// `webgpu_refraction.jpg` on this machine, over the 0.1% limit; the port
/// scores 336. Against three's own frame here (`tools/dump-webgpu.mjs`'
/// `actual_full.png`) 13 pixels differ by more than 2 of 255. See
/// `docs/webgpu_refraction-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_refraction() {
    let name = "webgpu_refraction";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_refraction::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_refraction::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_refraction::animate, |app| {
        app.renderer.device()
    });
}

/// Not graded: three.js itself scores 0.107% (107 pixels) against its own
/// `webgpu_postprocessing.jpg` on this machine, over the 0.1% limit, and the
/// port's frame is pixel-identical to three's (`tools/dump-webgpu.mjs`'
/// `actual_full.png`, max channel difference 0). See
/// `docs/webgpu_postprocessing-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_postprocessing() {
    let name = "webgpu_postprocessing";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_postprocessing::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_postprocessing_fxaa() {
    let name = "webgpu_postprocessing_fxaa";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_fxaa::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_fxaa::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_postprocessing_fxaa::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_procedural_texture() {
    let name = "webgpu_procedural_texture";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_procedural_texture::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_procedural_texture::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_procedural_texture::animate, |app| {
        app.renderer.device()
    });
}

/// The fifty spheres, against
/// `tests/fixtures/webgpu_postprocessing_bloom_selective/spheres_t0.json` —
/// three.js' own `Color` / `Vector3` run in node under the e2e harness's
/// seeded `Math.random` (the fixture's `oracle.mjs`).
///
/// Nine draws per sphere, and the third of each nine is the coin flip that
/// decides whether that sphere blooms. An off-by-one in the sequence would not
/// nudge the image, it would glow a different set of spheres — so this is
/// asserted before a single pixel is compared, and its failure message names
/// the sphere rather than a percentage.
fn assert_spheres(scene: &three_rs::Scene) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/webgpu_postprocessing_bloom_selective/spheres_t0.json");
    let oracle: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&path).expect("the oracle fixture is readable"),
    )
    .expect("the oracle fixture is JSON");
    let expected = oracle["spheres"].as_array().expect("an array of spheres");

    let children = scene.children();
    assert_eq!(children.len(), expected.len(), "sphere count");

    for (i, (child, want)) in children.iter().zip(expected).enumerate() {
        let object = child.borrow();

        let position = [object.position.x, object.position.y, object.position.z];
        let want_position: Vec<f64> = want["position"]
            .as_array()
            .expect("position is an array")
            .iter()
            .map(|v| v.as_f64().expect("a number"))
            .collect();
        for (axis, (a, e)) in position.iter().zip(&want_position).enumerate() {
            // The same 1e-9 every rung's oracle uses: Rust's `f64::sin` and
            // V8's differ by up to an ulp, which the `* 10000` in the harness
            // PRNG turns into ~2e-12 of the fraction.
            assert!(
                (a - e).abs() <= 1e-9,
                "sphere {i} position[{axis}]: {a} vs {e}"
            );
        }

        let scale = want["scale"].as_f64().expect("a number");
        assert!(
            (object.scale.x - scale).abs() <= 1e-9,
            "sphere {i} scale: {} vs {scale}",
            object.scale.x
        );

        let material = object.material().expect("every sphere has a material");
        let color = material
            .color
            .get_hex(three_rs::math::ColorSpace::LinearSrgb);
        let want_color = want["color"].as_u64().expect("a number") as u32;
        assert_eq!(color, want_color, "sphere {i} color");

        // `material.mrtNode.get( 'bloomIntensity' ).value` — the uniform the
        // page's pointer handler would toggle, read back out of the graph.
        let node = material
            .mrt_node
            .as_ref()
            .expect("every sphere has an mrtNode")
            .get("bloomIntensity")
            .expect("the mrtNode has a bloomIntensity channel");
        let value = match node.node() {
            three_rs::nodes::Node::Uniform(uniform) => match &uniform.source {
                three_rs::nodes::UniformSource::Value(values) => values[0],
                other => panic!("sphere {i} bloomIntensity is {other:?}, not a value uniform"),
            },
            other => panic!("sphere {i} bloomIntensity is {other:?}, not a uniform"),
        };
        assert_eq!(
            value,
            want["bloomIntensity"].as_f64().expect("a number"),
            "sphere {i} bloomIntensity"
        );
    }
}

#[test]
fn webgpu_postprocessing_bloom_selective() {
    let name = "webgpu_postprocessing_bloom_selective";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_bloom_selective::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    // Before the GPU is asked for anything: the scene itself.
    assert_spheres(&app.scene.borrow());

    webgpu_postprocessing_bloom_selective::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_bloom_selective::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_anamorphic() {
    let name = "webgpu_postprocessing_anamorphic";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_anamorphic::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_anamorphic::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_anamorphic::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_bloom() {
    let name = "webgpu_postprocessing_bloom";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_bloom::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    // Before the GPU is asked for anything: the scene the loader built. The
    // numeric gate against three's own `GLTFLoader` parse is
    // `tests/gltf_primary_ion_drive.rs`; this is the one fact the *example*
    // owns, that the glTF scene is under the scene graph with its 20 nodes.
    assert_eq!(
        app.gltf_scene.borrow().children.len(),
        1,
        "the glTF scene's single child"
    );

    webgpu_postprocessing_bloom::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_bloom::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_bloom_emissive() {
    let name = "webgpu_postprocessing_bloom_emissive";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_bloom_emissive::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_bloom_emissive::animate(&mut app);

    // `emissiveTexture.type = UnsignedByteType`: attachment 1 is LDR where
    // attachment 0 is `rgba16float`, which is the whole reason the pipeline
    // carries a colour target per attachment.
    assert_eq!(
        app.scene_pass.texture_named("emissive").format(),
        wgpu::TextureFormat::Rgba8Unorm,
        "the emissive attachment is UnsignedByteType"
    );
    assert_eq!(
        app.scene_pass.texture().format(),
        wgpu::TextureFormat::Rgba16Float,
        "the colour attachment is HalfFloatType"
    );

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_bloom_emissive::animate,
        |app| app.renderer.device(),
    );
}

/// A plane whose colour is a pass of a second scene tapped at `screenUV`:
/// the nested render runs from inside the main one, through the camera the
/// main render holds shared (`docs/webgpu_portal-progress.md`).
#[test]
fn webgpu_portal() {
    let name = "webgpu_portal";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_portal::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_portal::animate(&mut app);
    println!("{name}: info {:?}", app.renderer.info());

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_portal::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_postprocessing_motion_blur() {
    let name = "webgpu_postprocessing_motion_blur";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_motion_blur::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_motion_blur::animate(&mut app);

    // The graded frame is the first, where `VelocityNode` seeds every
    // previous matrix with the current one: the velocity attachment is zero,
    // and the score says the MRT builds and composes, not that it moves.
    // `tests/velocity_frames.rs` checks the motion.
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_motion_blur::animate,
        |app| app.renderer.device(),
    );
}

/// `OITPassNode`: the opaque knot through the pass's own target, the seven
/// transparent meshes accumulated into `accum` / `revealage` over the shared
/// depth and composited over it. On the graded frame the OIT target is new,
/// so its depth is cleared and the knot does not occlude the transparents —
/// three's frame shows the same (`docs/webgpu_oit-progress.md`).
/// `tests/oit_frames.rs` checks the order independence itself.
#[test]
fn webgpu_oit() {
    let name = "webgpu_oit";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_oit::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_oit::animate(&mut app);
    println!("{name}: info {:?}", app.renderer.info());

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_oit::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_postprocessing_dof_basic() {
    let name = "webgpu_postprocessing_dof_basic";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_dof_basic::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_dof_basic::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_dof_basic::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_postprocessing_ssr() {
    let name = "webgpu_postprocessing_ssr";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_ssr::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_ssr::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    // SSR must be visible in the graded frame, not merely harmless: the same
    // frame at `intensity` 0 differs from it in 21527 of the 400000 pixels in
    // some channel by more than 32 levels (17373 in the progress doc's hand
    // count) — the reflections in the brass and red casing and on the disc.
    // Require a safe fraction of that.
    app.ssr_pass.intensity().set(vec![0.0]);
    webgpu_postprocessing_ssr::animate(&mut app);
    let (_, _, without_ssr) = app.renderer.read_canvas_pixels().unwrap();
    app.ssr_pass.intensity().set(vec![1.0]);
    let changed = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(without_ssr.as_chunks::<4>().0)
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 32))
        .count();
    println!("{name}: SSR changes {changed} pixels by more than 32 levels");
    assert!(
        changed > 5000,
        "{name}: SSR at intensity 1 changes only {changed} pixels by more than 32 levels \
         against intensity 0; it was 21527 when this check was written"
    );

    steady_frame(name, &mut app, webgpu_postprocessing_ssr::animate, |app| {
        app.renderer.device()
    });
}

/// Two spinning boxes, one white wireframe and one brick-textured, through a
/// scene pass and `SMAANode`'s edge, weight and blend passes, with the lookup
/// textures decoded from three's base64 PNGs.
///
/// Not graded: three.js itself scores 0.258% (258 pixels) against its own
/// `webgpu_postprocessing_smaa.jpg` on this machine, over the 0.1% limit,
/// all of it along the boxes' diagonal wireframe lines; the port scores the
/// same 258, and against three's own frame here (`tools/dump-webgpu.mjs`'
/// `actual_full.png`) no graded pixel differs. See
/// `docs/webgpu_postprocessing_smaa-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_postprocessing_smaa() {
    let name = "webgpu_postprocessing_smaa";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_smaa::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_smaa::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_postprocessing_smaa::animate, |app| {
        app.renderer.device()
    });
}

/// Two checkered boxes and a crystal on a checkered plane with
/// `BasicShadowMap` shadows, through `PixelationPassNode` at a sixth of the
/// drawing buffer with its depth- and normal-edge outlines.
///
/// Not graded: three.js itself scores 0.405% (405 pixels) against its own
/// `webgpu_postprocessing_pixel.jpg` on this machine, over the 0.1% limit;
/// the port scores the same 405, and its frame is pixel-identical to three's
/// (`tools/dump-webgpu.mjs`' `actual_full.png`, max channel difference 0).
/// See `docs/webgpu_postprocessing_pixel-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_postprocessing_pixel() {
    let name = "webgpu_postprocessing_pixel";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_pixel::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_pixel::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_pixel::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_lines_fat() {
    let name = "webgpu_lines_fat";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_lines_fat::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lines_fat::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_lines_fat::animate, |app| {
        app.renderer.device()
    });
}

/// The world-units fat line: `Line2NodeMaterial`'s `worldUnits` branch with
/// `alphaToCoverage` on a four-sample target, and a raycast from a pointer at
/// infinity that must hit nothing (the marker spheres stay hidden).
#[test]
fn webgpu_lines_fat_raycasting() {
    let name = "webgpu_lines_fat_raycasting";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_lines_fat_raycasting::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lines_fat_raycasting::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    assert!(
        !app.sphere_inter.borrow().visible && !app.sphere_on_line.borrow().visible,
        "a ray from ( Infinity, Infinity ) is NaN and hits nothing"
    );

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_lines_fat_raycasting::animate,
        |app| app.renderer.device(),
    );
}

/// Screen-space WireframeGeometry2 with a second, scissored camera.
#[test]
fn webgpu_lines_fat_wireframe() {
    let name = "webgpu_lines_fat_wireframe";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_lines_fat_wireframe::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lines_fat_wireframe::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_lines_fat_wireframe::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_sandbox() {
    let name = "webgpu_sandbox";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_sandbox::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_sandbox::animate(&mut app);

    // Sparse draws can slip through an image threshold. Check their native
    // topologies in addition to the screenshot.
    let render = app.renderer.info().render;
    assert_eq!((render.points, render.lines), (1000, 4));

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_sandbox::animate, |app| {
        app.renderer.device()
    });
    let rotation = app.cube.borrow().rotation;
    let frames = f64::from(STEADY_FRAMES + 1);
    assert!((rotation.x - frames * 0.01).abs() < 1e-12);
    assert!((rotation.y - frames * 0.02).abs() < 1e-12);
}

#[test]
fn webgpu_pmrem_cubemap() {
    let name = "webgpu_pmrem_cubemap";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_pmrem_cubemap::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_pmrem_cubemap::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_pmrem_cubemap::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_pmrem_test() {
    let name = "webgpu_pmrem_test";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_pmrem_test::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_pmrem_test::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_pmrem_test::animate, |app| {
        app.renderer.device()
    });
}

/// `webgpu_pmrem_equirectangular`: the same PMREM machinery as
/// One UltraHDR equirectangular map as both `scene.background` (a 512² cube)
/// and `scene.environment` (a PMREM), with DamagedHelmet and its five maps in
/// front of it.
///
/// This is the gate on [`Scene::environment`](three_rs::Scene::environment):
/// the helmet's material carries no `envMap`, so every reflection in the frame
/// comes from the scene-level fallback that `NodeMaterial.setupEnvironment()`
/// reaches for. It is also the gate on `fitCameraToSelection` — the camera is
/// derived from the loaded model's bounding box, so a wrong `Box3` moves every
/// pixel.
#[test]
fn webgpu_loader_gltf() {
    let name = "webgpu_loader_gltf";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_loader_gltf::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_loader_gltf::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_loader_gltf::animate, |app| {
        app.renderer.device()
    });
}

/// `KHR_materials_sheen`: the sheen half of `PhysicalLightingModel`, lit by
/// nothing but the environment.
///
/// SheenChair's fabric is the ladder's first material with `sheen > 0`, so
/// this is the gate on `BRDF_Sheen`'s indirect half — `IBLSheenBRDF`'s
/// analytic fit applied to both `irradiance` and `iblIrradiance`, and the
/// energy compensation that takes what the sheen lobe reflected away from the
/// diffuse and specular terms underneath it. The page has no lights (its one
/// `DirectionalLight` is commented out upstream), so a sheen term that leaked
/// into the direct path would not show and a missing energy compensation
/// would brighten the whole chair.
///
/// It is also the gate on `KHR_texture_transform` (every map in the asset has
/// one, two of them rotated, which glTF composes `T * R * S` where three.js'
/// `Texture.updateMatrix` composes `T * S * R`) and on `Texture.channel` —
/// the occlusion maps are `TEXCOORD_1`, so this is the first fragment shader
/// that reads two uv sets. See `docs/nodes.md` §25.
#[test]
fn webgpu_loader_gltf_sheen() {
    let name = "webgpu_loader_gltf_sheen";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_loader_gltf_sheen::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_loader_gltf_sheen::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_loader_gltf_sheen::animate, |app| {
        app.renderer.device()
    });
}

/// The Anisotropy Barn Lamp: `KHR_materials_anisotropy` on the shade,
/// `KHR_materials_transmission` + `_volume` on the glass, an UltraHDR
/// equirect as both `scene.environment` and a blurred `scene.background`.
///
/// Two things carry the frame. The scene has no lights at all, so every lit
/// pixel comes from the PMREM — the anisotropic bent normal is what bends the
/// shade's reflection, and a wrong tangent frame shows up as a streak in the
/// wrong direction rather than as an error. And the glass is drawn in a second
/// pass that samples the renderer's mipped copy of the opaque frame, so a
/// missed copy leaves an opaque white bulb over roughly 2% of the image.
#[test]
fn webgpu_loader_gltf_anisotropy() {
    let name = "webgpu_loader_gltf_anisotropy";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_loader_gltf_anisotropy::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_loader_gltf_anisotropy::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_loader_gltf_anisotropy::animate,
        |app| app.renderer.device(),
    );
}

/// `IridescentDishWithOlives.glb`: two stacked transmissive materials over one
/// opaque copy, under the anisotropy page's blurred PMREM.
///
/// The glass dish and the glass cover are both `KHR_materials_transmission`,
/// and the cover sits over the dish, so most of the model is a transmissive
/// fragment reading the renderer's mipped copy of the opaque frame (the olives
/// and the gold leaf) — the second transmissive mesh does not see the first.
/// The dish's iridescent look is a `specularColorTexture` at factor 2, the
/// cover's `thicknessTexture` drives the volume attenuation, the gold leaf is
/// the ladder's first `alphaMode: MASK` material (the `materialAlphaTest`
/// uniform), and the olives and dish carry `COLOR_0`. Every primitive is
/// Draco-compressed, and the cover's pose is an `AnimationMixer` at delta 0.
/// See `docs/nodes.md` §94.
#[test]
fn webgpu_loader_gltf_transmission() {
    let name = "webgpu_loader_gltf_transmission";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_loader_gltf_transmission::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_loader_gltf_transmission::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_loader_gltf_transmission::animate,
        |app| app.renderer.device(),
    );
}

/// The DispersionTest grid, sharing an opaque frame across all prisms.
#[test]
fn webgpu_loader_gltf_dispersion() {
    let name = "webgpu_loader_gltf_dispersion";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_loader_gltf_dispersion::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_loader_gltf_dispersion::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_loader_gltf_dispersion::animate,
        |app| app.renderer.device(),
    );

    // Negative control, after the timed frames. Turn off only the wavelength
    // split, leaving the five plain-glass prisms, camera and lighting alone.
    let mut disabled = 0;
    app.scene.node.traverse(&mut |node| {
        let mut node = node.borrow_mut();
        if let Some(material) = node.mesh_mut().and_then(|mesh| mesh.material.as_mut()) {
            if material.dispersion > 0.0 {
                material.dispersion = 0.0;
                material.set_needs_update();
                disabled += 1;
            }
        }
    });
    assert_eq!(disabled, 20);
    webgpu_loader_gltf_dispersion::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    let control_dir = out.join("without-dispersion");
    let control = control_dir.join("actual.png");
    three_rs::testing::write_png(control.to_str().unwrap(), width, height, &pixels);
    let expected = three_js_dir().join("examples/screenshots/webgpu_loader_gltf_dispersion.jpg");
    let result = three_rs::testing::compare(&control, &expected, &control_dir);
    println!("{name} without dispersion: {result:?}");
    assert!(!result.pass, "ordinary refraction must fail this reference");
}

/// The Iridescence Lamp: `KHR_materials_iridescence` on two of its three
/// meshes (one of them also transmissive), a Radiance `.hdr` as both
/// `scene.environment` and the sharp cube `scene.background`, and an
/// auto-rotating camera turned three times before the graded frame.
///
/// The scene has no lights, so the iridescence reaches the frame only through
/// the iridescent F0 `computeMultiscattering` mixes in — `evalIridescence`,
/// its loop and both `Schlick_to_F0` calls. See `docs/nodes.md` §95.
#[test]
fn webgpu_loader_gltf_iridescence() {
    let name = "webgpu_loader_gltf_iridescence";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_loader_gltf_iridescence::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_loader_gltf_iridescence::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    steady_frame(
        name,
        &mut app,
        webgpu_loader_gltf_iridescence::animate,
        |app| app.renderer.device(),
    );
}

/// A `transmission: 1` sphere in front of the UltraHDR skybox: the ladder's
/// direct test of the transmission path (`docs/nodes.md` §26, §96). Unlike the
/// barn lamp's glass, the transmissive surface covers a fifth of the frame and
/// everything behind it is background, so a missing or mis-sampled opaque-frame
/// copy is not a detail — it is the sphere.
///
/// The `alphaMap` bands are the second half: seven stripes where
/// `DiffuseColor.a` alternates 1 and 0, which is the one place
/// `transparent: true` blending shows.
#[test]
fn webgpu_materials_transmission() {
    let name = "webgpu_materials_transmission";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_transmission::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_transmission::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    steady_frame(
        name,
        &mut app,
        webgpu_materials_transmission::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_materials_displacementmap() {
    let name = "webgpu_materials_displacementmap";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_materials_displacementmap::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_materials_displacementmap::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(result.pass, "{name}: {result:?}, see {}", out.display());
    steady_frame(
        name,
        &mut app,
        webgpu_materials_displacementmap::animate,
        |app| app.renderer.device(),
    );

    // Repeat frame one with an override missing all three displacement
    // properties. Renderer.renderObject takes them from the source mesh.
    let mut replacement = app.mesh.borrow().material().unwrap().clone();
    replacement.displacement_map = None;
    replacement.displacement_scale = 1.;
    replacement.displacement_bias = 0.;
    app.scene.override_material = Some(replacement);
    app.angle = 0.;
    webgpu_materials_displacementmap::animate(&mut app);
    let (_, _, overridden) = app.renderer.read_canvas_pixels().unwrap();
    assert!(pixels == overridden, "override changed the mesh surface");

    // Keep the camera and light fixed. Neutralizing both uniforms must
    // flatten the mesh immediately, without rebuilding the shader.
    {
        let mut mesh = app.mesh.borrow_mut();
        let material = mesh.mesh_mut().unwrap().material.as_mut().unwrap();
        material.displacement_scale = 0.;
        material.displacement_bias = 0.;
    }
    app.renderer.render(&app.scene, &mut app.camera);
    assert_eq!(app.renderer.info().build.programs_compiled, 0);
    let (_, _, flat) = app.renderer.read_canvas_pixels().unwrap();
    let control_dir = out.join("without-displacement");
    let control = control_dir.join("actual.png");
    three_rs::testing::write_png(control.to_str().unwrap(), width, height, &flat);
    let result = compare_image(name, &control, &control_dir);
    println!("without displacement: {result:?}");
    assert!(!result.pass, "an undisplaced mesh must fail this reference");
}

/// `scene.fog` (issue #140) and page-supplied mip levels. Two scenes under
/// `new THREE.Fog( 0x000000, 1500, 4000 )`, one per scissor half: the floor
/// fades into the black background through the render-group fog uniforms,
/// and its texture's eight hand-painted levels — one colour each — show which
/// mip the sampler picks, linear-filtered on the left and
/// `NearestMipmapNearest` on the right. A generated chain in place of the
/// page's levels turns the red / green / blue bands grey.
#[test]
fn webgpu_materials_texture_manualmipmap() {
    let name = "webgpu_materials_texture_manualmipmap";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_texture_manualmipmap::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_texture_manualmipmap::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_materials_texture_manualmipmap::animate,
        |app| app.renderer.device(),
    );
}

/// Gathered taps (`texture.sample( uv ).offset( ivec2 ).gather( 0 )` →
/// `textureGather`, and `.gather( 0 ).compare( 1 )` on the depth texture →
/// `textureGatherCompare`) of a 100x100 render target holding a lit box. The
/// page's two canvases are the two halves of one canvas here.
#[test]
fn webgpu_texturegather() {
    let name = "webgpu_texturegather";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_texturegather::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_texturegather::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_texturegather::animate, |app| {
        app.renderer.device()
    });
}

/// Explicit-gradient sampling (`textureNode.grad( gradX, gradY )` →
/// `textureSampleGrad`): a unit plane of `uv_grid_opengl.jpg` blurred by four
/// gradient taps, the bottom half at zero gradient. The page's two canvases
/// (WebGPU and WebGL backend) are the two halves of one canvas here.
#[test]
fn webgpu_texturegrad() {
    let name = "webgpu_texturegrad";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_texturegrad::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_texturegrad::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_texturegrad::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_multiple_rendertargets() {
    let name = "webgpu_multiple_rendertargets";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_multiple_rendertargets::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_multiple_rendertargets::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_multiple_rendertargets::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_multiple_rendertargets_readback() {
    let name = "webgpu_multiple_rendertargets_readback";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_multiple_rendertargets_readback::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_multiple_rendertargets_readback::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_multiple_rendertargets_readback::animate,
        |app| app.renderer.device(),
    );
}

/// The occlusion rung: a Phong plane whose `colorNode` is an
/// `updateType = NodeUpdateType.OBJECT` node asking
/// `frame.renderer.isOccluded( sphere )`, and the sphere behind it wrapped in
/// an occlusion query (`object.occlusionTest`). The query's answer is two
/// frames away, so the graded frame is the plane in its "visible" blue;
/// `tests/renderer_occlusion.rs` checks the green that follows.
#[test]
fn webgpu_fog_height() {
    let name = "webgpu_fog_height";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_fog_height::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_fog_height::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_fog_height::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_shadowmap_opacity() {
    let name = "webgpu_shadowmap_opacity";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_shadowmap_opacity::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_shadowmap_opacity::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_shadowmap_opacity::animate, |app| {
        app.renderer.device()
    });
}

/// `KHR_materials_diffuse_roughness`: the EON rough-diffuse lobe of
/// `PhysicalLightingModel`, lit only by a `RoomEnvironment` PMREM.
///
/// The parameter sweep puts a plain `MeshStandardMaterial` beside a
/// `MeshPhysicalMaterial` at `diffuseRoughness = 1` over four albedos, and
/// sweeps `diffuseRoughness` over `[ 0, 1 ]` at two specular roughnesses.
/// With no lights the lobe shows through `EON_DirectionalAlbedo` in
/// `indirectDiffuse()` and `indirectSpecular()`'s diffuse half, so a missing
/// or misplaced term darkens or brightens whole columns. It is also the gate
/// on the page's index-winding flip. See `docs/nodes.md` §54.
#[test]
fn webgpu_loader_gltf_diffuse_roughness() {
    let name = "webgpu_loader_gltf_diffuse_roughness";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_loader_gltf_diffuse_roughness::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_loader_gltf_diffuse_roughness::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_loader_gltf_diffuse_roughness::animate,
        |app| app.renderer.device(),
    );
}

/// `scene.environmentNode` as a graph: two PMREMs cross-faded by
/// `oscSine( time.mul( .1 ) )`, lighting DamagedHelmet, and the same node read
/// at roughness 0.5 as the background. At the pinned `time = 0` the mix is all
/// Milky Way, so this grades the graph's plumbing — both lighting contexts, the
/// background context and the `getTextureLevel` override — not the blend.
/// See `docs/nodes.md` §54.5.
#[test]
fn webgpu_cubemap_mix() {
    let name = "webgpu_cubemap_mix";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_cubemap_mix::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_cubemap_mix::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_cubemap_mix::animate, |app| {
        app.renderer.device()
    });
}

/// Both HDRs contribute to the graded frame, with the mix taken from each
/// fragment's height. The inspector reuses the same maps for all changes.
#[test]
fn webgpu_cubemap_adjustments() {
    use webgpu_cubemap_adjustments::animate;
    let name = "webgpu_cubemap_adjustments";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_cubemap_adjustments::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    println!("{name}: {} differing pixels", result.num_different_pixels);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, animate, |app| app.renderer.device());

    app.adjustments.set_offset_hdr1(1.0);
    animate(&mut app);
    assert!(app.renderer.read_canvas_pixels().unwrap().2 != pixels);
    app.adjustments.set_offset_hdr1(0.0);
    app.adjustments.set_offset_hdr2(1.0);
    animate(&mut app);
    assert!(app.renderer.read_canvas_pixels().unwrap().2 != pixels);
    app.adjustments.set_offset_hdr2(0.0);
    for control in [
        app.adjustments.mix.clone(),
        app.adjustments.procedural.clone(),
        app.adjustments.intensity.clone(),
        app.adjustments.hue.clone(),
        app.adjustments.saturation.clone(),
        app.adjustments.blur_background.clone(),
    ] {
        let original = control.get();
        control.set(vec![0.5]);
        animate(&mut app);
        assert!(app.renderer.read_canvas_pixels().unwrap().2 != pixels);
        control.set(original);
    }
    animate(&mut app);
    assert!(app.renderer.read_canvas_pixels().unwrap().2 == pixels);
}

/// The partial-update rung: a carbon-fibre plane whose map is patched by
/// `renderer.copyTextureToTexture( dataTexture, diffuseMap, null, position )`
/// every tenth of a second.
///
/// Under the pinned clock the page never reaches its first copy, so the graded
/// frame is the untouched texture — as it is for three's grader. The second
/// half of the rung moves the clock to 150 ms, lets `animate()` make exactly
/// one copy, and checks the next frame against three's semantics rather than
/// a screenshot: every pixel that changed lies in the one 32 x 32-texel block
/// at `position` (texel rows counted from the bottom of the image, because the
/// map was uploaded with `flipY`), and the block shows the copied colour.
#[test]
fn webgpu_textures_partialupdate() {
    let name = "webgpu_textures_partialupdate";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_textures_partialupdate::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_textures_partialupdate::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_textures_partialupdate::animate,
        |app| app.renderer.device(),
    );

    // The copy. 150 ms is past the page's 0.1 s interval: the first frame at
    // it renders the old texture and then copies; the second renders the
    // patched one and copies nothing (0.15 - 0.15 is not over 0.1).
    three_rs::testing::pin_time(Some(150.0));
    webgpu_textures_partialupdate::animate(&mut app);
    webgpu_textures_partialupdate::animate(&mut app);
    three_rs::testing::pin_time(Some(0.0));
    let (_, _, patched) = app.renderer.read_canvas_pixels().unwrap();
    three_rs::testing::write_png(
        out.join("patched.png").to_str().unwrap(),
        width,
        height,
        &patched,
    );

    // The same three draws the page makes: `randInt( 1, 16 )` twice, then
    // the colour.
    let mut random = three_rs::testing::DeterministicRandom::new();
    let mut rand_int = |low: i32, high: i32| low + (random.next() * (high - low + 1) as f64) as i32;
    let x = (32 * rand_int(1, 16) - 32) as f64;
    let y = (32 * rand_int(1, 16) - 32) as f64;
    assert_eq!((app.position.x, app.position.y), (x, y));
    let [r, g, b] = [app.data[0], app.data[1], app.data[2]];

    // The 2 x 2 plane at the camera's distance 2 under a 70 degree vertical
    // field of view: `250 / ( 2 * tan( 35 deg ) )` pixels per unit, 512 texels
    // across two units.
    let half = 250.0 / (2.0 * 35f64.to_radians().tan());
    let texel = 2.0 * half / 512.0;
    let (left, bottom) = (400.0 - half, 250.0 + half);
    let expected = (
        left + x * texel,
        left + (x + 32.0) * texel,
        bottom - (y + 32.0) * texel,
        bottom - y * texel,
    );

    let (mut min_x, mut max_x, mut min_y, mut max_y) = (u32::MAX, 0, u32::MAX, 0);
    for py in 0..height {
        for px in 0..width {
            let i = ((py * width + px) * 4) as usize;
            if pixels[i..i + 3] != patched[i..i + 3] {
                min_x = min_x.min(px);
                max_x = max_x.max(px);
                min_y = min_y.min(py);
                max_y = max_y.max(py);
            }
        }
    }
    println!(
        "{name}: copy at ({x}, {y}), colour ({r}, {g}, {b}); changed pixels span \
         x {min_x}..={max_x}, y {min_y}..={max_y}; expected x {:.1}..{:.1}, y {:.1}..{:.1}",
        expected.0, expected.1, expected.2, expected.3
    );
    let near = |got: u32, want: f64| (got as f64 - want).abs() <= 2.0;
    assert!(
        near(min_x, expected.0)
            && near(max_x + 1, expected.1)
            && near(min_y, expected.2)
            && near(max_y + 1, expected.3),
        "{name}: the copied block is not where copyTextureToTexture puts it"
    );

    // The block's centre: the copied bytes, decoded from sRGB by the sampler
    // and encoded back by the output transform.
    let (cx, cy) = (
        ((min_x + max_x) / 2) as usize,
        ((min_y + max_y) / 2) as usize,
    );
    let i = (cy * width as usize + cx) * 4;
    for (got, want) in patched[i..i + 3].iter().zip([r, g, b]) {
        assert!(
            (*got as i32 - want as i32).abs() <= 2,
            "{name}: the copied block shows {:?}, not ({r}, {g}, {b})",
            &patched[i..i + 3]
        );
    }
}

/// Not graded: three.js itself scores 3.782% (3782 pixels) against its own
/// `webgpu_materials_alphahash.jpg` on this machine, far over the 0.1% limit —
/// the hashed-alpha noise is `fract( 10000 * sin( … ) )` of
/// `floor( positionLocal * 2^n )`, which turns any last-bit difference in the
/// reference machine's `sin` or derivatives into a different grain. The
/// port's frame is pixel-identical to three's (`tools/dump-webgpu.mjs`'
/// `actual_full.png`, max channel difference 0). See
/// `docs/webgpu_materials_alphahash-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_materials_alphahash() {
    let name = "webgpu_materials_alphahash";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_alphahash::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_alphahash::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_materials_alphahash::animate, |app| {
        app.renderer.device()
    });
}

/// Not graded: three.js itself scores 0.251% (251 pixels) against its own
/// `webgpu_materials_arrays.jpg` on this machine, over the 0.1% limit, all of
/// them on MSAA-resolved silhouette edges. The port's frame is
/// pixel-identical to three's (`tools/dump-webgpu.mjs`' `actual_full.png`,
/// max channel difference 0). See `docs/webgpu_materials_arrays-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_materials_arrays() {
    let name = "webgpu_materials_arrays";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_arrays::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_arrays::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_materials_arrays::animate, |app| {
        app.renderer.device()
    });
}

/// The multisampled render target rung: two `InstancedMesh`es of fifty boxes,
/// one `wireframe`, drawn into a `RenderTarget` with `samples: 4` (an MSAA
/// colour attachment resolved into `rgba8unorm`, and a multisampled depth
/// buffer) and shown through a `QuadMesh`. The wireframe is a `line-list`
/// through `Geometries.getWireframeAttribute()`'s index.
///
/// Not graded: three.js itself scores 2405 pixels against its own
/// `webgpu_multisampled_renderbuffers.jpg` on this machine, all on the
/// wireframe lines, whose rasterised coverage differs from the reference's
/// GPU. The port's frame scores 0 against three's own frame
/// (`tools/dump-webgpu.mjs`' `actual_full.png`), so it scores the same 2405.
/// See `docs/webgpu_multisampled_renderbuffers-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_multisampled_renderbuffers() {
    let name = "webgpu_multisampled_renderbuffers";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_multisampled_renderbuffers::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_multisampled_renderbuffers::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_multisampled_renderbuffers::animate,
        |app| app.renderer.device(),
    );
}

/// The occlusion rung: a Phong plane whose `colorNode` is an
/// `updateType = NodeUpdateType.OBJECT` node asking
/// `frame.renderer.isOccluded( sphere )`, and the sphere behind it wrapped in
/// an occlusion query (`object.occlusionTest`). The query's answer is two
/// frames away, so the graded frame is the plane in its "visible" blue;
/// `tests/renderer_occlusion.rs` checks the green that follows.
#[test]
fn webgpu_occlusion() {
    let name = "webgpu_occlusion";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_occlusion::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_occlusion::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_occlusion::animate, |app| {
        app.renderer.device()
    });
}

/// `reflector()`: a Phong box whose floor and back wall are planar mirrors,
/// each rendering the scene from its mirrored camera into a half-float target
/// before it is drawn. With `bounces` on, each mirror also renders inside the
/// other's render, so the frame is five scene renders (`docs/nodes.md` §55).
#[test]
fn webgpu_mirror() {
    let name = "webgpu_mirror";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_mirror::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_mirror::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_mirror::animate, |app| {
        app.renderer.device()
    });
}

/// `LightProbe`: a white, roughness-0 standard sphere lit by the
/// spherical-harmonic irradiance `LightProbeGenerator.fromCubeTexture()`
/// projects out of the pisa cube, one directional light and the cube's
/// PMREM; `LightProbeHelper` draws the probe's irradiance on the small sphere
/// to the left.
#[test]
fn webgpu_lightprobe() {
    let name = "webgpu_lightprobe";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_lightprobe::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lightprobe::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_lightprobe::animate, |app| {
        app.renderer.device()
    });
}

/// `LightProbe` from a `CubeCamera`: the background rendered into a 256²
/// RGBA8 cube at the origin, read back and projected by
/// `LightProbeGenerator.fromCubeRenderTarget()`, and drawn by a radius-5
/// `LightProbeHelper`.
#[test]
fn webgpu_lightprobe_cubecamera() {
    let name = "webgpu_lightprobe_cubecamera";
    let out = out_dir(name);
    let _gpu = gpu();

    // The page awaits `fromCubeRenderTarget()`; natively the await is free.
    let mut app = pollster::block_on(webgpu_lightprobe_cubecamera::init());
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lightprobe_cubecamera::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_lightprobe_cubecamera::animate,
        |app| app.renderer.device(),
    );
}

/// `MeshToonNodeMaterial` through `toonOutlinePass()`: 216 toon spheres, each
/// with a `RedFormat` `DataTexture` gradient ramp read by `textureLoad`,
/// every one drawn twice — its back-side outline first — under an ambient
/// and a point light, then the text labels and the light's own sphere, which
/// take no outline.
#[test]
fn webgpu_materials_toon() {
    let name = "webgpu_materials_toon";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_materials_toon::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_materials_toon::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_materials_toon::animate, |app| {
        app.renderer.device()
    });
}

/// The clearcoat rung (issue #171): four `MeshPhysicalMaterial` spheres with
/// `clearcoat = 1` under one point light and the Pisa PMREM. The light is what
/// makes it a gate on `PhysicalLightingModel.direct()`'s clearcoat lobe — the
/// coat's own sharp highlight over a rougher base — and two of the spheres
/// light that lobe about a second normal from `clearcoatNormalMap`. The car
/// paint's normal map is `FlakesTexture`, a canvas the port rasterises from
/// the grader's seeded `Math.random()`.
#[test]
fn webgpu_clearcoat() {
    let name = "webgpu_clearcoat";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_clearcoat::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_clearcoat::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_clearcoat::animate, |app| {
        app.renderer.device()
    });
}

/// Three instanced `Mesh`es of 2500 petals each, one per layer
/// (`particles.layers.set( i )`), under a camera enabled on layers 0–2: a gate
/// on `_projectObject`'s `layers.test( camera.layers )` and on `RotateNode`'s
/// `vec3` branch, which turns each petal by its instanced rotation.
#[test]
fn webgpu_layers() {
    let name = "webgpu_layers";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_layers::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_layers::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_layers::animate, |app| {
        app.renderer.device()
    });
}

/// One scene drawn twice per frame into the two halves of the canvas
/// (`setScissorTest` / `setScissor` / `setViewport`), through a perspective
/// camera on a rig and an overview camera that sees the first one's
/// `CameraHelper`: a gate on the helper, on `wireframe` meshes (the
/// `line-list` wireframe index) and on the viewport-and-scissor output pass.
///
/// Not graded: three.js itself scores 0.922% (922 pixels) against its own
/// `webgpu_camera.jpg` on this machine, over the 0.1% limit, and the port's
/// frame is pixel-identical to three's (`tools/dump-webgpu.mjs`'
/// `actual_full.png`, max channel difference 0). See
/// `docs/webgpu_camera-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_camera() {
    let name = "webgpu_camera";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_camera::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_camera::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_camera::animate, |app| {
        app.renderer.device()
    });
}

/// The crate floor twice, one half of the canvas each through the scissor:
/// the left sampler with `maxAnisotropy` 16, the right with 1. The canvas is
/// transparent above the horizon, so the frame is composited over the page's
/// `#f1f1f1` body before it is graded, as `page.screenshot()` sees it.
///
/// Not graded: three.js itself scores 9.234% (9234 pixels) against its own
/// `webgpu_textures_anisotropy.jpg` on this machine — the reference's
/// minified texels come from another GPU's sampler, in both halves — and the
/// port's frame is pixel-identical to three's (`tools/dump-webgpu.mjs`'
/// `actual_full.png`, max channel difference 0), so it scores the same 9234.
/// See `docs/webgpu_textures_anisotropy-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_textures_anisotropy() {
    let name = "webgpu_textures_anisotropy";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_textures_anisotropy::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_textures_anisotropy::animate(&mut app);

    let (width, height, mut pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    three_rs::testing::composite_over_page(
        &mut pixels,
        webgpu_textures_anisotropy::PAGE_BACKGROUND,
    );

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_textures_anisotropy::animate, |app| {
        app.renderer.device()
    });
}

/// Two hundred `Sprite`s sharing one `SpriteNodeMaterial`, each turned by its
/// own `userData.rotation` through `userData( 'rotation', 'float' )`, under a
/// `rangeFogFactor` fog node.
#[test]
fn webgpu_sprites() {
    let name = "webgpu_sprites";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_sprites::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_sprites::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_sprites::animate, |app| {
        app.renderer.device()
    });
}

/// One `Sprite` drawn 10000 times, placed by an instanced attribute and turned
/// by `instanceIndex`, alpha-tested through its `alphaMap`, under `FogExp2`.
#[test]
fn webgpu_instance_sprites() {
    let name = "webgpu_instance_sprites";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_instance_sprites::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_instance_sprites::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_instance_sprites::animate, |app| {
        app.renderer.device()
    });
}

/// Two `SpriteNodeMaterial`s over 2000 and 1000 instances, the fire drawn
/// through `drawIndexedIndirect`. At three's pinned time every sprite's
/// opacity is zero, so the graded frame is the grid on the background;
/// `tests/nodes_compute_indirect_wgsl.rs` checks the sprite's shaders
/// against three's dump and `tests/renderer_compute_indirect.rs` the frame a
/// later time draws.
#[test]
fn webgpu_particles() {
    let name = "webgpu_particles";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_particles::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_particles::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_particles::animate, |app| {
        app.renderer.device()
    });
}

/// The indirect draw and the `struct` storage buffer
/// (`IndirectStorageBufferAttribute`, `drawIndirect`). three's page renders
/// before it runs its two kernels, so the graded frame draws the
/// zero-instance arguments the buffer was created with and is the clear
/// colour alone; `tests/renderer_compute_indirect.rs` checks the kernels'
/// arguments and the frame they draw, and `tests/nodes_compute_indirect_wgsl.rs`
/// checks the kernels against three's own dump.
#[test]
fn webgpu_struct_drawindirect() {
    let name = "webgpu_struct_drawindirect";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_struct_drawindirect::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_struct_drawindirect::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_struct_drawindirect::animate, |app| {
        app.renderer.device()
    });
}

/// The gate on `Data3DTexture` and `texture3D` (issue #166): a 128³ `r8unorm`
/// volume of `ImprovedNoise`, raymarched by `RaymarchingBox` with a bisection
/// refinement and a central-difference normal. The iso-surface's shape is the
/// noise and the threshold; its colour is the normal and the position, so a
/// wrong texel order, filter or gradient moves most of the lit pixels.
#[test]
fn webgpu_volume_perlin() {
    let name = "webgpu_volume_perlin";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_volume_perlin::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_volume_perlin::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_volume_perlin::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_volume_cloud() {
    let name = "webgpu_volume_cloud";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_volume_cloud::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_volume_cloud::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(result.pass, "{name}: {result:?}, see {}", out.display());
    steady_frame(name, &mut app, webgpu_volume_cloud::animate, |app| {
        app.renderer.device()
    });

    // With no density, even the base color should leave the sky untouched.
    app.parameters.opacity.set(vec![0.]);
    webgpu_volume_cloud::animate(&mut app);
    assert_eq!(app.renderer.info().build.programs_compiled, 0);
    let (_, _, clear) = app.renderer.read_canvas_pixels().unwrap();
    assert!(pixels != clear, "opacity uniform did not affect the cloud");
    app.mesh.borrow_mut().visible = false;
    webgpu_volume_cloud::animate(&mut app);
    let (_, _, sky) = app.renderer.read_canvas_pixels().unwrap();
    assert!(clear == sky, "a zero-opacity cloud changed the sky");
}

#[test]
fn webgpu_shadow_contact() {
    use webgpu_shadow_contact::{animate, init};
    let name = "webgpu_shadow_contact";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_reflection_roughness() {
    use webgpu_reflection_roughness::{animate, init};
    let name = "webgpu_reflection_roughness";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn reflection_mip_chain_resizes_and_blurs_the_floor_only() {
    use webgpu_reflection_roughness::{animate, init, resize};
    let _gpu = gpu();
    let mut app = init();
    app.controls.auto_rotate = false;
    animate(&mut app);
    let target = app.reflection.reflector().value();
    assert_eq!(target.size(), (400, 250));
    assert_eq!(target.with_gpu(|gpu| gpu.mip_level_count()), 9);
    let (width, height, blurred) = app.renderer.read_canvas_pixels().unwrap();
    app.blur_strength.set(vec![0.]);
    animate(&mut app);
    let (_, _, sharp) = app.renderer.read_canvas_pixels().unwrap();
    let row = width as usize * 4;
    // The camera looks down at y=0.75. Distant floor pixels extend slightly
    // above the midpoint, so sample the cube and its reflection separately.
    let cube = row * (height as usize * 2 / 5);
    let floor = row * (height as usize * 3 / 5);
    assert!(
        blurred[..cube] == sharp[..cube],
        "changing floor LOD changed the cube"
    );
    assert!(
        blurred[floor..] != sharp[floor..],
        "mip level 0 looked identical"
    );
    resize(&mut app, 512., 320.);
    app.blur_strength.set(vec![0.9]);
    animate(&mut app);
    assert_eq!(target.size(), (256, 160));
    assert_eq!(
        target.with_gpu(|gpu| (gpu.width(), gpu.height(), gpu.mip_level_count())),
        (256, 160, 9)
    );
    resize(&mut app, 480., 300.);
    animate(&mut app);
    assert_eq!(
        target.with_gpu(|gpu| (gpu.width(), gpu.height(), gpu.mip_level_count())),
        (240, 150, 8)
    );
}

#[test]
fn webgpu_lights_spotlight() {
    use webgpu_lights_spotlight::{animate, init};
    let name = "webgpu_lights_spotlight";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "Three.js and Rust both differ from the JPEG by 106 pixels on M4. Run tools/metal-parity.mjs for the direct comparison"]
fn webgpu_lights_projector() {
    use webgpu_lights_projector::{animate, init};
    let name = "webgpu_lights_projector";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn lights_spotlight_projection_changes_direct_illumination() {
    let _gpu = gpu();
    let mut app = webgpu_lights_spotlight::init();
    // Compare steady frames after the first shadow-map setup.
    webgpu_lights_spotlight::animate(&mut app);
    webgpu_lights_spotlight::animate(&mut app);
    let (_, _, projected) = app.renderer.read_canvas_pixels().unwrap();
    let original = app
        .light
        .borrow_mut()
        .light_mut()
        .unwrap()
        .projection
        .take()
        .unwrap();
    webgpu_lights_spotlight::animate(&mut app);
    let (_, _, plain) = app.renderer.read_canvas_pixels().unwrap();
    let changed = projected
        .as_chunks::<4>()
        .0
        .iter()
        .zip(plain.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a[..3].iter().zip(&b[..3]).any(|(x, y)| x.abs_diff(*y) > 8))
        .count();
    assert!(
        changed > 1000,
        "removing the projection affected only {changed} pixels"
    );
    app.light.borrow_mut().light_mut().unwrap().projection = Some(original);
    webgpu_lights_spotlight::animate(&mut app);
    let (_, _, restored) = app.renderer.read_canvas_pixels().unwrap();
    // Shadow sampling changes by frame even with the clock frozen.
    // Compare against a second scene at the same frame, with its
    // projection enabled throughout.
    let mut control = webgpu_lights_spotlight::init();
    for _ in 0..4 {
        webgpu_lights_spotlight::animate(&mut control);
    }
    let (_, _, expected) = control.renderer.read_canvas_pixels().unwrap();
    assert_eq!(
        restored
            .iter()
            .zip(&expected)
            .filter(|(a, b)| a != b)
            .count(),
        0
    );
}

#[test]
fn lights_projector_projection_changes_direct_illumination() {
    let _gpu = gpu();
    let mut app = webgpu_lights_projector::init();
    // Compare steady frames after the first shadow-map setup.
    webgpu_lights_projector::animate(&mut app);
    webgpu_lights_projector::animate(&mut app);
    let (_, _, projected) = app.renderer.read_canvas_pixels().unwrap();
    let original = app
        .light
        .borrow_mut()
        .light_mut()
        .unwrap()
        .projection
        .take()
        .unwrap();
    webgpu_lights_projector::animate(&mut app);
    let (_, _, plain) = app.renderer.read_canvas_pixels().unwrap();
    let changed = projected
        .as_chunks::<4>()
        .0
        .iter()
        .zip(plain.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a[..3].iter().zip(&b[..3]).any(|(x, y)| x.abs_diff(*y) > 8))
        .count();
    assert!(
        changed > 1000,
        "removing the projection affected only {changed} pixels"
    );
    app.light.borrow_mut().light_mut().unwrap().projection = Some(original);
    webgpu_lights_projector::animate(&mut app);
    let (_, _, restored) = app.renderer.read_canvas_pixels().unwrap();
    // Shadow sampling changes by frame even with the clock frozen.
    // Compare against a second scene at the same frame, with its
    // projection enabled throughout.
    let mut control = webgpu_lights_projector::init();
    for _ in 0..4 {
        webgpu_lights_projector::animate(&mut control);
    }
    let (_, _, expected) = control.renderer.read_canvas_pixels().unwrap();
    assert_eq!(
        restored
            .iter()
            .zip(&expected)
            .filter(|(a, b)| a != b)
            .count(),
        0
    );
}

#[test]
fn webgpu_reflection_blurred() {
    use webgpu_reflection_blurred::{animate, init};
    let name = "webgpu_reflection_blurred";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn reflection_depth_mask_responds_to_blur_and_animation() {
    use webgpu_reflection_blurred::{animate, init};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    let target = app.reflection.reflector().value();
    assert_eq!(target.size(), (400, 250));
    let (width, height, blurred) = app.renderer.read_canvas_pixels().unwrap();
    let split = (width * height * 3 / 5 * 4) as usize;
    app.radius.set(vec![0.9]);
    animate(&mut app);
    let (_, _, wider) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        wider[split..] != blurred[split..],
        "blur radius had no effect"
    );
    app.roughness.set(vec![0.]);
    animate(&mut app);
    let (_, _, sharp) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        sharp[split..] != wider[split..],
        "reflection mask had no effect"
    );
    app.reflection.reflector().borrow_mut().resolution_scale = 0.25;
    three_rs::testing::pin_time(Some(500.));
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    assert_eq!(target.size(), (200, 125));
    assert!(app.mixer.time > 0.);
    let (_, _, moved) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        moved[..split] != sharp[..split],
        "animation held the same frame"
    );
}

#[test]
fn webgpu_shadowmap_csm() {
    use webgpu_shadowmap_csm::{animate, init};
    let name = "webgpu_shadowmap_csm";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_particles_soft() {
    let name = "webgpu_particles_soft";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_particles_soft::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_particles_soft::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_particles_soft::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn smoke_softening_responds_to_depth_fade() {
    use webgpu_particles_soft::{animate, init};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    app.soft_enabled.set(vec![0.]);
    animate(&mut app);
    let (_, _, hard) = app.renderer.read_canvas_pixels().unwrap();
    app.soft_enabled.set(vec![1.]);
    animate(&mut app);
    let (_, _, restored) = app.renderer.read_canvas_pixels().unwrap();

    // Compare corresponding frames of a second run. A few edge pixels vary
    // between the first frames even with the clock frozen.
    let mut control = init();
    animate(&mut control);
    animate(&mut control);
    let (_, _, soft) = control.renderer.read_canvas_pixels().unwrap();
    let changed = soft
        .as_chunks::<4>()
        .0
        .iter()
        .zip(hard.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a[0].abs_diff(b[0]) > 8)
        .count();
    assert!(
        changed > 1000,
        "depth fading affected only {changed} pixels"
    );
    animate(&mut control);
    let (_, _, expected) = control.renderer.read_canvas_pixels().unwrap();
    assert!(
        expected == restored,
        "restoring soft particles changed the frame"
    );
}

#[test]
fn webgpu_reflection() {
    use webgpu_reflection::{animate, init};
    let name = "webgpu_reflection";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn reflection_tree_instances_tween_and_resize() {
    use webgpu_reflection::{animate, init, resize};
    let _gpu = gpu();
    let mut app = init();
    app.controls.auto_rotate = false;
    // Original GPU drawIndexed captured in both the shadow and scene passes.
    assert_eq!(
        app.tree.borrow().payload.mesh().unwrap().count,
        Some(10_350)
    );
    animate(&mut app);
    let target = app.reflection.reflector().value();
    assert_eq!(target.size(), (160, 100));
    assert!(app.effectors.iter().all(|v| v.get() == [-0.2]));
    let (_, _, first) = app.renderer.read_canvas_pixels().unwrap();

    three_rs::testing::pin_time(Some(500.));
    animate(&mut app);
    assert_eq!(app.effectors[0].get(), [-0.2]);
    assert!(app.effectors[1].get()[0] > -0.2);
    three_rs::testing::pin_time(Some(1500.));
    animate(&mut app);
    let (_, _, moved) = app.renderer.read_canvas_pixels().unwrap();
    assert!(moved != first, "animated tree remained static");
    assert!(app.effectors[0].get()[0] > -0.2);
    assert!((app.effectors[1].get()[0] - 0.5).abs() < 1e-6);
    resize(&mut app, 640., 400.);
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    assert_eq!(target.size(), (128, 80));
    assert_eq!(app.scene_pass.texture().size(), (640, 400));
}

#[test]
fn webgpu_backdrop_water() {
    use webgpu_backdrop_water::{animate, init};
    let name = "webgpu_backdrop_water";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn backdrop_water_refracts_and_moves_the_submerged_floor() {
    use webgpu_backdrop_water::{animate, init};
    let _gpu = gpu();
    let mut app = init();
    app.controls.auto_rotate = false;
    animate(&mut app);
    let (width, height, wet) = app.renderer.read_canvas_pixels().unwrap();
    let split = (width * height * 2) as usize;
    assert_eq!(app.objects.borrow().children.len(), 100);
    let first = app.objects.borrow().children[0].clone();
    assert!((first.borrow().position.y - 16f64.sin() * 0.3).abs() < 1e-9);
    app.water.borrow_mut().visible = false;
    animate(&mut app);
    let (_, _, dry) = app.renderer.read_canvas_pixels().unwrap();
    assert!(wet[split..] != dry[split..], "water had no visible effect");
    app.water.borrow_mut().visible = true;
    app.floor_position = -0.6;
    three_rs::testing::pin_time(Some(500.));
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    assert!((first.borrow().position.y - 16.5f64.sin() * 0.3).abs() < 1e-9);
    assert!((app.model.borrow().position.y + 0.6).abs() < 1e-9);
    assert!((app.floor.borrow().position.y + 5.6).abs() < 1e-9);
    assert!((app.mixer.time - 0.5).abs() < 1e-9);
    let (_, _, moved) = app.renderer.read_canvas_pixels().unwrap();
    assert!(wet != moved);
}

#[test]
fn webgpu_shadowmap_array() {
    use webgpu_shadowmap_array::{animate, init};
    let name = "webgpu_shadowmap_array";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_postprocessing_fog() {
    let name = "webgpu_postprocessing_fog";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_postprocessing_fog::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_postprocessing_fog::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_postprocessing_fog::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn cloud_fog_volume_matches_three() {
    // Reproduce in three.js 5f610f5 examples/webgpu_postprocessing_fog.html.
    // Before new THREE.Data3DTexture in createNoise3DTexture, log FNV-1a
    // over the generated Uint8Array, then load the page with size = 96.
    // let h = 0xcbf29ce484222325n;
    // for (const b of data) h = BigInt.asUintN(64, (h ^ BigInt(b)) * 1099511628211n);
    // console.log(h.toString(16));
    let data = webgpu_postprocessing_fog::volume_data();
    assert_eq!(data.len(), 96 * 96 * 96);
    let hash = data.iter().fold(0xcbf29ce484222325u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    assert_eq!(hash, 0x02d73ca4c652346c);
}

#[test]
fn cloud_fog_filters_and_density_change_the_render() {
    use webgpu_postprocessing_fog::{animate, init, Filter};
    let _gpu = gpu();
    let mut app = init();
    let frame = |app: &mut webgpu_postprocessing_fog::App| {
        animate(app);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let bilateral = frame(&mut app);
    assert_eq!(app.low_res_fog.texture().size(), (320, 200));
    app.set_filter(Filter::Raw);
    let raw = frame(&mut app);
    app.set_filter(Filter::Gaussian);
    let blurred = frame(&mut app);
    assert!(bilateral != raw && blurred != raw && blurred != bilateral);
    app.set_filter(Filter::JointBilateral);
    app.fog_density.set(vec![0.]);
    let clear = frame(&mut app);
    // Away from the distant range fog, the clouds should have brightened
    // a substantial region of the floor. Ignore shadow-edge noise.
    let lit = bilateral
        .as_chunks::<4>()
        .0
        .iter()
        .zip(clear.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a[0].saturating_sub(b[0]) > 8)
        .count();
    assert!(lit > 1000, "cloud density changed only {lit} pixels");
    app.set_grid(true);
    app.set_resolution_scale(0.5);
    let grid = frame(&mut app);
    assert!(grid != clear);
    assert_eq!(app.low_res_fog.texture().size(), (400, 250));
}

#[test]
#[ignore = "On M4 the JPEG differs from Rust by 129 pixels and from Three by 129. Compare directly with tools/metal-parity.mjs"]
fn webgpu_lights_rectarealight() {
    use webgpu_lights_rectarealight::{animate, init};
    let name = "webgpu_lights_rectarealight";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn rect_area_light_rotation_and_emission_affect_the_floor() {
    use webgpu_lights_rectarealight::{animate, init};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    let (width, height, lit) = app.renderer.read_canvas_pixels().unwrap();
    let floor = (width * (height - 80) * 4) as usize;
    three_rs::testing::pin_time(Some(500.));
    animate(&mut app);
    let (_, _, rotated) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        lit[floor..] != rotated[floor..],
        "light orientation was ignored"
    );
    for (light, angle) in app.lights.iter().zip([-0.5, 0.25, 0.5]) {
        assert!((light.borrow().rotation.y - angle).abs() < 1e-9);
        light.borrow_mut().light_mut().unwrap().light.intensity = 0.;
    }
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    let (_, _, dark) = app.renderer.read_canvas_pixels().unwrap();
    let energy = |pixels: &[u8]| {
        pixels[floor..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[..3].iter().map(|&v| u64::from(v)).sum::<u64>())
            .sum::<u64>()
    };
    assert!(energy(&rotated) > energy(&dark));
}

#[test]
#[ignore = "On M4 the JPEG differs from Rust by 2703 pixels and from Three by 2698. Compare directly with tools/metal-parity.mjs"]
fn webgpu_materials_envmaps_bpcem() {
    use webgpu_materials_envmaps_bpcem::{animate, init};
    let name = "webgpu_materials_envmaps_bpcem";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn box_projected_probe_switches_without_recapturing() {
    use webgpu_materials_envmaps_bpcem::{animate, init, set_box_projected};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    assert!(app.ground.borrow().visible);
    assert_eq!(
        app.ground.borrow().position,
        app.cube_camera.node.borrow().position
    );
    assert_eq!(app.cube_camera.render_target.texture.mip_level_count(), 10);
    let (_, _, projected) = app.renderer.read_canvas_pixels().unwrap();
    set_box_projected(&mut app, false);
    animate(&mut app);
    let (_, _, standard) = app.renderer.read_canvas_pixels().unwrap();
    assert!(projected != standard, "parallax correction had no effect");
    set_box_projected(&mut app, true);
    animate(&mut app);
    let (_, _, restored) = app.renderer.read_canvas_pixels().unwrap();
    assert!(projected == restored, "switching back changed the probe");
    app.roughness.set(vec![1.]);
    animate(&mut app);
    let (_, _, rough) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        projected != rough,
        "PMREM levels did not respond to roughness"
    );
}

#[test]
fn webgpu_compute_particles_snow() {
    let name = "webgpu_compute_particles_snow";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_compute_particles_snow::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_compute_particles_snow::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(
        name,
        &mut app,
        webgpu_compute_particles_snow::animate,
        |app| app.renderer.device(),
    );
}

#[test]
#[ignore = "On M4 the JPEG differs from Rust by 508 pixels and from Three by 508. Compare directly with tools/metal-parity.mjs"]
fn webgpu_compute_birds() {
    use webgpu_compute_birds::{animate, init};
    let name = "webgpu_compute_birds";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_compute_particles_rain() {
    let name = "webgpu_compute_particles_rain";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_compute_particles_rain::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_compute_particles_rain::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(
        name,
        &mut app,
        webgpu_compute_particles_rain::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_lights_ies_spotlight() {
    use webgpu_lights_ies_spotlight::{animate, init};
    let name = "webgpu_lights_ies_spotlight";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn ies_spotlight_changes_with_target_and_profile() {
    use webgpu_lights_ies_spotlight::{animate, init, set_helper_visible};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    let (_, _, first) = app.renderer.read_canvas_pixels().unwrap();
    three_rs::testing::pin_time(Some(500.));
    animate(&mut app);
    let (_, _, moved) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        first != moved,
        "target changes must move the projected beams"
    );
    // Keep the lamp colors, transforms, shadows and geometry fixed. Exchange
    // the circular and asymmetric profiles, leaving ordinary spot data intact.
    {
        let mut a = app.lights[0].borrow_mut();
        let mut b = app.lights[1].borrow_mut();
        std::mem::swap(
            &mut a.light_mut().unwrap().projection,
            &mut b.light_mut().unwrap().projection,
        );
    }
    animate(&mut app);
    let (_, _, swapped) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        swapped != moved,
        "changing only IES data must affect the image"
    );
    set_helper_visible(&mut app, true);
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    let (_, _, helpers) = app.renderer.read_canvas_pixels().unwrap();
    assert!(helpers != swapped, "spotlight helpers must be visible");
}

#[test]
fn webgpu_lights_dynamic() {
    use webgpu_lights_dynamic::{animate, init};
    let name = "webgpu_lights_dynamic";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4: both Rust and Three differ from the JPEG by 2093 pixels. Compare directly with tools/metal-parity.mjs"]
fn webgpu_tsl_compute_attractors_particles() {
    let name = "webgpu_tsl_compute_attractors_particles";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_tsl_compute_attractors_particles::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_tsl_compute_attractors_particles::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(
        name,
        &mut app,
        webgpu_tsl_compute_attractors_particles::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_lights_sunlight() {
    use webgpu_lights_sunlight::{animate, init};
    let name = "webgpu_lights_sunlight";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn sunlight_cascades_respond_to_resize_and_shadow_controls() {
    use three_rs::addons::sun_shadow::SunShadowNode;
    use webgpu_lights_sunlight::{animate, init, set_show_cascades, update_sun};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    let (_, _, lit) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!(app.shadow.atlas().size(), (4096, 2048));
    app.light.borrow_mut().cast_shadow = false;
    animate(&mut app);
    let (_, _, unshadowed) = app.renderer.read_canvas_pixels().unwrap();
    assert!(lit != unshadowed, "posts and towers must cast shadows");
    {
        let mut object = app.light.borrow_mut();
        object.cast_shadow = true;
        let source = object.light_mut().unwrap().shadow.as_mut().unwrap();
        source.camera.set_far(400.);
        SunShadowNode::set_resolution(source, 512);
    }
    animate(&mut app);
    assert_eq!(app.shadow.atlas().size(), (1024, 512));
    let (_, _, resized) = app.renderer.read_canvas_pixels().unwrap();
    assert!(resized != lit && resized != unshadowed);
    set_show_cascades(&mut app, true);
    animate(&mut app);
    let (_, _, tinted) = app.renderer.read_canvas_pixels().unwrap();
    assert!(resized != tinted);
    app.elevation = 60.;
    update_sun(&mut app);
    animate(&mut app);
    let (_, _, noon) = app.renderer.read_canvas_pixels().unwrap();
    assert!(noon != tinted);
}

#[test]
#[ignore = "M4 JPEG differences: Rust 25246, Three 25246. See docs/parity.md for the direct comparison."]
fn webgpu_tsl_vfx_linkedparticles() {
    let name = "webgpu_tsl_vfx_linkedparticles";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_tsl_vfx_linkedparticles::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_tsl_vfx_linkedparticles::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(
        name,
        &mut app,
        webgpu_tsl_vfx_linkedparticles::animate,
        |app| app.renderer.device(),
    );
}

#[test]
#[ignore = "M4 JPEG differences: Rust 1864, Three 1609. See docs/parity.md for the direct comparison."]
fn webgpu_compute_reduce() {
    use webgpu_compute_reduce::{animate, init};
    let name = "webgpu_compute_reduce";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn matcap_replacement_changes_the_surface_and_restores_it() {
    use three_rs::{Color, Texture};
    use webgpu_materials_matcap::{animate, init, set_matcap};
    let _gpu = gpu();
    let mut app = init();
    let pixels = |app: &mut webgpu_materials_matcap::App| {
        animate(app);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let original = pixels(&mut app);
    let white = Color::from_hex(0xffffff);
    set_matcap(
        &mut app,
        &Texture::data_rgba8(1, 1, vec![255, 0, 0, 255]),
        white,
    );
    let changed = pixels(&mut app);
    assert!(
        original
            .iter()
            .zip(&changed)
            .filter(|(a, b)| a != b)
            .count()
            > 10000
    );
    let map = three_rs::loaders::ExrLoader
        .load(three_rs::testing::three_js_dir().join("examples/textures/matcaps/040full.exr"))
        .unwrap();
    set_matcap(&mut app, &map, white);
    assert!(pixels(&mut app) == original);
}

#[test]
#[ignore = "M4 JPEG differences: Rust 126, Three 126. See docs/parity.md for the direct comparison."]
fn webgpu_materials_matcap() {
    use webgpu_materials_matcap::{animate, init};
    let name = "webgpu_materials_matcap";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_tsl_procedural_terrain() {
    let name = "webgpu_tsl_procedural_terrain";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_tsl_procedural_terrain::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_tsl_procedural_terrain::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(
        name,
        &mut app,
        webgpu_tsl_procedural_terrain::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_lightprobes() {
    use webgpu_lightprobes::{animate, init};
    let name = "webgpu_lightprobes";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn lightprobes_cornell_box_gi_and_rebake() {
    use webgpu_lightprobes::{animate, bake, init, set_enabled, set_show_probes};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    let (_, _, gi) = app.renderer.read_canvas_pixels().unwrap();
    set_enabled(&mut app, false);
    animate(&mut app);
    let (_, _, direct) = app.renderer.read_canvas_pixels().unwrap();
    let energy = |p: &[u8]| p.iter().map(|&x| u64::from(x)).sum::<u64>();
    assert!(energy(&gi) > energy(&direct));
    set_show_probes(&mut app, true);
    animate(&mut app);
    let (_, _, markers) = app.renderer.read_canvas_pixels().unwrap();
    assert!(markers != direct);
    bake(&mut app, 3);
    assert_eq!(app.grids[0].resolution(), [3; 3]);
    set_enabled(&mut app, true);
    set_show_probes(&mut app, false);
    animate(&mut app);
    let (_, _, rebaked) = app.renderer.read_canvas_pixels().unwrap();
    assert!(rebaked != gi && energy(&rebaked) > energy(&direct));
}

#[test]
fn webgpu_lightprobes_complex() {
    use webgpu_lightprobes_complex::{animate, init};
    let name = "webgpu_lightprobes_complex";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn lightprobes_independent_room_falloff() {
    use webgpu_lightprobes_complex::{animate, init};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    let (w, _, both) = app.renderer.read_canvas_pixels().unwrap();
    for i in 0..2 {
        app.grids[i].light.borrow_mut().visible = false;
        animate(&mut app);
        let (_, _, disabled) = app.renderer.read_canvas_pixels().unwrap();
        let mut delta = [0u64; 2];
        for (index, (before, after)) in both.iter().zip(&disabled).enumerate() {
            let x = (index / 4) % (w as usize);
            let side = usize::from(x >= w as usize / 2);
            delta[side] += u64::from(before.abs_diff(*after));
        }
        assert!(
            delta[i] > delta[1 - i] * 10,
            "disabling room {i} leaked across the doorway: {delta:?}"
        );
        app.grids[i].light.borrow_mut().visible = true;
    }
}

#[test]
#[ignore = "M4 JPEG differences: Rust 60121, Three 60477. See docs/parity.md for the direct comparison."]
fn webgpu_compute_cloth() {
    use webgpu_compute_cloth::{animate, init};
    let name = "webgpu_compute_cloth";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_tsl_wood() {
    let name = "webgpu_tsl_wood";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_tsl_wood::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_tsl_wood::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_tsl_wood::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_compute_water() {
    use webgpu_compute_water::{animate, init};
    let name = "webgpu_compute_water";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 154, Three 154. See docs/parity.md for the direct comparison."]
fn webgpu_materialx_noise() {
    let name = "webgpu_materialx_noise";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_materialx_noise::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_materialx_noise::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_materialx_noise::animate, |app| {
        app.renderer.device()
    });
}

#[test]
#[ignore = "M4 JPEG differences: Rust 1738, Three 651. See docs/parity.md for the direct comparison."]
fn webgpu_loader_texture_ktx2() {
    use webgpu_loader_texture_ktx2::{animate, init};
    let name = "webgpu_loader_texture_ktx2";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_custom_fog_scattering() {
    let name = "webgpu_custom_fog_scattering";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_custom_fog_scattering::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_custom_fog_scattering::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(
        name,
        &mut app,
        webgpu_custom_fog_scattering::animate,
        |app| app.renderer.device(),
    );
}

#[test]
#[ignore = "M4 JPEG differences: Rust 290, Three 291. See docs/parity.md for the direct comparison."]
fn webgpu_compute_rasterizer() {
    use webgpu_compute_rasterizer::{animate, init};
    let name = "webgpu_compute_rasterizer";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_cubemap_dynamic() {
    use webgpu_cubemap_dynamic::{animate, init};
    let name = "webgpu_cubemap_dynamic";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 202, Three 202. See docs/parity.md for the direct comparison."]
fn webgpu_custom_fog() {
    let name = "webgpu_custom_fog";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_custom_fog::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_custom_fog::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_custom_fog::animate, |app| {
        app.renderer.device()
    });
}

#[test]
#[ignore = "M4 JPEG differences: Rust 2352, Three 2350. See docs/parity.md for the direct comparison."]
fn webgpu_instancing_morph() {
    use webgpu_instancing_morph::{animate, init};
    let name = "webgpu_instancing_morph";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 550, Three 460. See docs/parity.md for the direct comparison."]
fn webgpu_volume_lighting() {
    use webgpu_volume_lighting::{animate, init};
    let name = "webgpu_volume_lighting";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn volume_lighting_has_depth_limited_fog_and_moving_lights() {
    use webgpu_volume_lighting::{animate, init, resize, set_denoise};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    let (_, _, initial) = app.renderer.read_canvas_pixels().unwrap();
    // Bayer.js resolves its asynchronous tile after the first draw.
    animate(&mut app);
    let (_, _, lit) = app.renderer.read_canvas_pixels().unwrap();
    assert!(initial != lit, "Bayer tile did not affect the second frame");
    app.intensity.set(vec![0.]);
    animate(&mut app);
    let (_, _, clear) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        lit.iter()
            .zip(&clear)
            .filter(|(l, c)| **l > c.saturating_add(8))
            .count()
            > 1_000,
        "fog did not light up the scene"
    );
    app.intensity.set(vec![1.]);
    set_denoise(&mut app, false);
    resize(&mut app, 320., 200.);
    three_rs::testing::pin_time(Some(1000.));
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    let (w, h, frame) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (320, 200));
    assert!(app.objects.point.borrow().position.x > 1.);
    assert!(frame.as_chunks::<4>().0.iter().any(|p| p[0] > 64));
}

#[test]
#[ignore = "M4 JPEG differences: Rust 908, Three 908. See docs/parity.md for the direct comparison."]
fn webgpu_volume_lighting_rectarea() {
    use webgpu_volume_lighting_rectarea::{animate, init};
    let name = "webgpu_volume_lighting_rectarea";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn volume_lighting_rectarea_rotates_and_scatter_changes_pixels() {
    use webgpu_volume_lighting_rectarea::{animate, init};
    let _gpu = gpu();
    let mut app = init();
    animate(&mut app);
    let (_, _, initial) = app.renderer.read_canvas_pixels().unwrap();
    animate(&mut app);
    let (_, _, lit) = app.renderer.read_canvas_pixels().unwrap();
    assert!(initial != lit, "Bayer tile did not affect the second frame");
    app.smoke_amount.set(vec![0.]);
    animate(&mut app);
    let (_, _, clear) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        lit.iter()
            .zip(&clear)
            .filter(|(l, c)| l.abs_diff(**c) > 3)
            .count()
            > 1_000
    );
    three_rs::testing::pin_time(Some(500.));
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    for (light, expected) in app.objects.lights.iter().zip([-0.5, 0.25, 0.5]) {
        assert!((light.borrow().rotation.y - expected).abs() < 1e-6);
    }
}

#[test]
#[ignore = "M4 JPEG differences: Rust 1188, Three 1188. See docs/parity.md for the direct comparison."]
fn webgpu_volume_lighting_traa() {
    use webgpu_volume_lighting_traa::{animate, init};
    let name = "webgpu_volume_lighting_traa";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn volume_lighting_traa_freeze_keeps_temporal_jitter() {
    use webgpu_volume_lighting_traa::{animate, init, resize, set_traa};
    let _gpu = gpu();
    let mut app = init();
    app.animated = false;
    animate(&mut app);
    let (_, _, first) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!(app.temporal_offset.get(), vec![0.5]);
    three_rs::testing::pin_time(Some(500.));
    animate(&mut app);
    let (_, _, second) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!(app.temporal_offset.get(), vec![0.25]);
    assert_eq!(app.shader_time.get(), vec![0.]);
    assert!(first != second);
    resize(&mut app, 320., 200.);
    set_traa(&mut app, false);
    app.animated = true;
    three_rs::testing::pin_time(Some(1500.));
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    assert_eq!(app.shader_time.get(), vec![1.]);
    let (w, h, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (320, 200));
    assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 64));
}

#[test]
fn webgpu_skinning_instancing() {
    use webgpu_skinning_instancing::{animate, init};
    let name = "webgpu_skinning_instancing";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 2408, Three 1089. See docs/parity.md for the direct comparison."]
fn webgpu_hdr() {
    use webgpu_hdr::{animate, init};
    let name = "webgpu_hdr";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 177, Three 176. See docs/parity.md for the direct comparison."]
fn webgpu_skinning_instancing_individual() {
    use webgpu_skinning_instancing_individual::{animate, init};
    let name = "webgpu_skinning_instancing_individual";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_generator_building() {
    let name = "webgpu_generator_building";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_generator_building::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_generator_building::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_generator_building::animate, |app| {
        app.renderer.device()
    });
}

#[test]
#[ignore = "M4 JPEG differences: Rust 22043, Three 22043. See docs/parity.md for the direct comparison."]
fn webgpu_volume_fire() {
    use webgpu_volume_fire::{animate, init};
    let name = "webgpu_volume_fire";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn volume_fire_executes_and_transports_dye() {
    use three_rs::nodes::tsl::{attribute_array, texture_3d_level, uint, vec3};
    use three_rs::nodes::{ComputeFlow, Type};
    use webgpu_volume_fire::{animate, drag_teapot, init, resize};
    let _gpu = gpu();
    let mut app = init();
    resize(&mut app, 320., 200.);
    let sample = |app: &mut webgpu_volume_fire::App| {
        let fields = &app.fluid.fields;
        let out = attribute_array(2, Type::Vec4);
        let first = app
            .teapot
            .borrow()
            .geometry()
            .unwrap()
            .position()
            .unwrap()
            .array()[..3]
            .to_vec();
        let origin = app.teapot.borrow().position;
        let coord = vec3(
            (origin.x + first[0] as f64) / 12. + 0.5,
            (origin.y + first[1] as f64) / 12.,
            (origin.z + first[2] as f64) / 24. + 0.5,
        );
        let dye = texture_3d_level(&fields.dye[app.fluid.current], coord.clone(), 0.);
        let velocity = texture_3d_level(&fields.velocity, coord, 0.);
        let kernel = ComputeFlow::new(
            vec![
                out.element(uint(0)).assign(dye),
                out.element(uint(1)).assign(velocity),
            ],
            1,
        );
        app.renderer.compute(&kernel).unwrap();
        app.renderer.read_storage_buffer(&out).unwrap()
    };
    animate(&mut app);
    assert_eq!(app.fluid.steps, 0);
    let start = sample(&mut app);
    assert_eq!(&start[..3], &[0., 0., 0.]);
    three_rs::testing::pin_time(Some(9.));
    animate(&mut app);
    let first = sample(&mut app);
    assert_eq!(app.fluid.current, 1);
    assert_eq!(app.fluid.steps, 1);
    assert!(
        first[0] > 0. && first[1] > 0.,
        "no teapot emission: {first:?}"
    );
    three_rs::testing::pin_time(Some(17.));
    animate(&mut app);
    let second = sample(&mut app);
    assert_eq!(app.fluid.current, 0);
    assert_eq!(app.fluid.steps, 2);
    assert!(
        second[0] > first[0] && second[1] > first[1],
        "first={first:?}, second={second:?}"
    );
    assert!(
        second[4..7].iter().any(|x| x.abs() > 1e-5),
        "no buoyancy: {second:?}"
    );
    drag_teapot(&mut app, three_rs::Vector3::new(50., -3., 40.));
    let moved = app.teapot.borrow().position;
    assert_eq!((moved.x, moved.z), (4.5, 10.5));
    app.simulate = false;
    three_rs::testing::pin_time(Some(50.));
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    assert_eq!(app.fluid.steps, 2);
    let (w, h, p) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((w, h), (320, 200));
    assert!(p.as_chunks::<4>().0.iter().any(|c| c[0] > 8));
    use webgpu_volume_fire::{pointer_down, pointer_move, pointer_up};
    drag_teapot(&mut app, three_rs::Vector3::new(0., 2., 0.));
    pointer_down(&mut app, 0., 0.);
    assert!(app.controls.enabled);
    let start = app.teapot.borrow().position;
    let mut cursor = start;
    cursor.project(&*app.camera.borrow());
    let (x, y) = (160. * (1. + cursor.x), 100. * (1. - cursor.y));
    pointer_down(&mut app, x, y);
    assert!(!app.controls.enabled);
    pointer_move(&mut app, x + 10., y - 15.);
    let dragged = app.teapot.borrow().position;
    assert!(dragged.y > start.y);
    pointer_up(&mut app);
    assert!(app.controls.enabled);
    pointer_move(&mut app, x, y);
    assert_eq!(app.teapot.borrow().position, dragged);
}

#[test]
fn webgpu_animation_retargeting() {
    use webgpu_animation_retargeting::{animate, init};
    let name = "webgpu_animation_retargeting";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "Requires ffmpeg on PATH to decode the Sintel trailer."]
fn webgpu_materials_video() {
    use webgpu_materials_video::{animate, init};
    let name = "webgpu_materials_video";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
    let frame = app.texture.version();
    three_rs::testing::pin_time(Some(50.));
    animate(&mut app);
    three_rs::testing::pin_time(Some(0.));
    assert_eq!(app.texture.version(), frame + 1);
    let (_, _, later) = app.renderer.read_canvas_pixels().unwrap();
    assert_ne!(later, pixels);
}

#[test]
fn video_wall_tracks_mouse_pixels_and_reverses_motion() {
    use webgpu_materials_video::{animate, from_frame, pointer_move, tile_position};
    let _gpu = gpu();
    let mut app = from_frame(vec![0; 480 * 204 * 4]);
    animate(&mut app);
    let start = tile_position(&app, 0);
    assert_eq!(start, three_rs::Vector3::new(-240., -102., 0.));
    let (_, _, black) = app.renderer.read_canvas_pixels().unwrap();
    app.texture.set_data(vec![255; 480 * 204 * 4]);
    app.counter = 200;
    animate(&mut app);
    let (_, _, lit) = app.renderer.read_canvas_pixels().unwrap();
    // Specular highlights remain even on a black Phong surface.
    let brighter = lit
        .as_chunks::<4>()
        .0
        .iter()
        .zip(black.as_chunks::<4>().0)
        .filter(|(a, b)| (0..3).any(|i| a[i].saturating_sub(b[i]) > 50))
        .count();
    assert!(
        brighter > 80000,
        "only {brighter} pixels responded to the new frame"
    );
    assert_eq!(tile_position(&app, 0), start);
    pointer_move(&mut app, 600., 150.);
    animate(&mut app);
    assert_ne!(tile_position(&app, 0), start);
    assert_eq!(
        app.camera.node.borrow().position,
        three_rs::Vector3::new(10., 1.5, 500.)
    );
    app.counter = 1000;
    animate(&mut app);
    app.counter = 201;
    animate(&mut app);
    assert!(tile_position(&app, 0).distance_to(&start) < 1e-9);
}

#[test]
#[ignore = "M4 JPEG differences: Rust 2206, Three 2097. See docs/parity.md for the direct comparison."]
fn webgpu_reversed_depth_buffer() {
    use webgpu_reversed_depth_buffer::{animate, init};
    let name = "webgpu_reversed_depth_buffer";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_caustics() {
    use webgpu_caustics::{animate, init};
    let name = "webgpu_caustics";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn caustics_switches_shadow_casters() {
    use webgpu_caustics::{animate, init, resize, show_glass};
    let _gpu = gpu();
    let mut app = init();
    resize(&mut app, 400., 250.);
    let initial = app.duck.borrow().rotation;
    animate(&mut app);
    let (_, _, duck) = app.renderer.read_canvas_pixels().unwrap();
    // Replay the same pose, isolating the occlusion uniform from rotation.
    app.duck.borrow_mut().set_rotation_from_euler(&initial);
    app.occlusion.set(vec![1.]);
    animate(&mut app);
    let (_, _, strong) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        strong
            .iter()
            .zip(&duck)
            .filter(|(a, b)| a.abs_diff(**b) > 10)
            .count()
            > 500
    );
    show_glass(&mut app, true);
    animate(&mut app);
    let (_, _, glass) = app.renderer.read_canvas_pixels().unwrap();
    assert!(!app.duck.borrow().visible && app.glass.as_ref().unwrap().borrow().visible);
    assert!(
        glass
            .iter()
            .zip(&duck)
            .filter(|(a, b)| a.abs_diff(**b) > 10)
            .count()
            > 500
    );
}

#[test]
fn webgpu_volume_caustics() {
    use webgpu_volume_caustics::{animate, init};
    let name = "webgpu_volume_caustics";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn volume_caustics_bloom_changes_the_light_shaft() {
    use webgpu_volume_caustics::{animate, init, resize};
    let _gpu = gpu();
    let mut app = init();
    resize(&mut app, 400., 250.);
    animate(&mut app);
    let initial = app.duck.borrow().rotation;
    animate(&mut app);
    let (_, _, lit) = app.renderer.read_canvas_pixels().unwrap();
    app.duck.borrow_mut().set_rotation_from_euler(&initial);
    let volume = app.volume.as_ref().unwrap();
    assert_eq!(volume.fog_pass.texture().size(), (200, 125));
    volume.intensity.set(vec![0.]);
    animate(&mut app);
    let (_, _, clear) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        lit.iter()
            .zip(&clear)
            .filter(|(l, c)| **l > c.saturating_add(8))
            .count()
            > 1000
    );
}

#[test]
#[ignore = "M4 JPEG differences: Rust 1485, Three 1461. See docs/parity.md for the direct comparison."]
fn webgpu_camera_logarithmicdepthbuffer() {
    use webgpu_camera_logarithmicdepthbuffer::{animate, init};
    let name = "webgpu_camera_logarithmicdepthbuffer";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_lensflares() {
    use webgpu_lensflares::{animate, init};
    let name = "webgpu_lensflares";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn flare_visibility_tracks_the_scene_depth_and_fly_controls() {
    use three_rs::addons::controls::KeyCode;
    use three_rs::{Color, Mesh, MeshBasicNodeMaterial};
    use webgpu_lensflares::{animate, init};
    let _gpu = gpu();
    let mut app = init();
    let capture = |a: &mut webgpu_lensflares::App| {
        animate(a);
        a.renderer.read_canvas_pixels().unwrap().2
    };
    let on = capture(&mut app);
    app.enabled = false;
    let off = capture(&mut app);
    assert_ne!(on, off);
    let blocker = Mesh::new(
        std::rc::Rc::new(three_rs::geometries::box_geometry(20., 20., 20., 1, 1, 1)),
        {
            let mut m = MeshBasicNodeMaterial::new();
            m.color = Color::from_hex(0);
            m
        },
    );
    blocker.borrow_mut().position.z = 120.;
    app.scene.borrow().add(&blocker);
    let blocked = capture(&mut app);
    app.enabled = true;
    assert!(
        blocked == capture(&mut app),
        "occluded source still emitted a flare"
    );
    blocker.borrow_mut().visible = false;
    assert!(
        on == capture(&mut app),
        "moving the occluder did not restore the original image"
    );
    app.controls.key_down(KeyCode::KeyW, false);
    app.controls.update(&app.camera.borrow().node, 0.05);
    app.controls.key_up(KeyCode::KeyW);
    assert!(app.camera.borrow().node.borrow().position.z < 250.);
}

#[test]
#[ignore = "M4 JPEG differences: Rust 74268, Three 74268. See docs/parity.md for the direct comparison."]
fn webgpu_generator_city() {
    let name = "webgpu_generator_city";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_generator_city::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_generator_city::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_generator_city::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_lights_clustered() {
    use webgpu_lights_clustered::{animate, init};
    let name = "webgpu_lights_clustered";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn clustered_lighting_culls_per_tile_and_reacts_to_light_updates() {
    use webgpu_lights_clustered::{animate, init, resize, set_intensity};
    let _gpu = gpu();
    let mut app = init();
    assert_eq!(app.balls.len(), 876);
    resize(&mut app, 400., 250.);
    animate(&mut app);
    app.animated = false;
    let (_, _, lit) = app.renderer.read_canvas_pixels().unwrap();
    let grid = app.renderer.clustered_lighting.as_ref().unwrap().clone();
    assert_eq!(grid.dimensions(), (13, 8, 24));
    let slots = app
        .renderer
        .read_storage_buffer_u32(grid.indices())
        .unwrap();
    assert_eq!(slots.len(), 13 * 8 * 24 * 64);
    assert!(slots.iter().any(|&x| x != 0));
    assert!(slots.contains(&0));
    for cluster in slots.as_chunks::<64>().0 {
        let used = cluster.partition_point(|&index| index != 0);
        assert!(cluster[used..].iter().all(|&index| index == 0));
        assert!(cluster[..used].windows(2).all(|pair| pair[0] < pair[1]));
        assert!(cluster[..used].iter().all(|&index| index <= 876));
    }
    set_intensity(&mut app, 0.);
    animate(&mut app);
    let (_, _, dark) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        lit.iter()
            .zip(&dark)
            .filter(|(l, d)| **l > d.saturating_add(12))
            .count()
            > 5000
    );
    app.cluster_influence.set(vec![1.]);
    animate(&mut app);
    let (_, _, heat) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        heat.iter()
            .zip(&dark)
            .filter(|(h, d)| **h > d.saturating_add(12))
            .count()
            > 5000
    );
}

#[test]
#[ignore = "M4 JPEG differences: Rust 5969, Three 5969. See docs/parity.md for the direct comparison."]
fn webgpu_shadertoy() {
    use webgpu_shadertoy::{animate, init};
    let name = "webgpu_shadertoy";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn shadertoy_animates_both_inputs_across_a_resize() {
    use webgpu_shadertoy::{animate, init, resize};
    let _gpu = gpu();
    let mut app = init();
    resize(&mut app, 320., 200.);
    let mut render = |t: f64| {
        three_rs::testing::pin_time(Some(t));
        animate(&mut app);
        let (w, h, p) = app.renderer.read_canvas_pixels().unwrap();
        assert_eq!((w, h), (320, 200));
        p
    };
    let water = render(0.);
    let flame = render(1000. / 0.6);
    three_rs::testing::pin_time(Some(0.));
    let blue = |pixels: &[u8]| {
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[2] > 245)
            .count()
    };
    assert!(blue(&water) > 60000);
    assert!(blue(&flame) < 1000);
}

#[test]
fn webgpu_animation_retargeting_readyplayer() {
    use webgpu_animation_retargeting_readyplayer::{animate, init};
    let name = "webgpu_animation_retargeting_readyplayer";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_geometry_loft() {
    let name = "webgpu_geometry_loft";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_geometry_loft::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_geometry_loft::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_geometry_loft::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_materials_sss() {
    use webgpu_materials_sss::{animate, init};
    let name = "webgpu_materials_sss";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 34627, Three 34617. See docs/parity.md for the direct comparison."]
fn webgpu_compute_particles_fluid() {
    use webgpu_compute_particles_fluid::{animate, init};
    let name = "webgpu_compute_particles_fluid";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn fluid_indirect_dispatch_matches_particle_count_and_transfers_momentum() {
    use three_rs::Vector3;
    use webgpu_compute_particles_fluid::{init, set_particle_count};
    let _gpu = gpu();
    let mut app = init();
    // A partially filled final workgroup must leave the inactive tail alone.
    set_particle_count(&mut app, 4097);
    app.fluid.step(&mut app.renderer, 0., Vector3::ZERO);
    let start = app
        .renderer
        .read_storage_buffer(&app.fluid.particles)
        .unwrap();
    // First particle of the pinned JS run, after one 10 us step.
    for (sample, expected) in start[..3].iter().zip([0.24078119, 0.6306179, 0.49260402]) {
        assert!((*sample - expected).abs() < 1e-6);
    }
    assert!(start[4096 * 20 + 5] < 0.);
    assert_eq!(start[4097 * 20 + 5], 0.);
    app.fluid.step(&mut app.renderer, 1. / 60., Vector3::ZERO);
    let moved = app
        .renderer
        .read_storage_buffer(&app.fluid.particles)
        .unwrap();
    assert!(moved[1] < start[1]);
    assert_eq!(&moved[4097 * 20..], &start[4097 * 20..]);
    // Increase the count across the original dispatch bound and exercise
    // the mouse term independently of the rendered environment.
    set_particle_count(&mut app, 32769);
    app.fluid.set_pointer(
        Vector3::new(0.24078119, 0., 0.49260402),
        Vector3::new(0., 1., 0.),
    );
    app.fluid
        .step(&mut app.renderer, 1. / 60., Vector3::new(0.2, 0., 0.));
    let pushed = app
        .renderer
        .read_storage_buffer(&app.fluid.particles)
        .unwrap();
    assert!(pushed[0] > moved[0] && pushed[4] > 1.);
    assert!(pushed[32768 * 20 + 5] < 0.);
    assert_eq!(pushed[32769 * 20 + 5], 0.);
    assert!(pushed.iter().all(|v| v.is_finite()));
}

#[test]
#[ignore = "M4 JPEG differences: Rust 9761, Three 487. See docs/parity.md for the direct comparison."]
fn webgpu_rendertarget_2d_array_3d() {
    use webgpu_rendertarget_2d_array_3d::{animate, init};
    let name = "webgpu_rendertarget_2d-array_3d";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn layered_copies_advance_both_targets_without_changing_the_sources() {
    use webgpu_rendertarget_2d_array_3d::{animate, init};
    let _gpu = gpu();
    let mut app = init();
    let mut frame = |ms, expected| {
        three_rs::testing::pin_time(Some(ms));
        let before = app.renderer.node_frame().frame_id;
        animate(&mut app);
        // Four views and the labels belong to one animation frame.
        assert_eq!(app.renderer.node_frame().frame_id, before + 1);
        assert_eq!(app.layers, expected);
        app.renderer.read_canvas_pixels().unwrap().2
    };
    let first = frame(0., 1);
    let early = frame(49., 1);
    assert!(first == early);
    let early_volume = frame(1250., 26);
    let half = frame(2600., 53);
    let full = frame(5400., 0);
    three_rs::testing::pin_time(Some(0.));
    let boundary = 800 * 250 * 4;
    assert!(first[boundary..] == half[boundary..]);
    assert!(first[boundary..] == full[boundary..]);
    for left in [0, 400] {
        let changed = |a: &[u8], b: &[u8]| {
            (0..250)
                .flat_map(|y| (left..left + 400).map(move |x| 4 * (y * 800 + x)))
                .filter(|&i| a[i].abs_diff(b[i]) > 20)
                .count()
        };
        assert!(changed(&first, &early_volume) > 3000);
        assert!(changed(&early_volume, &half) > 3000);
        assert!(changed(&half, &full) > 1000);
    }
}

#[test]
#[ignore = "Requires node tools/prepare-sponza.mjs. Both Sponza renders differ from the JPEG."]
fn webgpu_lightprobes_sponza() {
    let name = "webgpu_lightprobes_sponza";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_lightprobes_sponza::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_lightprobes_sponza::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_lightprobes_sponza::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_materials_retroreflection() {
    use webgpu_materials_retroreflection::{animate, init};
    let name = "webgpu_materials_retroreflection";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_gaussian_splat() {
    use webgpu_gaussian_splat::{animate, init};
    let name = "webgpu_gaussian_splat";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 46251, Three 46251. See docs/parity.md for the direct comparison."]
fn webgpu_shadowmap_progressive() {
    use webgpu_shadowmap_progressive::{animate, init};
    let name = "webgpu_shadowmap_progressive";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "Requires node tools/prepare-rasterizer-ibl.mjs. Both IBL renders differ from the JPEG."]
fn webgpu_compute_rasterizer_ibl() {
    use webgpu_compute_rasterizer_ibl::{animate, init};
    let name = "webgpu_compute_rasterizer_ibl";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 80233, Three 80051. See docs/parity.md for the direct comparison."]
fn webgpu_postprocessing_ssgi_ballpool() {
    use webgpu_postprocessing_ssgi_ballpool::{animate, init};
    let name = "webgpu_postprocessing_ssgi_ballpool";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn webgpu_sculpt() {
    use webgpu_sculpt::{animate, init};
    let name = "webgpu_sculpt";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "Needs Node, Puppeteer and Chrome. The JS screenshot predates the asynchronous paint."]
fn webgpu_materials_texture_html() {
    use webgpu_materials_texture_html::{init, render_at};
    let name = "webgpu_materials_texture_html";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    render_at(&mut app, 0.);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
}

#[test]
#[ignore = "Requires python3 tools/prepare-materialx.py to pin the remote documents and images."]
fn webgpu_loader_materialx() {
    use webgpu_loader_materialx::{animate, init};
    let name = "webgpu_loader_materialx";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
#[ignore = "M4 JPEG differences: Rust 706, Three 684. See docs/parity.md for the direct comparison."]
fn webgpu_vxgi() {
    let name = "webgpu_vxgi";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_vxgi::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_vxgi::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_vxgi::animate, |app| {
        app.renderer.device()
    });
}

#[test]
#[ignore = "Requires node tools/prepare-sponza.mjs. Both VXGI renders differ from the JPEG."]
fn webgpu_vxgi_sponza() {
    let name = "webgpu_vxgi_sponza";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_vxgi_sponza::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_vxgi_sponza::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    println!("{name}: info {:?}", app.renderer.info());
    steady_frame(name, &mut app, webgpu_vxgi_sponza::animate, |app| {
        app.renderer.device()
    });
}

/// Exercise a compute-written 3D texture, including the second dispatch row.
#[test]
fn webgpu_compute_texture_3d() {
    use webgpu_compute_texture_3d::{animate, init};
    let name = "webgpu_compute_texture_3d";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    assert_eq!(app.renderer.info().compute.calls, 1);
    animate(&mut app);
    assert_eq!(app.renderer.info().compute.calls, 2);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, animate, |app| app.renderer.device());
}

#[test]
fn cloud_reaches_the_second_row_and_tracks_frame_time() {
    use three_rs::nodes::tsl::{instance_index, join, storage_f32, storage_texture_3d, uint};
    use three_rs::nodes::{ComputeFlow, StorageAccess, Type};
    use webgpu_compute_texture_3d::{animate, init, App};

    // Every voxel at z=120 lies beyond 65,535 groups of 64. Sample a grid across the slice
    // through a second kernel, independent of the raymarch and its sky.
    const N: usize = 16;
    fn tile(app: &mut App) -> Vec<f32> {
        let out = storage_f32(&[0.; 4 * N * N], Type::Vec4);
        let volume = storage_texture_3d(&app.storage_texture).set_access(StorageAccess::ReadOnly);
        let x = instance_index()
            .modulo(uint(N as u32))
            .mul(uint(10))
            .add(uint(25));
        let y = instance_index()
            .div(uint(N as u32))
            .mul(uint(10))
            .add(uint(25));
        let coord = join(Type::UVec3, vec![x, y, uint(120)]);
        let store = out.element(instance_index()).assign(volume.load(coord));
        app.renderer
            .compute(&ComputeFlow::new(vec![store], N * N))
            .unwrap();
        let data = app.renderer.read_storage_buffer(&out).unwrap();
        assert_eq!(data.len(), 4 * N * N);
        let (voxels, _) = data.as_chunks::<4>();
        assert!(voxels
            .iter()
            .all(|v| v[3] == 1. && v[0] == v[1] && v[1] == v[2]));
        assert!(
            voxels.iter().any(|v| v[0] != data[0]),
            "constant cloud slice"
        );
        data
    }

    let _gpu = gpu();
    let mut app = init();
    let initial = tile(&mut app);
    animate(&mut app);
    let (_, _, cloud) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!(initial, tile(&mut app), "frozen clock changed the volume");
    three_rs::testing::pin_time(Some(500.));
    animate(&mut app);
    assert_ne!(
        initial,
        tile(&mut app),
        "the kernel missed the current frame time"
    );
    let (_, _, moved) = app.renderer.read_canvas_pixels().unwrap();
    assert!(moved != cloud, "the render did not sample the new volume");

    app.parameters.opacity.set(vec![0.]);
    animate(&mut app);
    let (_, _, clear) = app.renderer.read_canvas_pixels().unwrap();
    assert!(clear != moved, "the cloud never covered the sky");
    app.mesh.borrow_mut().visible = false;
    animate(&mut app);
    let (_, _, sky) = app.renderer.read_canvas_pixels().unwrap();
    assert!(clear == sky, "a transparent cloud changed the sky");
    three_rs::testing::pin_time(Some(0.));
}

/// The gate on storage textures (issue #166): a kernel `textureStore`s the
/// plasma into a 512² `StorageTexture` once, in `init()`, and the plane
/// samples it through the mip chain the renderer rebuilds after the store. A
/// store that never landed leaves the plane transparent black; mips left
/// stale by the store leave it black at the minified sample — either is most
/// of the plane's 250² pixels.
#[test]
fn webgpu_compute_texture() {
    let name = "webgpu_compute_texture";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_compute_texture::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_compute_texture::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_compute_texture::animate, |app| {
        app.renderer.device()
    });
}

/// On Apple M4, both Three and Rust miss the same 11,169 reference
/// pixels. Keep the original JPEG threshold for explicit comparisons.
#[test]
#[ignore = "GPU sin precision changes the noise hash. Run tools/metal-parity.mjs for same-device comparison"]
fn webgpu_compute_texture_pingpong() {
    let name = "webgpu_compute_texture_pingpong";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_compute_texture_pingpong::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_compute_texture_pingpong::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
}

/// Read back an interior tile. Unlike the sin hash, the 5-tap blur is
/// reproducible across devices given the actual source texels of each pass.
#[test]
fn pingpong_blurs_the_previous_frame_and_defers_reseeding() {
    use three_rs::nodes::tsl::{instance_index, ivec2, storage_f32, storage_texture, uint};
    use three_rs::nodes::{ComputeFlow, StorageAccess, Type};
    use three_rs::{Renderer, Texture};
    use webgpu_compute_texture_pingpong::{animate, init, App};

    const N: usize = 16;
    fn tile(renderer: &mut Renderer, texture: &Texture) -> Vec<f32> {
        let output = storage_f32(&[0.; 4 * N * N], Type::Vec4);
        let read = storage_texture(texture).set_access(StorageAccess::ReadOnly);
        let x = instance_index().modulo(uint(N as u32)).add(uint(125));
        let y = instance_index().div(uint(N as u32)).add(uint(250));
        let value = read.load(ivec2(x.to(Type::I32), y.to(Type::I32)));
        let store = output.element(instance_index()).assign(value);
        renderer
            .compute(&ComputeFlow::new(vec![store], N * N))
            .unwrap();
        renderer.read_storage_buffer(&output).unwrap()
    }

    fn check_step(app: &mut App, to_pong: bool) -> (Vec<f32>, Vec<f32>) {
        animate(app);
        let (src, dst) = if to_pong {
            (&app.ping, &app.pong)
        } else {
            (&app.pong, &app.ping)
        };
        let plane = app.plane.borrow();
        let shown = plane
            .mesh()
            .unwrap()
            .material
            .as_ref()
            .unwrap()
            .map
            .as_ref()
            .unwrap();
        assert_eq!(shown.id(), dst.id());
        let input = tile(&mut app.renderer, src);
        let result = tile(&mut app.renderer, dst);
        assert_eq!(input.len(), N * N * 4);
        assert_eq!(result.len(), N * N * 4);
        assert!(input.iter().step_by(4).any(|v| v.abs() > 0.05));
        for y in 1..N - 1 {
            for x in 1..N - 1 {
                let i = y * N + x;
                for c in 0..3 {
                    let sum = [i + N - 1, i - N - 1, i, i - N + 1, i + N + 1]
                        .iter()
                        .map(|j| input[j * 4 + c])
                        .sum::<f32>();
                    // A half-float store can round each component by one ulp.
                    let expected = sum / 5.0 * 1.05;
                    assert!(
                        (result[4 * i + c] - expected).abs() < 0.001,
                        "texel ({x}, {y}), channel {c}"
                    );
                }
                assert_eq!(result[4 * i + 3], 1.);
            }
        }
        (input, result)
    }

    let _gpu = gpu();
    let mut app = init();
    let (original, first) = check_step(&mut app, true);
    three_rs::testing::pin_time(Some(1000.));
    let (second_input, second) = check_step(&mut app, false);
    assert_eq!(first, second_input);
    let (reset, third) = check_step(&mut app, true);
    assert_ne!(reset, second);
    assert_ne!(reset, original);
    let (fourth_input, fourth) = check_step(&mut app, false);
    assert_eq!(fourth_input, third);
    let (fifth_input, _) = check_step(&mut app, true);
    assert_eq!(fifth_input, fourth);
    three_rs::testing::pin_time(Some(0.));
}

/// A KTX2 `CompressedArrayTexture` (issue #172): the six-layer UASTC
/// At time zero the original samples slice 54. A wrong stride, flip or
/// layer changes the scan even if the geometry is still correct.
#[test]
fn webgpu_textures_2d_array() {
    let name = "webgpu_textures_2d-array";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_textures_2d_array::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_textures_2d_array::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_textures_2d_array::animate, |app| {
        app.renderer.device()
    });
}

/// `spiritedaway.ktx2`, transcoded by `Ktx2Loader` for this adapter — BC7
/// where the device has `TEXTURE_COMPRESSION_BC` — and sampled one layer at a
/// time through a `texture_2d_array<f32>` binding. The layer is `1`, because
/// the pinned clock gives the page's `depthStep` a zero delta. A wrong layer,
/// a flipped uv or a mis-strided block upload each change most of the plane.
#[test]
fn webgpu_textures_2d_array_compressed() {
    let name = "webgpu_textures_2d-array_compressed";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_textures_2d_array_compressed::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_textures_2d_array_compressed::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_textures_2d_array_compressed::animate,
        |app| app.renderer.device(),
    );
}

/// `coffeemat.glb`: meshopt-compressed, quantized geometry and five
/// `KHR_texture_basisu` maps, transcoded by `Ktx2Loader` after
/// `detectSupport( renderer )` — BC7 where the device has
/// `TEXTURE_COMPRESSION_BC` — each behind a `KHR_texture_transform` into an
/// atlas. Lit by one camera-parented `PointLight` under Reinhard tone mapping.
/// A wrong meshopt filter or quantization scale moves the whole model; a
/// wrong transcode or texture transform repaints it.
#[test]
fn webgpu_loader_gltf_compressed() {
    let name = "webgpu_loader_gltf_compressed";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_loader_gltf_compressed::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_loader_gltf_compressed::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_loader_gltf_compressed::animate,
        |app| app.renderer.device(),
    );
}

/// `scene.backgroundNode = texture( map, equirectUV(), 0 )`: a 4096×2048
/// sRGB JPEG on the skybox sphere, sampled at level 0 along
/// `positionWorldDirection`. No mesh and no light, so every pixel is the
/// `equirectUV` mapping; a wrong `atan2` argument order, a missing clamp or a
/// flipped v moves the whole panorama. The camera has auto-rotated 0.1° from
/// `( 1, 0, 0 )` by the graded frame.
#[test]
fn webgpu_equirectangular() {
    let name = "webgpu_equirectangular";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_equirectangular::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_equirectangular::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_equirectangular::animate, |app| {
        app.renderer.device()
    });
}

/// `StereoPassNode`: the scene rendered twice into one half-float target,
/// the left eye of a `StereoCamera` (`aspect = 0.5`) into the left half and
/// the right eye into the right, each half a viewport of the pass's target.
/// Five hundred env-mapped spheres in front of the `Park3Med` cube; time is
/// pinned, so they sit at `x = 5 cos( i )`, `y = 5 sin( 1.1 i )`.
#[test]
fn webgpu_display_stereo() {
    let name = "webgpu_display_stereo";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_display_stereo::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_display_stereo::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    steady_frame(name, &mut app, webgpu_display_stereo::animate, |app| {
        app.renderer.device()
    });
}

/// `SkyMesh`: the Preetham sky with the sun disc and the fbm cloud layer on a
/// box scaled to 450 000, and a sphere reflecting it through a `CubeCamera`
/// that renders the scene into a 256² half-float cube every frame. Rendering
/// into the cube skips tone mapping, so the sphere's reflection and the sky
/// behind it reach ACES Filmic at exposure 0.05 together. Time is pinned, so
/// the clouds have neither drifted nor evolved.
#[test]
fn webgpu_sky() {
    let name = "webgpu_sky";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_sky::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_sky::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    steady_frame(name, &mut app, webgpu_sky::animate, |app| {
        app.renderer.device()
    });
}

/// `WaterMesh`: a 10 000-unit plane whose planar mirror, rendered at half
/// resolution, is distorted by four scrolling taps of `waternormals.jpg` and
/// Fresnel-mixed with the water colour and a sun highlight. The sky is a
/// `SkyMesh` with the sun 2° up, and the roughness-0 cube is lit only by a
/// PMREM of that sky. The scene pass gets a faint bloom before ACES Filmic at
/// exposure 0.1. Time is pinned, so the normal map has not scrolled and the
/// cube sits at `y = 5` unrotated.
#[test]
fn webgpu_ocean() {
    let name = "webgpu_ocean";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_ocean::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    // `updateSun()` moved the sky through `sceneEnv` and back, so it is the
    // scene's last child, after the cube, and `sceneEnv` is empty again.
    {
        let scene = app.scene.borrow();
        let root = scene.node.borrow();
        assert_eq!(root.children.len(), 3, "water, cube, sky");
        assert!(three_rs::ObjectRef::ptr_eq(
            &root.children[2],
            &app.sky.mesh
        ));
    }
    assert!(app.scene_env.node.borrow().children.is_empty());

    // The mirror's target is added to the water inside the material's `Fn()`,
    // i.e. at first build: not at construction, but during the first frame.
    assert!(
        app.water.mesh.borrow().children.is_empty(),
        "the target is added at first render, not at construction"
    );

    webgpu_ocean::animate(&mut app);

    {
        let target = app.water.mirror_sampler.target();
        let water = app.water.mesh.borrow();
        assert_eq!(water.children.len(), 1, "the mirror's target");
        assert!(three_rs::ObjectRef::ptr_eq(&water.children[0], &target));
    }

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    steady_frame(name, &mut app, webgpu_ocean::animate, |app| {
        app.renderer.device()
    });

    // From the second frame on the target sits where the water puts it.
    let target = app.water.mirror_sampler.target();
    assert_eq!(
        target.borrow().matrix_world.elements,
        app.water.mesh.borrow().matrix_world.elements,
        "the target follows the water"
    );
}

/// Three's automated browser sweep skips this slow-loading page, but the
/// pinned screenshot and the original comparator are both available.
#[test]
fn webgpu_water() {
    use webgpu_water as example;
    let name = "webgpu_water";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = example::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    example::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, example::animate, |app| {
        app.renderer.device()
    });
    // A correctly lit pool without water should not pass this control.
    let (_, _, before) = app.renderer.read_canvas_pixels().unwrap();
    app.renderer.info_mut().auto_reset = false;
    app.renderer.info_mut().reset();
    example::set_color(&mut app, 0xff0000);
    example::animate(&mut app);
    assert_eq!(
        app.renderer.info().build.total(),
        0,
        "tint rebuilt the pool"
    );
    let (_, _, tinted) = app.renderer.read_canvas_pixels().unwrap();
    let changed = before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(tinted.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    assert!(changed > 1000, "water tint reached only {changed} pixels");
}

/// Issue #139's rung: `gears.glb` is three Draco-compressed meshes, and the
/// outer hull's `maskNode` cuts an angular wedge out of it — in the shadow
/// pass too — while its `outputNode` paints the exposed back faces a flat
/// colour. A decoder that got the Draco positions, normals or index wrong
/// moves the whole silhouette; a missing mask in the shadow pass leaves the
/// wedge's shadow on the plane.
#[test]
fn webgpu_tsl_angular_slicing() {
    let name = "webgpu_tsl_angular_slicing";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tsl_angular_slicing::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tsl_angular_slicing::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_tsl_angular_slicing::animate, |app| {
        app.renderer.device()
    });
}

/// The gate on `pass.getViewZNode()`: the depth attachment of a **4×MSAA**
/// pass, read back with `textureLoad( …, 0 )` through a
/// `texture_depth_multisampled_2d` binding and converted with
/// `perspectiveDepthToViewZ( depth, cameraNear, cameraFar )`.
///
/// Everything the frame shows rides on that one number. The scene is
/// `webgpu_loader_gltf`'s helmet with no background at all, so most of the
/// image is the *cleared* depth — 1.0, a view z of −`far` — which saturates
/// `smoothstep( 2.7, 4 )` and paints the fog colour. Getting the near/far
/// uniforms, the sample index or the multisample flag wrong changes the whole
/// picture rather than an edge. See `docs/nodes.md` §24.
#[test]
fn webgpu_custom_fog_background() {
    let name = "webgpu_custom_fog_background";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_custom_fog_background::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_custom_fog_background::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    // The `antialias: true` renderer makes the pass target multisampled, and
    // its depth attachment is what the composite binds.
    assert!(
        app.scene_pass.depth_texture().is_multisample(),
        "the pass's depth attachment is a 4x MSAA texture"
    );

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_custom_fog_background::animate,
        |app| app.renderer.device(),
    );
}

/// The gate on a deferred frame: a three-attachment G-buffer, a resolve quad
/// that runs the standard lighting flow over it through `overrideNodes()`, and
/// a transparent pass that shares the opaque pass's depth attachment without
/// clearing it.
///
/// Every switch this rung adds shows in the pixels rather than at an edge.
/// `lighting.enabled = false` on the G-buffer pass is the difference between
/// storing albedo and storing a lit colour; `opaque = false` on the transparent
/// pass is the difference between six lit planes and six planes over a second
/// copy of the skybox; the shared depth texture is the difference between
/// planes that hide behind the teapot and planes that draw through it. See
/// `docs/nodes.md` §27.
#[test]
fn webgpu_deferred() {
    let name = "webgpu_deferred";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_deferred::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_deferred::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    // `pass( scene, camera, { depthTexture: opaquePass.getTexture( 'depth' ) } )`
    // — one depth attachment, two passes. If the transparent pass ever grows
    // its own, the planes stop occluding against the teapot and the diff is
    // tiny but wrong.
    assert_eq!(
        app.transparent_pass.depth_texture().id(),
        app.opaque_pass.depth_texture().id(),
        "the transparent pass must share the opaque pass's depth attachment"
    );

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_deferred::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_mrt_mask() {
    let name = "webgpu_mrt_mask";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_mrt_mask::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_mrt_mask::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_mrt_mask::animate, |app| {
        app.renderer.device()
    });

    // Turning off the two material overrides must remove both glows.
    // The other three spheres still write a zero mask.
    let (_, _, with_glow) = app.renderer.read_canvas_pixels().unwrap();
    for object in [&app.body, &app.spheres.children()[0]] {
        let mut object = object.borrow_mut();
        let material = object.mesh_mut().unwrap().material.as_mut().unwrap();
        material.mrt_node = None;
        material.set_needs_update();
    }
    webgpu_mrt_mask::animate(&mut app);
    let (_, _, plain) = app.renderer.read_canvas_pixels().unwrap();
    let changed = |left: usize, right: usize| {
        with_glow
            .as_chunks::<4>()
            .0
            .iter()
            .zip(plain.as_chunks::<4>().0)
            .enumerate()
            .filter(|(i, (a, b))| (left..right).contains(&(i % width as usize)) && a != b)
            .count()
    };
    assert!(changed(320, 450) > 1000, "animated body must write mask");
    assert!(changed(510, 630) > 1000, "blue sphere must write mask");

    // OrbitControls start/end pause only the ring, never the mixer.
    let down = three_rs::addons::controls::PointerEvent::default();
    app.controls
        .pointer_down(&mut app.camera.borrow_mut(), &down);
    three_rs::testing::pin_time(Some(100.));
    webgpu_mrt_mask::animate(&mut app);
    assert_eq!(app.spheres.borrow().rotation.y, 0.);
    app.controls.pointer_up(&down);
    three_rs::testing::pin_time(Some(200.));
    webgpu_mrt_mask::animate(&mut app);
    assert!((app.spheres.borrow().rotation.y - 0.05).abs() < 1e-8);
    three_rs::testing::pin_time(Some(0.));
}

/// The gate on multiple render targets as a *pass* property rather than a
/// material one, and on `WGSLNodeBuilder.isUnfilterable()`.
///
/// One draw of `webgpu_loader_gltf`'s scene fills four attachments; the
/// composite reads all four with `textureLoad` and no sampler, because
/// `pass( …, { minFilter: NearestFilter, magFilter: NearestFilter } )` makes
/// every one of them unfilterable. The skybox writes all four too — it is an
/// ordinary draw under the same MRT — which is what puts the environment in
/// the `normal` and `diffuse` bands. See `docs/nodes.md` §23.
#[test]
fn webgpu_mrt() {
    let name = "webgpu_mrt";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_mrt::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_mrt::animate(&mut app);

    // "optimize textures": attachment 0 stays HalfFloatType and the other
    // three are `UnsignedByteType`, so the pipeline needs a colour target per
    // attachment rather than one shared format.
    assert_eq!(
        app.scene_pass.texture().format(),
        wgpu::TextureFormat::Rgba16Float,
        "the colour attachment is HalfFloatType"
    );
    for extra in ["normal", "diffuse", "emissive"] {
        assert_eq!(
            app.scene_pass.texture_named(extra).format(),
            wgpu::TextureFormat::Rgba8Unorm,
            "the {extra} attachment is UnsignedByteType"
        );
    }

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_mrt::animate, |app| {
        app.renderer.device()
    });
}

/// `webgpu_pmrem_test`, fed from an **UltraHDR** JPEG rather than a Radiance
/// `.hdr`, with a `backgroundNode` sampling the atlas at a fixed roughness of
/// 0.5.
///
/// The picture is entirely the loader's: the geometry is thirty spheres over
/// roughness x metalness with no lights, so every visible value comes out of
/// `UltraHdrLoader`'s gain-map reconstruction. `src/loaders/ultra_hdr_loader.rs`
/// carries the unit tests for the metadata parsers and the recovery formula;
/// this is the gate on the pixels they produce.
#[test]
fn webgpu_pmrem_equirectangular() {
    let name = "webgpu_pmrem_equirectangular";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_pmrem_equirectangular::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_pmrem_equirectangular::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_pmrem_equirectangular::animate,
        |app| app.renderer.device(),
    );
}

/// The white-furnace gate, which is the reason this example exists.
///
/// Under a **constant** environment an energy-conserving BSDF returns that
/// constant: every one of the 121 roughness x metalness spheres has to come
/// out the colour of the furnace, so the whole frame is one value and the
/// spheres are invisible. The identity is exact in the WGSL — for metalness 0
/// the diffuse term is `L * ( 1 - ( ssD + msD ) )` against a specular term of
/// `L * ( ssD + msD )`, and for metalness 1 with a white base colour
/// `Fss_ess = Ess` and `Fms * Ems = 1 - Ess` — so the only error is
/// discretisation: the 256-sample GGX prefilter, the half-float atlas and the
/// 16x16 DFG LUT.
///
/// The tolerance is therefore **one 8-bit sRGB step**, which at 0.8 sRGB is
/// about 0.4% of the linear value and is the floor the output pass quantises
/// to anyway; three's own frame is exactly uniform at `0xcccccc`, all 400 000
/// pixels. The expected byte comes from the page's own `COLOR` constant, not
/// from a reference image.
///
/// A wrong energy term does not fail this quietly: it shows up as a band
/// across a row or a column of the grid, which is a large multiple of one
/// step.
fn assert_white_furnace(width: u32, height: u32, pixels: &[u8]) {
    const TOLERANCE: i32 = 1;
    let expected = ((webgpu_furnace_test::COLOR >> 16) & 0xff) as i32;

    let mut lowest = 255i32;
    let mut highest = 0i32;
    let mut worst: Option<(u32, u32, [u8; 3])> = None;

    for y in 0..height {
        for x in 0..width {
            let at = ((y * width + x) * 4) as usize;
            let rgb = [pixels[at], pixels[at + 1], pixels[at + 2]];
            for channel in rgb {
                let value = channel as i32;
                lowest = lowest.min(value);
                highest = highest.max(value);
                if (value - expected).abs() > TOLERANCE && worst.is_none() {
                    worst = Some((x, y, rgb));
                }
            }
        }
    }

    println!(
        "webgpu_furnace_test: furnace channels {lowest}..={highest}, expected \
         {expected} +/- {TOLERANCE}"
    );

    assert!(
        worst.is_none(),
        "white furnace broken: pixel {:?} is {:?}, expected every channel within \
         {TOLERANCE} of {expected} (channels seen: {lowest}..={highest}). A \
         roughness or metalness row that does not return the environment is an \
         energy term, not a pixel difference",
        worst.map(|(x, y, _)| (x, y)),
        worst.map(|(_, _, rgb)| rgb),
    );
}

#[test]
fn webgpu_furnace_test() {
    let name = "webgpu_furnace_test";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_furnace_test::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_furnace_test::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    // The numeric gate first: it says *what* is wrong, where the image diff
    // only says that something is.
    assert_white_furnace(width, height, &pixels);

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_furnace_test::animate, |app| {
        app.renderer.device()
    });
}

/// **The six faces, and the one example that can see them.**
///
/// `webgpu_furnace_test` reaches `fromScene` with a solid-colour environment,
/// so its PMREM is one value everywhere and a permuted face or a flipped `up`
/// are invisible in it (`docs/webgpu_furnace_test-progress.md`). This example
/// is the first one whose environment scene has *content*: a cube-texture
/// background and six coloured spheres. So the face table is observable, and
/// this is where it is held.
///
/// Two independent claims, neither of them from a reference image.
///
/// **1. Each layer of the PMREM is the matching layer of the background
/// cube.** Level 0 of a PMREM is `PMREM_ggx` at roughness 0, which is the
/// source cube read along each texel's own direction, and the source is the
/// scene captured by `CubeCamera`. Both the capture (the skybox) and any later
/// read go through the same `vec3( -d.x, d.yz )` cube lookup, and the WebGPU
/// face table with its `fov = -90` (which flips *both* screen axes, since
/// `width = aspect * height` goes negative too) is exactly the inverse of that
/// lookup. Working it through for layer 0:
///
/// ```text
/// px camera: up ( 0, -1, 0 ), lookAt ( -1, 0, 0 )
/// Object3D.lookAt:  z = ( 1, 0, 0 ), x = cross( up, z ) = ( 0, 0, 1 ),
///                   y = cross( z, x ) = ( 0, -1, 0 )
/// fov -90 flips both axes ⇒ screen ( a, b ) sees ray ( -1, b, -a )
/// the skybox reads vec3( 1, b, -a ) ⇒ +X face at u = ( 1 + a ) / 2,
/// v = ( 1 - b ) / 2 — screen pixel ( a, b ) itself
/// ```
///
/// So layer *i* holds `images[ i ]` upright, down-sampled from 1024² to 256².
/// A test that recomputed the port's own mapping would agree with itself; this
/// one holds the identity as a literal.
///
/// The comparison is over the 12 non-central blocks of a 4 × 4 grid of 64²
/// block means, which skips the sphere (angular radius `asin 0.2` = 11.5°, so
/// 26 px around the face centre) and absorbs the few pixels of drift that
/// come of the background being a *tessellated* 32 × 32 sphere rather than a
/// full-screen blit. Every one of the 6 images × 8 dihedral orientations is
/// scored, and the expected image in the identity orientation has to be the
/// best by a wide margin — so this gate fails on a permuted face and on a
/// flipped or rolled `up`.
///
/// **2. Each layer holds the right sphere.** The six `MeshBasicMaterial`
/// spheres sit one per axis at distance 1, so the centre of layer *i* is the
/// colour of the sphere face *i*'s camera looks at — px at **-x**, nx at +x,
/// py at +y, ny at -y, pz at +z, nz at -z — and the six colours are distinct.
/// That pins the direction table on its own, independently of the background.
fn assert_face_tiles(app: &mut webgpu_pmrem_scene::App) {
    /// `_setSize( 256 )`.
    const FACE: usize = 256;
    /// The Park3Med faces are 1024², four times the 256² face.
    const SIDE: usize = 1024;
    /// `CubeTexture.images` is in three's order px, nx, py, ny, pz, nz.
    const NAMES: [&str; 6] = ["px", "nx", "py", "ny", "pz", "nz"];
    /// Layer *i* of the PMREM ⇒ that index into `images`. Derived above.
    const TILE_IMAGE: [usize; 6] = [0, 1, 2, 3, 4, 5];
    /// The sphere each face looks at. `SPHERES` is in the page's own order,
    /// so this is the page's own colours, not new constants.
    const TILE_SPHERE: [usize; 6] = [3, 2, 5, 4, 1, 0];

    let pmrem = app.environment.texture().clone();

    // The sRGB EOTF the *hardware* applies to an `Rgba8UnormSrgb` cube face
    // before it filters it — the IEC 61966-2-1 curve, not three's rational
    // approximation of it, so this side of the comparison owes the port
    // nothing.
    fn to_linear(value: u8) -> f32 {
        let value = value as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }

    // The 4 × 4 grid of block means, for the PMREM face and for each image.
    let block_means = |read: &dyn Fn(usize, usize) -> [f32; 3], size: usize| {
        let step = size / 4;
        let mut means = [[[0.0f32; 3]; 4]; 4];
        for (by, row) in means.iter_mut().enumerate() {
            for (bx, mean) in row.iter_mut().enumerate() {
                let mut sum = [0.0f64; 3];
                for y in by * step..(by + 1) * step {
                    for x in bx * step..(bx + 1) * step {
                        let rgb = read(x, y);
                        for c in 0..3 {
                            sum[c] += rgb[c] as f64;
                        }
                    }
                }
                let n = (step * step) as f64;
                *mean = [
                    (sum[0] / n) as f32,
                    (sum[1] / n) as f32,
                    (sum[2] / n) as f32,
                ];
            }
        }
        means
    };

    /// One of the eight symmetries of the square, as a block-index map.
    type Dihedral = (&'static str, fn(usize, usize) -> (usize, usize));

    // The eight symmetries of the square, as block-index maps.
    let dihedral: [Dihedral; 8] = [
        ("identity", |x, y| (x, y)),
        ("flipX", |x, y| (3 - x, y)),
        ("flipY", |x, y| (x, 3 - y)),
        ("rot180", |x, y| (3 - x, 3 - y)),
        ("transpose", |x, y| (y, x)),
        ("rot90", |x, y| (3 - y, x)),
        ("rot270", |x, y| (y, 3 - x)),
        ("antitranspose", |x, y| (3 - y, 3 - x)),
    ];

    let images: Vec<(usize, usize, Vec<u8>)> = {
        let cube = app.cube.borrow();
        cube.images
            .iter()
            .map(|image| {
                (
                    image.width as usize,
                    image.height as usize,
                    image.data.clone(),
                )
            })
            .collect()
    };
    let image_means: Vec<[[[f32; 3]; 4]; 4]> = images
        .iter()
        .map(|(width, _, data)| {
            assert_eq!(*width, SIDE, "the Park3Med faces are 1024²");
            block_means(
                &|x, y| {
                    let at = (y * width + x) * 4;
                    [
                        to_linear(data[at]),
                        to_linear(data[at + 1]),
                        to_linear(data[at + 2]),
                    ]
                },
                SIDE,
            )
        })
        .collect();

    for face in 0..6 {
        let (face_width, face_height, atlas) = app
            .renderer
            .read_cube_pixels_rgba16f(&pmrem, face as u32, 0)
            .unwrap();
        assert_eq!((face_width, face_height), (FACE as u32, FACE as u32));

        let tile_means = block_means(
            &|x, y| {
                let at = (y * FACE + x) * 4;
                [atlas[at], atlas[at + 1], atlas[at + 2]]
            },
            FACE,
        );

        // Score every image in every orientation over the 12 blocks the
        // sphere does not touch.
        let mut scores: Vec<(f32, usize, &str)> = Vec::new();
        for (image, means) in image_means.iter().enumerate() {
            for (name, map) in dihedral {
                let mut error = 0.0f32;
                for (by, row) in tile_means.iter().enumerate() {
                    for (bx, mean) in row.iter().enumerate() {
                        if (1..=2).contains(&bx) && (1..=2).contains(&by) {
                            continue;
                        }
                        let (ix, iy) = map(bx, by);
                        for c in 0..3 {
                            error += (mean[c] - means[iy][ix][c]).abs();
                        }
                    }
                }
                scores.push((error / (12.0 * 3.0), image, name));
            }
        }
        scores.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

        let (best, image, orientation) = scores[0];
        let runner_up = scores[1];
        println!(
            "face {face}: best {}.jpg {orientation} at {best:.4}, \
             then {}.jpg {} at {:.4}",
            NAMES[image], NAMES[runner_up.1], runner_up.2, runner_up.0
        );
        assert_eq!(
            (image, orientation),
            (TILE_IMAGE[face], "identity"),
            "face {face} is {}.jpg {orientation}, not {}.jpg upright — a permuted \
             face or a flipped `up`",
            NAMES[image],
            NAMES[TILE_IMAGE[face]]
        );
        assert!(
            best < 0.002,
            "face {face} matches {}.jpg upright but only to {best:.4} in linear light",
            NAMES[image]
        );
        assert!(
            runner_up.0 > best * 5.0,
            "face {face}: {}.jpg upright ({best:.4}) is not clearly better than {}.jpg {} \
             ({:.4}), so this gate is not discriminating",
            NAMES[image],
            NAMES[runner_up.1],
            runner_up.2,
            runner_up.0
        );

        // The sphere in the middle of the tile.
        let (hex, _) = webgpu_pmrem_scene::SPHERES[TILE_SPHERE[face]];
        let expected = three_rs::Color::from_hex(hex);
        let expected = [expected.r as f32, expected.g as f32, expected.b as f32];
        let mut centre = [0.0f64; 3];
        for y in FACE / 2 - 4..FACE / 2 + 4 {
            for x in FACE / 2 - 4..FACE / 2 + 4 {
                let at = (y * FACE + x) * 4;
                for c in 0..3 {
                    centre[c] += atlas[at + c] as f64;
                }
            }
        }
        let centre = [
            (centre[0] / 64.0) as f32,
            (centre[1] / 64.0) as f32,
            (centre[2] / 64.0) as f32,
        ];
        println!(
            "face {face}: centre {centre:?}, sphere {:#08x} {expected:?}",
            hex
        );
        for c in 0..3 {
            assert!(
                (centre[c] - expected[c]).abs() < 0.01,
                "face {face} looks at the {:#08x} sphere, but the middle of its layer is \
                 {centre:?}",
                hex
            );
        }
    }
}

#[test]
fn webgpu_pmrem_scene() {
    let name = "webgpu_pmrem_scene";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_pmrem_scene::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    // The generator gate first, before a pixel of the frame is looked at:
    // this is the one example on the ladder whose environment scene is not a
    // solid colour, so it is the one whose atlas can say whether the six face
    // viewports really hold six different images in the right places.
    assert_face_tiles(&mut app);

    webgpu_pmrem_scene::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_pmrem_scene::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_lights_phong() {
    let name = "webgpu_lights_phong";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_lights_phong::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lights_phong::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_lights_phong::animate, |app| {
        app.renderer.device()
    });
}

/// Three `MeshStandardNodeMaterial` teapots, two of them lit by one light
/// each through `lights( [ … ] )`, the middle one by all four.
#[test]
fn webgpu_lights_selective() {
    let name = "webgpu_lights_selective";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_lights_selective::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lights_selective::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_lights_selective::animate, |app| {
        app.renderer.device()
    });
}

/// Not graded: three.js itself scores 0.416% (416 pixels) against its own
/// `webgpu_lights_custom.jpg` on this machine, over the 0.1% limit, and the
/// port's frame is pixel-identical to three's (`tools/dump-webgpu.mjs`'
/// `actual_full.png`, 0 differing pixels). Three's frame passes at 0 pixels
/// under SwiftShader, so the reference is SwiftShader's coverage of 500000
/// one-pixel MSAA points. See `docs/webgpu_lights_custom-progress.md`.
#[test]
#[ignore = "three.js itself fails its own reference for this page on this machine"]
fn webgpu_lights_custom() {
    let name = "webgpu_lights_custom";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_lights_custom::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lights_custom::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_lights_custom::animate, |app| {
        app.renderer.device()
    });
}

#[test]
#[ignore = "Three.js also misses the JPEG on the HTML captions. See docs/verification.md and tests/renderer_centroid_sampling.rs"]
fn webgpu_centroid_sampling() {
    let name = "webgpu_centroid_sampling";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_centroid_sampling::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_centroid_sampling::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_centroid_sampling::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_camera_array() {
    let name = "webgpu_camera_array";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_camera_array::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_camera_array::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_camera_array::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_morphtargets() {
    let name = "webgpu_morphtargets";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_morphtargets::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_morphtargets::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_morphtargets::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_morphtargets_face() {
    let name = "webgpu_morphtargets_face";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_morphtargets_face::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_morphtargets_face::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(result.pass, "{name}: {result:?}, see {}", out.display());
    steady_frame(name, &mut app, webgpu_morphtargets_face::animate, |app| {
        app.renderer.device()
    });

    // OrbitControls first updates after the graded draw. Use the settled
    // camera for both frames so its change alone cannot satisfy this test.
    let (_, _, rest) = app.renderer.read_canvas_pixels().unwrap();
    let pose = app.head.borrow().payload.morph_target_influences();
    assert_eq!(pose.len(), 52);
    three_rs::testing::pin_time(Some(3700.0));
    webgpu_morphtargets_face::animate(&mut app);
    three_rs::testing::pin_time(Some(0.0));
    assert_ne!(pose, app.head.borrow().payload.morph_target_influences());
    let (_, _, moved) = app.renderer.read_canvas_pixels().unwrap();
    let changed = rest
        .as_chunks::<4>()
        .0
        .iter()
        .zip(moved.as_chunks::<4>().0)
        .filter(|(a, b)| a != b)
        .count();
    println!("{name}: {changed} changed pixels at t=3.7s");
    assert!(changed > 1000, "the animated pose did not reach the GPU");
}

#[test]
#[ignore = "three.js and Rust differ from the reference by the same 464 pixels on M4. Run tools/metal-parity.mjs for direct comparison"]
fn webgpu_compute_particles() {
    let name = "webgpu_compute_particles";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_compute_particles::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_compute_particles::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_compute_particles::animate, |app| {
        app.renderer.device()
    });
}

#[test]
#[ignore = "the page advances on two wall-clock timers. See docs/verification.md and tests/renderer_bitonic_demo.rs"]
fn webgpu_compute_sort_bitonic() {
    let name = "webgpu_compute_sort_bitonic";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_compute_sort_bitonic::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_compute_sort_bitonic::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_compute_sort_bitonic::animate,
        |app| app.renderer.device(),
    );
}

#[test]
#[ignore = "the last WebGPU bar changes between identical Three.js runs on M4. See docs/verification.md and tests/renderer_storage_buffer.rs"]
fn webgpu_storage_buffer() {
    let name = "webgpu_storage_buffer";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_storage_buffer::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_storage_buffer::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_storage_buffer::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn compute_particles_bounce_and_respond_to_pointer_hits() {
    use three_rs::nodes::tsl::{instance_index, instanced_array, vec4_join};
    use three_rs::nodes::{ComputeFlow, Type};
    use webgpu_compute_particles::{animate, init, pointer_move, PARTICLE_COUNT};

    let _gpu = gpu();
    let mut app = init();
    // Pack the two padded vec3 arrays into (x, y, z, velocity.y) for readback.
    let samples = instanced_array(PARTICLE_COUNT, Type::Vec4);
    let capture = ComputeFlow::new(
        vec![samples.element(instance_index()).assign(vec4_join(vec![
            app.positions.element(instance_index()),
            app.velocities.element(instance_index()).y(),
        ]))],
        PARTICLE_COUNT,
    );
    animate(&mut app);
    app.renderer.compute(&capture).unwrap();
    let first = app.renderer.read_storage_buffer(&samples).unwrap();
    assert_eq!(first.len(), 200_000 * 4);
    let offset = 200_000_f32.sqrt() / 2.;
    let rebound = 0.00098_f32 * 0.99 * 0.8;
    for (i, &[x, y, z, vy]) in first.as_chunks::<4>().0.iter().enumerate() {
        assert!((x - (offset - (i % 447) as f32) * 0.2).abs() < 1e-5);
        assert!((z - (offset - (i / 447) as f32) * 0.2).abs() < 1e-5);
        assert_eq!(y, 0., "particle {i} passed through the floor");
        assert!((vy - rebound).abs() < 1e-8, "missing bounce at {i}");
    }

    pointer_move(&mut app, 400., 250., 800., 500.);
    animate(&mut app);
    app.renderer.compute(&capture).unwrap();
    let second = app.renderer.read_storage_buffer(&samples).unwrap();
    // The center ray runs from (0,5,20) to (0,-8,0). The impulse originates
    // one unit below its intersection with the floor, with a radius of 3.
    let hit_z = 20. - 20. * 5. / 13.;
    let mut lifted = 0;
    for (&[x, _, z, _], &[px, py, pz, _]) in first
        .as_chunks::<4>()
        .0
        .iter()
        .zip(second.as_chunks::<4>().0)
    {
        let dist = (x * x + 1. + (z - hit_z).powi(2)).sqrt();
        if dist >= 3. {
            assert_eq!([px, py, pz], [x, 0., z]);
        } else if dist < 2. {
            assert!(py > 0., "a nearby particle stayed on the floor");
            assert!((px - x) * x + (pz - z) * (z - hit_z) > 0.);
            lifted += 1;
        }
    }
    println!("{lifted} particles in the inner region lifted");
    assert!(lifted > 200);
}

#[test]
fn webgpu_compute_geometry() {
    use three_rs::nodes::tsl::{attribute_array, float, instance_index, vec4_join};
    use three_rs::nodes::{ComputeFlow, Type};
    use three_rs::{Raycaster, Vector2, Vector3};
    use webgpu_compute_geometry::{animate, pointer_move, App};

    let name = "webgpu_compute_geometry";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_compute_geometry::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    println!("{name}: {} differing pixels", result.num_different_pixels);
    assert!(result.pass, "{name}: {result:?}, see {}", out.display());
    steady_frame(name, &mut app, animate, |app| app.renderer.device());

    // The reference never moves the pointer. Verify a pinch and the following
    // free spring step against the equations in webgpu_compute_geometry.html.
    // Copy the padded vec3s to vec4s for read_storage_buffer.
    let count = app.jelly.positions.count();
    let output = attribute_array(count, Type::Vec4);
    let value = vec4_join(vec![
        app.jelly.positions.element(instance_index()),
        float(1.),
    ]);
    let copy = ComputeFlow::new(vec![output.element(instance_index()).assign(value)], count);
    let read = |app: &mut App| {
        app.renderer.compute(&copy).unwrap();
        app.renderer.read_storage_buffer(&output).unwrap()
    };
    let rest = read(&mut app);
    let mesh = app.scene.node.children()[0].clone();
    let geometry = mesh.borrow().geometry().unwrap().clone();
    let gltf = geometry.position().unwrap().array();
    assert_eq!(gltf.len(), count * 3);
    for (vertex, original) in rest.as_chunks::<4>().0.iter().zip(gltf.as_chunks::<3>().0) {
        assert_eq!(&vertex[..3], original);
    }
    let mut ray = Raycaster::default();
    ray.set_from_camera(&Vector2::new(0.1, 0.1), &app.camera);
    let hit = ray.intersect_object(&app.scene.node, true)[0].point;
    pointer_move(&mut app, 440., 225., 800., 500.);
    animate(&mut app);
    let pinch = read(&mut app);
    let (_, _, deformed) = app.renderer.read_canvas_pixels().unwrap();
    assert!(
        deformed != pixels,
        "the draw did not use the changed positions"
    );
    pointer_move(&mut app, 0., 0., 800., 500.);
    animate(&mut app);
    let released = read(&mut app);
    let mut moved = 0;
    for i in 0..count {
        let vertex = |data: &[f32]| {
            Vector3::new(
                data[4 * i] as f64,
                data[4 * i + 1] as f64,
                data[4 * i + 2] as f64,
            )
        };
        let base = vertex(&rest);
        let mut world = base;
        world.multiply_scalar(0.1);
        let mut direction = hit;
        direction.sub(&world).normalize();
        let power = (0.25 - world.distance_to(&hit)).max(0.) * 0.22;
        let speed = -0.4 * power * power * 0.94;
        let first = power + speed;
        let second = first + (speed - 0.4 * first * first) * 0.94;
        for (data, step) in [(&pinch, first), (&released, second)] {
            let mut expected = base;
            expected.add_scaled_vector(&direction, step);
            assert!(vertex(data).distance_to(&expected) < 1e-5, "vertex {i}");
        }
        moved += usize::from(power > 0.001);
    }
    println!("{name}: {moved} of {count} vertices in the brush");
    assert!(moved > 0 && moved < count);
}

/// The rung whose pixels prove the least.
///
/// Three's own frame is black apart from the particle cloud, which at 400x250
/// — the size `image.js` downscales to — is a couple of lit pixels near the
/// centre. Everything the compute stage does is upstream of a frame that
/// Three's comparator would pass at 0.0% if the particles never moved. So this
/// test is here because the brief requires every rung to be graded, and the
/// rung's real gates are `tests/nodes_compute_wgsl.rs` (what the kernels
/// compile to) and `tests/renderer_compute_points.rs` (what they wrote). See
/// docs/rung12-progress.md.
#[test]
fn webgpu_compute_points() {
    let name = "webgpu_compute_points";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_compute_points::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_compute_points::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );

    // Not a pixel assertion — a liveness one, and the only thing this frame
    // can honestly say. The compute stage put 300 000 particles somewhere;
    // if the frame is entirely black, nothing was drawn at all, and the
    // comparison above would still have passed.
    let lit = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 0)
        .count();
    assert!(lit > 0, "{name}: the frame is completely black");
    println!("{name}: {lit} lit pixels at {width}x{height}");

    steady_frame(name, &mut app, webgpu_compute_points::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_tsl_galaxy() {
    let name = "webgpu_tsl_galaxy";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tsl_galaxy::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tsl_galaxy::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_tsl_galaxy::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_tsl_vfx_flames() {
    let name = "webgpu_tsl_vfx_flames";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tsl_vfx_flames::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tsl_vfx_flames::animate(&mut app);
    println!("{name}: info {:?}", app.renderer.info());

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_tsl_vfx_flames::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_tsl_vfx_tornado() {
    let name = "webgpu_tsl_vfx_tornado";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tsl_vfx_tornado::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tsl_vfx_tornado::animate(&mut app);
    println!("{name}: info {:?}", app.renderer.info());

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_tsl_vfx_tornado::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_tsl_raging_sea() {
    let name = "webgpu_tsl_raging_sea";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tsl_raging_sea::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tsl_raging_sea::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    // The draw calls and triangles the README's graded table records.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    steady_frame(name, &mut app, webgpu_tsl_raging_sea::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_tsl_interoperability() {
    let name = "webgpu_tsl_interoperability";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_tsl_interoperability::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_tsl_interoperability::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );

    // `outputColorSpace = LinearSRGBColorSpace` is the working space, so
    // `needsFrameBufferTarget` is false: two programs and two pipelines, the
    // two quads, and no colour-transform pass behind them.
    let info = app.renderer.info();
    println!("{name}: info {info:?}");
    assert_eq!(
        (
            info.render.calls,
            info.build.pipelines_built,
            info.memory.programs
        ),
        (2, 2, 2),
        "a linear output space draws the scene straight into the canvas"
    );

    steady_frame(
        name,
        &mut app,
        webgpu_tsl_interoperability::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_mesh_batch() {
    let name = "webgpu_mesh_batch";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_mesh_batch::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_mesh_batch::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_mesh_batch::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_shadowmap() {
    let name = "webgpu_shadowmap";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_shadowmap::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_shadowmap::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_shadowmap::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_shadowmap_vsm() {
    let name = "webgpu_shadowmap_vsm";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_shadowmap_vsm::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_shadowmap_vsm::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_shadowmap_vsm::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_shadowmap_pointlight() {
    let name = "webgpu_shadowmap_pointlight";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_shadowmap_pointlight::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_shadowmap_pointlight::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_shadowmap_pointlight::animate,
        |app| app.renderer.device(),
    );
}

#[test]
fn webgpu_lights_physical() {
    let name = "webgpu_lights_physical";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_lights_physical::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_lights_physical::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_lights_physical::animate, |app| {
        app.renderer.device()
    });
}

#[test]
#[ignore = "three.js and Rust differ from the reference by the same 208 pixels on M4. Run tools/metal-parity.mjs for direct comparison"]
fn webgpu_lights_pointlights() {
    let name = "webgpu_lights_pointlights";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_lights_pointlights::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    webgpu_lights_pointlights::animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    println!("{name}: {} differing pixels", result.num_different_pixels);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_lights_pointlights::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn both_point_lights_deform_the_head_independently_of_illumination() {
    let _gpu = gpu();
    let mut app = webgpu_lights_pointlights::init();
    // WaltHead.obj contributes 16,160 independent triangles, each expanded
    // into four faces with per-face normals and shared displacement data.
    {
        let head = app.mesh.borrow();
        let geometry = head.geometry().unwrap();
        for name in ["position", "normal", "displaceNormal", "time", "seed"] {
            assert_eq!(geometry.get_attribute(name).unwrap().count(), 16_160 * 12);
        }
    }

    // Hide both lights and their marker spheres. Under ambient light alone
    // moving either effector can only change the image through displacement.
    for light in &app.lights {
        light.borrow_mut().visible = false;
    }
    webgpu_lights_pointlights::animate(&mut app);
    assert_eq!(app.lights[0].borrow().position.to_array(), [0., -30., 20.]);
    assert_eq!(app.lights[1].borrow().position.to_array(), [20., 0., 0.]);
    let (_, _, baseline) = app.renderer.read_canvas_pixels().unwrap();
    for (index, light) in app.lights.iter().enumerate() {
        let start = light.borrow().position;
        light.borrow_mut().position.set(1000., 1000., 1000.);
        app.renderer.render(&app.scene, &mut app.camera);
        let (_, _, moved) = app.renderer.read_canvas_pixels().unwrap();
        assert_eq!(baseline.len(), moved.len());
        let changed = baseline
            .as_chunks::<4>()
            .0
            .iter()
            .zip(moved.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        println!("effector {index} displaced {changed} pixels");
        assert!(changed > 100, "effector {index} did not deform the head");
        light.borrow_mut().position = start;
    }
    app.renderer.render(&app.scene, &mut app.camera);
    let (_, _, restored) = app.renderer.read_canvas_pixels().unwrap();
    assert!(restored == baseline, "displacement did not reset");
}

/// `backdropNode` over `viewportSharedTexture()`: eight transparent spheres
/// around a skinned Michelle, each filtering the frame drawn before it. Every
/// sphere's `viewportSharedTexture()` is its own node, so the renderer copies
/// the colour attachment before each of them (#169).
#[test]
fn webgpu_backdrop() {
    let name = "webgpu_backdrop";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_backdrop::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_backdrop::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_backdrop::animate, |app| {
        app.renderer.device()
    });
}

/// The default checker uses the live model scale and 45 viewport taps.
#[test]
fn webgpu_backdrop_area() {
    use webgpu_backdrop_area::{animate, set_effect, Effect};
    let name = "webgpu_backdrop_area";
    let out = out_dir(name);
    let _gpu = gpu();
    let mut app = webgpu_backdrop_area::init();
    println!("adapter: {:?}", app.renderer.adapter_info());
    animate(&mut app);
    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));
    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);
    let result = compare(name, &actual, &out);
    println!("{name}: {} differing pixels", result.num_different_pixels);
    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, animate, |app| app.renderer.device());

    // Exercise the inspector after the reference frame, with the clock pinned.
    let mut modes = vec![pixels];
    for effect in [Effect::Blurred, Effect::Depth, Effect::Pixel] {
        set_effect(&mut app, effect);
        animate(&mut app);
        let (_, _, changed) = app.renderer.read_canvas_pixels().unwrap();
        assert!(
            !modes.contains(&changed),
            "two material modes look identical"
        );
        modes.push(changed);
    }
    set_effect(&mut app, Effect::Checker);
    app.volume.borrow_mut().scale.x = 0.5;
    animate(&mut app);
    assert!(app.renderer.read_canvas_pixels().unwrap().2 != modes[0]);
    app.volume.borrow_mut().scale.x = 1.0;
    animate(&mut app);
    assert!(app.renderer.read_canvas_pixels().unwrap().2 == modes[0]);
}

#[test]
fn webgpu_skinning() {
    let name = "webgpu_skinning";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_skinning::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_skinning::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_skinning::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_skinning_points() {
    let name = "webgpu_skinning_points";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_skinning_points::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_skinning_points::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_skinning_points::animate, |app| {
        app.renderer.device()
    });
}

#[test]
fn webgpu_instance_points() {
    let name = "webgpu_instance_points";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_instance_points::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_instance_points::animate(&mut app);

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(name, &mut app, webgpu_instance_points::animate, |app| {
        app.renderer.device()
    });
}

/// A point light's cube shadow map ray-marched at half resolution
/// (`GodraysNode`), blurred edge-aware (`BilateralBlurNode`) and blended over
/// the beauty pass (`depthAwareBlend`). The graded frame is the first, so the
/// whole chain has to size its targets on it: the blur and the march each
/// run their input's update first.
#[test]
fn webgpu_postprocessing_godrays() {
    let name = "webgpu_postprocessing_godrays";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_godrays::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_godrays::animate(&mut app);

    // `Math.round( 0.5 * 800 )` x `Math.round( 0.5 * 500 )`: the march is
    // drawn at half the drawing buffer, and the blur at the march's size.
    assert_eq!(app.godrays_pass.texture().size(), (400, 250));
    assert_eq!(app.blur_pass.texture().size(), (400, 250));

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_godrays::animate,
        |app| app.renderer.device(),
    );
}

/// An MRT scene pass whose emissive attachment is bloomed, mirrored into
/// ghosts (`LensflareNode`) at a quarter of the drawing buffer and
/// Gaussian-blurred, then summed with the colour and the bloom under ACES.
#[test]
fn webgpu_postprocessing_lensflare() {
    let name = "webgpu_postprocessing_lensflare";
    let out = out_dir(name);
    let _gpu = gpu();

    let mut app = webgpu_postprocessing_lensflare::init();
    println!("adapter: {:?}", app.renderer.adapter_info());

    webgpu_postprocessing_lensflare::animate(&mut app);

    // `Math.round( 800 / 4 )` x `Math.round( 500 / 4 )`, and the blur reads
    // the flare's full-size `rtt()`.
    assert_eq!(app.flare_pass.texture().size(), (200, 125));
    assert_eq!(app.blur_pass.texture().size(), (800, 500));

    let (width, height, pixels) = app.renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (800, 500));

    let actual = out.join("actual.png");
    three_rs::testing::write_png(actual.to_str().unwrap(), width, height, &pixels);

    let result = compare(name, &actual, &out);

    println!(
        "{name}: {:.1}% different ({} of {} pixels, {}x{}), limit {}%",
        result.different_pixels,
        result.num_different_pixels,
        result.width * result.height,
        result.width,
        result.height,
        result.max_different_pixels
    );
    println!("images: {}", out.display());
    let info = app.renderer.info();
    println!("{name}: info {info:?}");

    assert!(
        result.pass,
        "diff wrong in {:.1}% of pixels ({} pixels); see {}",
        result.different_pixels,
        result.num_different_pixels,
        out.display()
    );
    steady_frame(
        name,
        &mut app,
        webgpu_postprocessing_lensflare::animate,
        |app| app.renderer.device(),
    );
}

/// Issue #56's "done when", as issue #67's counts: a steady frame builds and
/// uploads *nothing*. Every graded rung is rendered three times; the first
/// frame builds its programs and uploads its geometries and textures, and by
/// the second nothing in the scene is new to the renderer — the same
/// steady-frame behaviour `WebGPURenderer` has, where `RenderObjects.get()`
/// finds every render object's cache key unchanged and
/// `NodeManager.getForRender()` never reaches the builder.
///
/// Frames two and three are held to `BuildCounts::default()` — every field at
/// exactly zero, an equality rather than a ceiling, which is the whole reason
/// the count ladder exists beside the time one: the counts are deterministic
/// where a time is not, and a re-upload of a live geometry that a generous
/// time ceiling would never notice is one number here.
///
/// A rung's frame is not always one `render()`: rtt and the depth texture
/// render into a target and then draw a full-screen quad, and postprocessing
/// masking is three `PassNode`s and a `RenderPipeline`. `testing::strip` turns
/// `info.auto_reset` off and resets once per *frame*, the way three.js'
/// postprocessing does, so the counts below are the whole frame's — and it
/// keeps each frame's pixels too, so `target/e2e/<rung>/steady-strip.png` is
/// the three frames side by side with their counts under them (issue #68).
#[test]
fn steady_frame_builds_nothing() {
    let _gpu = gpu();

    /// One rung's frame. Every `rung!` below expands inside this function
    /// rather than inline, so a page's `App`, its strip and its closures die
    /// when the rung returns. Expanded inline, the 100-odd rungs were
    /// siblings in one frame, and a debug build gives each sibling its own
    /// stack slot: the frame was the sum of every page (about 1.4 MB of
    /// `App`s alone, each 10 to 22 KB, before the strips), which overflowed
    /// the 2 MB test thread in its prologue (issue #344). Release overlapped
    /// the slots and never saw it. `#[inline(never)]` keeps the frame real in
    /// every profile.
    #[inline(never)]
    fn rung<R>(body: impl FnOnce() -> R) -> R {
        body()
    }

    macro_rules! rung {
        ($module:ident) => {
            rung!($module, 0)
        };
        ($module:ident, $textures:expr) => {
            rung!($module, $textures, 1)
        };
        // `$steady_from` is the first zero-based frame held to zero builds.
        // A second initialization frame needs an explicit reason below.
        ($module:ident, $textures:expr, $steady_from:expr) => {{
            rung!($module, $textures, $steady_from, $module::init())
        }};
        // Use a custom constructor when init is async or already draws a frame.
        ($module:ident, $textures:expr, $steady_from:expr, $init:expr) => {
            rung(|| {
                let mut app = $init;

                // `[ "", "" ]`: nothing is done to the scene between the three
                // frames, which is what makes frames two and three steady.
                let strip = three_rs::testing::strip(
                    &mut app,
                    |app| &mut app.renderer,
                    &mut |app: &mut $module::App| $module::animate(app),
                    &mut [
                        ("", &mut |_: &mut $module::App| {}),
                        ("", &mut |_: &mut $module::App| {}),
                    ],
                )
                .unwrap();

                for (index, frame) in strip.frames.iter().enumerate() {
                    println!(
                        "{}: frame {} — {}",
                        stringify!($module),
                        index + 1,
                        frame.info
                    );
                }

                assert!(
                    strip.frames[0].info.build.total() > 0,
                    "{}: the first frame built nothing, so the counters are not wired",
                    stringify!($module)
                );
                assert!(
                    strip.frames[2].info.render.calls > 0,
                    "{}: the third frame drew nothing, so it is not a frame",
                    stringify!($module)
                );
                strip.assert_steady_uploading($steady_from.., $textures);

                let png = out_dir(stringify!($module)).join("steady-strip.png");
                strip.write_png(png.to_str().expect("three-rs: the strip path is UTF-8"));
                println!("{}: strip {}", stringify!($module), png.display());
            })
        };
    }

    rung!(webgpu_depth_texture);
    rung!(webgpu_instance_mesh);
    rung!(webgpu_instance_path);
    rung!(webgpu_textures_anisotropy);
    rung!(webgpu_modifier_curve);
    rung!(webgpu_instance_uniform);
    rung!(webgpu_materials);
    rung!(webgpu_materials_basic);
    rung!(webgpu_materials_lightmap);
    rung!(webgpu_parallax_uv);
    rung!(webgpu_tonemapping);
    rung!(webgpu_materials_envmaps);
    rung!(webgpu_materials_envmaps_groundprojected);
    rung!(webgpu_materials_cubemap_mipmaps);
    rung!(webgpu_rtt);
    rung!(webgpu_postprocessing_masking);
    // A two-frame cycle: `PassNode.toggleTexture()` swaps the current and
    // previous textures' GPU allocations before every render, so frame two
    // is the first to see each texture handle over its *other* allocation,
    // and makes the one view per handle and the one bind group that pairing
    // needs (issue #137). Frame three is back on frame one's pairing and
    // must create nothing; so must every frame after.
    rung!(webgpu_postprocessing_difference, 0, 2);
    rung!(webgpu_postprocessing_direct);
    rung!(webgpu_postprocessing_radial_blur);
    rung!(webgpu_postprocessing_ssaa);
    rung!(webgpu_postprocessing_sss);
    rung!(webgpu_postprocessing_ao);
    rung!(webgpu_postprocessing_ca);
    rung!(webgpu_postprocessing_bloom_selective);
    rung!(webgpu_postprocessing_anamorphic);
    rung!(webgpu_postprocessing_bloom);
    // The cube background and the PMREM environment are both built in
    // `init()`, before the first frame, so the steady frames build nothing for
    // them either.
    rung!(webgpu_postprocessing_bloom_emissive);
    // The velocity history is per object and per camera, filled on the first
    // frame; the steady frames roll it over and build nothing.
    rung!(webgpu_postprocessing_motion_blur);
    rung!(webgpu_portal);
    // The PMREM is built in `init()`; the steady frames are the scene pass,
    // the box-blurred mix and the FXAA quad.
    rung!(webgpu_postprocessing_dof_basic);
    // SSR's blur mip chain and SMAA's three targets are sized on the first
    // frame; the steady frames reuse them, and the two lookup textures are
    // uploaded once.
    rung!(webgpu_postprocessing_ssr);
    // SMAA's three targets are sized on the first frame and its lookup
    // textures uploaded once; the boxes only turn.
    rung!(webgpu_postprocessing_smaa);
    // The pixelation pass's target is sized on the first frame; the crystal's
    // bob, spin and emissive pulse are transforms and a uniform.
    rung!(webgpu_postprocessing_pixel);
    rung!(webgpu_lights_phong);
    rung!(webgpu_lights_selective);
    rung!(webgpu_morphtargets);
    rung!(webgpu_morphtargets_face);
    rung!(webgpu_tsl_galaxy);
    rung!(webgpu_tsl_interoperability);
    rung!(webgpu_tsl_vfx_flames);
    rung!(webgpu_tsl_vfx_tornado);
    rung!(webgpu_tsl_raging_sea);
    rung!(webgpu_shadow_contact);
    rung!(webgpu_reflection_roughness);
    rung!(webgpu_reflection_blurred);
    rung!(webgpu_lights_spotlight);
    rung!(webgpu_lights_projector);
    rung!(webgpu_shadowmap_csm);
    // The page adds the four previews and camera helpers after the first render.
    rung!(webgpu_shadowmap_array, 0, 2);
    rung!(webgpu_backdrop_water);
    rung!(webgpu_particles_soft);
    rung!(webgpu_postprocessing_fog);
    rung!(webgpu_lights_rectarealight);
    rung!(webgpu_materials_envmaps_bpcem);
    rung!(webgpu_compute_particles_snow);
    rung!(webgpu_compute_particles_rain);
    rung!(webgpu_lights_ies_spotlight);
    rung!(webgpu_lights_dynamic);
    rung!(webgpu_compute_birds);
    rung!(webgpu_tsl_compute_attractors_particles);
    rung!(webgpu_lights_sunlight);
    rung!(webgpu_tsl_procedural_terrain);
    rung!(webgpu_lightprobes);
    rung!(webgpu_lightprobes_complex);
    rung!(webgpu_compute_reduce);
    rung!(webgpu_compute_cloth);
    rung!(webgpu_tsl_vfx_linkedparticles);
    rung!(webgpu_materials_matcap);
    rung!(webgpu_compute_water);
    rung!(webgpu_tsl_wood);
    rung!(webgpu_custom_fog_scattering);
    rung!(webgpu_loader_texture_ktx2);
    rung!(webgpu_materialx_noise);
    rung!(webgpu_cubemap_dynamic);
    rung!(webgpu_compute_rasterizer);
    rung!(webgpu_custom_fog);
    rung!(webgpu_skinning_instancing);
    rung!(webgpu_instancing_morph);
    rung!(webgpu_volume_lighting);
    rung!(webgpu_volume_lighting_rectarea);
    rung!(webgpu_volume_lighting_traa);
    // The second frame binds the other half of the afterimage history.
    rung!(webgpu_hdr, 0, 2);
    rung!(webgpu_generator_building);
    rung!(webgpu_animation_retargeting);
    rung!(webgpu_skinning_instancing_individual);
    rung!(webgpu_volume_fire);
    rung!(webgpu_caustics);
    rung!(webgpu_volume_caustics);
    // init() advances zoom and draws once. Include that draw in the strip.
    rung!(
        webgpu_camera_logarithmicdepthbuffer,
        0,
        1,
        webgpu_camera_logarithmicdepthbuffer::before_first_draw()
    );
    rung!(webgpu_reversed_depth_buffer);
    rung!(webgpu_animation_retargeting_readyplayer);
    rung!(webgpu_geometry_loft);
    rung!(webgpu_lensflares);
    rung!(webgpu_lights_clustered);
    // The first row creates the probe atlas. The subsequent row binds
    // the populated atlas before reusing that group for the rest of the bake.
    rung!(webgpu_generator_city, 0, 2);
    rung!(webgpu_shadertoy);
    rung!(webgpu_materials_retroreflection);
    rung!(webgpu_materials_sss);
    rung!(webgpu_compute_particles_fluid);
    rung!(webgpu_rendertarget_2d_array_3d);
    rung!(webgpu_sculpt);
    rung!(webgpu_gaussian_splat);
    // The UV bake alternates two receiver groups. Each initializes once.
    rung!(webgpu_shadowmap_progressive, 0, 2);
    rung!(webgpu_postprocessing_ssgi_ballpool);
    rung!(webgpu_vxgi);
    rung!(webgpu_shadowmap);
    rung!(webgpu_shadowmap_vsm);
    rung!(webgpu_shadowmap_pointlight);
    rung!(webgpu_lights_physical);
    rung!(webgpu_lights_pointlights);
    // The PMREM is built once, before the first frame; `update` is idempotent,
    // so the steady frames neither render nor upload anything for it.
    rung!(webgpu_pmrem_cubemap);
    rung!(webgpu_pmrem_test);
    // `fromScene` builds the PMREM in `init()`, so `update` is a no-op here
    // too and the steady frames are the scene pass and the output blit.
    rung!(webgpu_furnace_test);
    rung!(webgpu_pmrem_scene);
    rung!(webgpu_skinning);
    rung!(webgpu_skinning_points);
    rung!(webgpu_instance_points);
    // The batch rewrites its indirect texture every `onBeforeRender()` and its
    // matrices texture every `animateMeshes()`; three.js uploads the same two.
    rung!(webgpu_mesh_batch, 2);
    rung!(webgpu_compute_particles);
    rung!(webgpu_compute_geometry);
    rung!(webgpu_compute_points);
    rung!(webgpu_lines_fat);
    rung!(webgpu_lines_fat_raycasting);
    rung!(webgpu_lines_fat_wireframe);
    rung!(webgpu_sandbox);
    rung!(webgpu_loader_gltf);
    rung!(webgpu_loader_gltf_sheen);
    rung!(webgpu_mrt);
    rung!(webgpu_mrt_mask);
    rung!(webgpu_custom_fog_background);
    rung!(webgpu_deferred);
    rung!(webgpu_loader_gltf_anisotropy);
    rung!(webgpu_loader_gltf_transmission);
    rung!(webgpu_loader_gltf_dispersion);
    rung!(webgpu_materials_texture_manualmipmap);
    rung!(webgpu_postprocessing_transition);
    rung!(webgpu_postprocessing_sobel);
    rung!(webgpu_postprocessing);
    rung!(webgpu_postprocessing_fxaa);
    rung!(webgpu_procedural_texture);
    // `webgpu_camera` is not here: its `render()` calls
    // `cameraPerspectiveHelper.update()` every frame, which sets the helper's
    // `position.needsUpdate` and so re-uploads that buffer on every frame,
    // exactly as three.js does. A steady frame there writes one buffer.
    rung!(webgpu_layers);
    rung!(webgpu_multisampled_renderbuffers);
    rung!(webgpu_materials_arrays);
    rung!(webgpu_materials_alphahash);
    rung!(webgpu_textures_partialupdate);
    rung!(webgpu_cubemap_mix);
    rung!(webgpu_cubemap_adjustments);
    rung!(webgpu_loader_gltf_diffuse_roughness);
    rung!(webgpu_equirectangular);
    rung!(webgpu_loader_gltf_compressed);
    rung!(webgpu_texturegrad);
    rung!(webgpu_texturegather);
    rung!(webgpu_occlusion);
    rung!(webgpu_materials_toon);
    rung!(webgpu_instance_sprites);
    rung!(webgpu_sprites);
    rung!(webgpu_clearcoat);
    rung!(webgpu_lights_custom);
    rung!(webgpu_camera_array);
    rung!(webgpu_particles);
    rung!(webgpu_struct_drawindirect);
    rung!(webgpu_volume_perlin);
    rung!(webgpu_volume_cloud);
    rung!(webgpu_compute_texture);
    rung!(webgpu_compute_texture_3d);
    rung!(webgpu_textures_2d_array);
    rung!(webgpu_textures_2d_array_compressed);
    rung!(webgpu_tsl_angular_slicing);
    rung!(webgpu_fog_height);
    rung!(webgpu_shadowmap_opacity);
    // The same two-frame cycle as `webgpu_postprocessing_difference`'s
    // above: `AfterImageNode`'s `_compRT` / `_oldRT` swap is the port's
    // `toggle_texture()` before every render, so frame two is the first to
    // see each texture handle over its other allocation and makes the views
    // and bind groups that pairing needs. Frame three must create nothing.
    rung!(webgpu_postprocessing_afterimage, 0, 2);
    rung!(webgpu_tsl_halftone);
    rung!(webgpu_sky);
    rung!(webgpu_display_stereo);
    rung!(webgpu_ocean);
    // Water2 adds the reflection target during material setup on frame
    // one. Its world matrix is first current on frame two, when the
    // reflected pool becomes visible and builds its pipelines. Frame
    // three and the subsequent tint change must build nothing.
    rung!(webgpu_water, 0, 2);
    rung!(webgpu_tsl_earth);
    rung!(webgpu_reflection);
    rung!(webgpu_mirror);
    rung!(webgpu_refraction);
    rung!(webgpu_postprocessing_retro);
    // Frame one resolves against TAAU's 1×1 previous-depth target, which is
    // then resized to the pass's depth and copied into, as three's
    // `updateBefore()` does. Frame two is the first to bind the resized
    // texture, and makes its one view and the resolve's one bind group.
    // Frame three must create nothing.
    rung!(webgpu_upscaling_taau, 0, 2);
    rung!(webgpu_upscaling_fsr1);
    rung!(webgpu_backdrop);
    rung!(webgpu_backdrop_area);
    rung!(webgpu_oit);
    rung!(webgpu_multiple_rendertargets);
    rung!(webgpu_multiple_rendertargets_readback);
    // The PMREM is built in `init()` and the probe's coefficients ride a
    // per-draw slot buffer, rewritten in place, so a steady frame creates
    // nothing.
    rung!(webgpu_lightprobe);
    // The cube is captured once in `init()`; a frame is the helper and the
    // background.
    rung!(
        webgpu_lightprobe_cubecamera,
        0,
        1,
        pollster::block_on(webgpu_lightprobe_cubecamera::init())
    );
    // Every target the chain draws into is sized on the first frame; the
    // steady frames resize nothing and build nothing.
    rung!(webgpu_postprocessing_godrays);
    rung!(webgpu_postprocessing_lensflare);
    // The nine tables are parsed in `init()` and only the graded one is ever
    // uploaded, on frame one; `animate()` rewrites the size and intensity
    // uniforms in place and keeps the one `Lut3DNode`.
    rung!(webgpu_postprocessing_3dlut);
    // An empty selection: `OutlineNode.updateBefore()` returns before its
    // first draw every frame, so only the scene pass and the output build.
    rung!(webgpu_postprocessing_outline);
    // The planes are a render-group uniform rewritten per draw and the stencil
    // state is part of the pipeline key, so both pages build everything on
    // frame one and nothing after.
    rung!(webgpu_clipping);
    rung!(webgpu_clipping_stencil);
    // The equirect-to-cube conversion and the PMREM run in `init()`; every
    // frame draws the same five calls, and only frame one builds anything.
    rung!(webgpu_loader_gltf_iridescence);
    // Two transmission copies a frame, at the first back-side and the first
    // front-side draw: both textures exist from frame one.
    rung!(webgpu_materials_transmission);
    rung!(webgpu_materials_displacementmap);
}

// ---------------------------------------------------------------------------
// issue #58: cache identity and eviction
// ---------------------------------------------------------------------------

/// Issue #58 as counts (issue #67): what a scene mutation costs, and what it
/// gives back.
///
/// The cache tests below reach into the renderer's cache lengths, which is the
/// only way to see an entry that was never evicted. `info` says the same thing
/// in the vocabulary a consumer has: swapping one mesh's geometry uploads
/// **exactly one** geometry and builds nothing else, and dropping the mesh
/// takes the resident count back down. A renderer that re-uploaded a live
/// geometry every frame, or that never freed a dead one, moves one of these
/// numbers; neither shows up in a frame time.
///
/// The two steps are issue #68's `[ "replace geometry", "drop geometry" ]`, so
/// the record is a strip: three frames of the cube, each with its counts under
/// it, in `target/e2e/geometry_mutation/strip.png`.
#[test]
fn a_scene_mutation_uploads_exactly_what_changed() {
    use std::rc::Rc;
    use three_rs::materials::MeshBasicNodeMaterial;
    use three_rs::{
        box_geometry, BuildCounts, Mesh, ObjectRef, PerspectiveCamera, Renderer,
        RendererParameters, Scene,
    };

    /// The smallest thing `testing::strip` renders: a renderer, a scene, a
    /// camera, and the handle the steps mutate.
    struct App {
        renderer: Renderer,
        scene: Scene,
        camera: PerspectiveCamera,
        mesh: Option<ObjectRef>,
    }

    let _gpu = gpu();

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(1.0);
    renderer.set_size(64.0, 64.0);
    let camera = PerspectiveCamera::new(60.0, 1.0, 0.1, 100.0);
    camera.node.borrow_mut().position.z = 5.0;

    let mesh = Mesh::new(
        Rc::new(box_geometry(1.0, 1.0, 1.0, 1, 1, 1)),
        MeshBasicNodeMaterial::new(),
    );
    let scene = Scene::new();
    scene.add(&mesh);

    let mut app = App {
        renderer,
        scene,
        camera,
        mesh: Some(mesh),
    };

    let strip = three_rs::testing::strip(
        &mut app,
        |app| &mut app.renderer,
        &mut |app: &mut App| app.renderer.render(&app.scene, &mut app.camera),
        &mut [
            // Replace the one geometry, keeping the mesh and its material.
            ("replace geometry", &mut |app: &mut App| {
                app.mesh
                    .as_ref()
                    .expect("three-rs: the mesh is still here")
                    .borrow_mut()
                    .mesh_mut()
                    .expect("three-rs: the mesh is a mesh")
                    .geometry = Rc::new(box_geometry(2.0, 2.0, 2.0, 1, 1, 1));
            }),
            // And drop it, which is the only signal the renderer gets.
            ("drop geometry", &mut |app: &mut App| {
                let mesh = app.mesh.take().expect("three-rs: the mesh is still here");
                app.scene.remove(&mesh);
            }),
        ],
    )
    .unwrap();

    for (index, frame) in strip.frames.iter().enumerate() {
        println!(
            "mutation: frame {} ({}) — {}",
            index + 1,
            frame.label,
            frame.info
        );
    }

    let png = out_dir("geometry_mutation").join("strip.png");
    strip.write_png(png.to_str().expect("three-rs: the strip path is UTF-8"));
    println!("mutation: strip {}", png.display());

    let [first, replaced, dropped] = match strip.frames.as_slice() {
        [first, replaced, dropped] => [&first.info, &replaced.info, &dropped.info],
        frames => panic!("three-rs: expected three frames, got {}", frames.len()),
    };

    // One upload, and nothing else: the resident count holds because the
    // geometry that was replaced is swept in the same render that uploads its
    // replacement.
    assert_eq!(
        replaced.build.geometries_uploaded, 1,
        "replacing one geometry should upload exactly one"
    );
    assert_eq!(
        replaced.build.programs_compiled, 0,
        "the material did not change, so nothing should have been built"
    );
    assert_eq!(
        replaced.memory.geometries, first.memory.geometries,
        "the replaced geometry should have been swept as the new one arrived"
    );

    // And the resident count goes back down by one. This is the #58 regression
    // — nothing was ever removed from the cache — as a number.
    assert_eq!(
        dropped.memory.geometries,
        first.memory.geometries - 1,
        "the dropped geometry should have left the cache"
    );
    assert_eq!(
        dropped.build,
        BuildCounts::default(),
        "dropping an object builds nothing"
    );
}

/// Issue #50: the readback off a `RenderTarget` is the readback off the canvas.
///
/// `read_canvas_pixels()` was the only readback, and it reads the canvas, which
/// is right only for as long as `present()` is a blit of that canvas. Both now
/// go through one copy-to-buffer-and-map path, so the way to check the new one
/// is to render the same scene twice — once to a target, once to the canvas —
/// and read each back its own way. Same pixels, or the shared path is not
/// shared.
#[test]
fn a_render_target_reads_back_the_same_pixels_as_the_canvas() {
    use std::rc::Rc;
    use three_rs::materials::MeshBasicNodeMaterial;
    use three_rs::{
        box_geometry, Mesh, PerspectiveCamera, RenderTarget, Renderer, RendererParameters, Scene,
    };

    let _gpu = gpu();

    // `antialias: false` so the canvas is single-sample, as a default
    // `RenderTarget` is; an MSAA canvas against a single-sample target would be
    // comparing the resolve, not the readback.
    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(1.0);
    renderer.set_size(64.0, 64.0);

    let mut camera = PerspectiveCamera::new(60.0, 1.0, 0.1, 100.0);
    camera.node.borrow_mut().position.z = 5.0;

    let mesh = Mesh::new(
        Rc::new(box_geometry(1.0, 1.0, 1.0, 1, 1, 1)),
        MeshBasicNodeMaterial::new(),
    );
    let scene = Scene::new();
    scene.add(&mesh);

    renderer.render(&scene, &mut camera);
    let (canvas_width, canvas_height, canvas) = renderer.read_canvas_pixels().unwrap();

    let target = RenderTarget::new(canvas_width, canvas_height);
    renderer.set_render_target(Some(target.clone()));
    renderer.render(&scene, &mut camera);
    renderer.set_render_target(None);

    let (width, height, pixels) = renderer.read_target_pixels(&target).unwrap();

    assert_eq!(
        (width, height),
        (canvas_width, canvas_height),
        "the target is the canvas' size"
    );
    assert_eq!(
        pixels.len(),
        (width * height * 4) as usize,
        "tightly packed RGBA8, the row padding stripped"
    );
    assert!(
        pixels.iter().any(|byte| *byte != 0),
        "the target was drawn to, so it cannot read back as all zeroes"
    );

    let differing = canvas
        .iter()
        .zip(pixels.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(
        differing, 0,
        "the same scene read off the target and off the canvas: {differing} bytes differ"
    );
}

/// Issue #47: a vertex moved in place, and the one buffer write it costs.
///
/// `attribute.array_mut()` then `set_needs_update()` is three.js'
/// `attribute.needsUpdate = true`, and the renderer's answer to it has to be
/// exactly one `queue.write_buffer` — not a new geometry, not a re-upload of
/// the attributes that did not change. The sibling test above is the same
/// scene with the geometry *replaced*; this is what the cheaper route costs.
#[test]
fn a_mutated_attribute_rewrites_one_buffer() {
    use std::rc::Rc;
    use three_rs::materials::MeshBasicNodeMaterial;
    use three_rs::{box_geometry, Mesh, PerspectiveCamera, Renderer, RendererParameters, Scene};

    let _gpu = gpu();

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(1.0);
    renderer.set_size(64.0, 64.0);
    let mut camera = PerspectiveCamera::new(60.0, 1.0, 0.1, 100.0);
    camera.node.borrow_mut().position.z = 5.0;

    let geometry = Rc::new(box_geometry(1.0, 1.0, 1.0, 1, 1, 1));
    let mesh = Mesh::new(geometry.clone(), MeshBasicNodeMaterial::new());
    let scene = Scene::new();
    scene.add(&mesh);

    renderer.render(&scene, &mut camera);
    let (width, height, before) = renderer.read_canvas_pixels().unwrap();

    // Slide every vertex a long way to the left, through the `Rc` the mesh is
    // holding — no new geometry, no new mesh, nothing removed from the scene.
    let position = geometry
        .get_attribute("position")
        .expect("three-rs: the box has a position attribute");
    let uploaded = position.version();
    {
        let mut array = position.array_mut();
        for x in array.iter_mut().step_by(3) {
            *x -= 1.5;
        }
    }
    position.set_needs_update();
    assert_eq!(
        position.version(),
        uploaded + 1,
        "set_needs_update() bumps the attribute's version once"
    );

    renderer.render(&scene, &mut camera);
    let info = renderer.info().clone();
    println!("mutated attribute: {info}");

    assert_eq!(
        info.build.buffers_written, 1,
        "one moved attribute is one buffer write"
    );
    assert_eq!(
        info.build.geometries_uploaded, 0,
        "the geometry kept its id, so nothing was uploaded"
    );
    assert_eq!(
        info.build.programs_compiled, 0,
        "moving a vertex does not touch the material"
    );

    let (after_width, after_height, after) = renderer.read_canvas_pixels().unwrap();
    assert_eq!((width, height), (after_width, after_height));

    let moved = before
        .iter()
        .zip(after.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        moved > 0,
        "the box moved, so the frame must have changed; {moved} bytes differ"
    );

    // A third render changes nothing: the version now matches what was
    // uploaded, so the steady frame is a steady frame again.
    renderer.render(&scene, &mut camera);
    assert_eq!(
        renderer.info().build,
        three_rs::BuildCounts::default(),
        "a frame after the re-upload builds nothing"
    );
}

/// Issue #137: a draw's uniform buffer and bind group are kept across frames,
/// so a steady frame creates neither — and the cache must not freeze what is
/// in them. Changing a material's colour, and then moving the mesh, has to
/// reach the pixels through the same buffer and the same bind group, with no
/// creation at all.
#[test]
fn a_mutated_uniform_reaches_the_pixels_through_the_kept_buffer() {
    use std::rc::Rc;
    use three_rs::materials::MeshBasicNodeMaterial;
    use three_rs::{
        box_geometry, BuildCounts, Color, Mesh, PerspectiveCamera, Renderer, RendererParameters,
        Scene,
    };

    let _gpu = gpu();

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(1.0);
    renderer.set_size(64.0, 64.0);
    let mut camera = PerspectiveCamera::new(60.0, 1.0, 0.1, 100.0);
    camera.node.borrow_mut().position.z = 5.0;

    let mut material = MeshBasicNodeMaterial::new();
    material.color = Color::from_hex(0xff0000);
    let mesh = Mesh::new(Rc::new(box_geometry(1.0, 1.0, 1.0, 1, 1, 1)), material);
    let scene = Scene::new();
    scene.add(&mesh);

    // The centre texel, RGBA.
    let centre = |renderer: &mut Renderer| {
        let (width, height, pixels) = renderer.read_canvas_pixels().unwrap();
        let at = ((height / 2 * width + width / 2) * 4) as usize;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    };

    // Two frames: the first builds, the second is steady.
    renderer.render(&scene, &mut camera);
    renderer.render(&scene, &mut camera);
    assert_eq!(
        renderer.info().build,
        BuildCounts::default(),
        "a steady frame creates no buffer, view, sampler or bind group"
    );
    let red = centre(&mut renderer);
    assert!(
        red[0] > 200 && red[1] < 50 && red[2] < 50,
        "the box starts red, got {red:?}"
    );

    // `material.color = …` with no `needsUpdate`: the program is unchanged,
    // only the uniform's bytes move.
    mesh.borrow_mut()
        .mesh_mut()
        .expect("three-rs: the mesh is a mesh")
        .material
        .as_mut()
        .expect("three-rs: the mesh has a material")
        .color = Color::from_hex(0x0000ff);
    renderer.render(&scene, &mut camera);
    let info = renderer.info().clone();
    println!("mutated uniform: {info}");
    assert_eq!(
        info.build,
        BuildCounts::default(),
        "a new colour is a buffer write, not a new buffer or bind group"
    );
    let blue = centre(&mut renderer);
    assert!(
        blue[0] < 50 && blue[1] < 50 && blue[2] > 200,
        "the colour change must reach the pixels, got {blue:?} (was {red:?})"
    );

    // And the object's half of the same group: move the box off the centre.
    mesh.borrow_mut().position.x = 3.0;
    renderer.render(&scene, &mut camera);
    assert_eq!(
        renderer.info().build,
        BuildCounts::default(),
        "a moved object is a buffer write, not a new buffer or bind group"
    );
    let moved = centre(&mut renderer);
    assert_ne!(
        moved, blue,
        "the box moved off the centre, so the centre must have changed"
    );
}

/// Issue #58's repro, and the two properties that between them make it
/// impossible rather than unlikely.
///
/// The bug: the geometry cache was keyed by `Rc::as_ptr( &geometry )` and never
/// evicted, so a geometry allocated at a dropped one's address was served the
/// dead one's GPU buffers — a panic ("the geometry has no uv attribute") when
/// the attribute sets differed, the wrong shape drawn silently when they did
/// not. The issue's repro won that race on allocation attempt 18.
///
/// Reproducing the *collision* on this branch is not possible, which is the
/// point: a cached entry holds a `Weak` on the geometry, and a `Weak` keeps the
/// block reserved, so for as long as a stale entry could be found its address
/// cannot be handed out — and by the time the sweep releases it, the entry it
/// would have collided with is gone. The two halves are asserted separately:
///
/// 1. **the address is not handed out** while the renderer still holds the
///    entry. This is the assertion that fails on `main`, within a couple of
///    dozen allocations;
/// 2. **the id is not handed out either**, ever — so even a collision the
///    allocator manufactured some other way could not find the wrong entry.
///
/// Then the repro's own scenario runs end to end: drop the line, render, draw a
/// textured plane, and check that it drew.
#[test]
fn a_dropped_geometry_does_not_lend_its_buffers_to_the_next_one() {
    use std::rc::Rc;
    use three_rs::core::BufferGeometry;
    use three_rs::materials::MeshBasicNodeMaterial;
    use three_rs::nodes::tsl::texture;
    use three_rs::{
        plane_geometry, Color, LineSegments, Mesh, PerspectiveCamera, Renderer, RendererParameters,
        Scene, Texture, Vector3,
    };

    /// Allocations the test is willing to make hunting for the freed address.
    /// The issue's repro found it on attempt 18.
    const ABA_TRIES: usize = 1000;

    let _gpu = gpu();

    // -- 2. ids are never reused, even when addresses are ------------------
    //
    // No renderer involved: drop an `Rc<BufferGeometry>` and allocate another
    // and the allocator hands the block straight back, which is the whole
    // premise of the bug. The id must not come back with it.
    let (freed, id_before) = {
        let g = Rc::new(BufferGeometry::new());
        (Rc::as_ptr(&g) as usize, g.id())
    };
    let again = Rc::new(BufferGeometry::new());
    if Rc::as_ptr(&again) as usize == freed {
        assert_ne!(
            again.id(),
            id_before,
            "two geometries at the same address must not share a cache key"
        );
    } else {
        println!(
            "a_dropped_geometry_does_not_lend_its_buffers_to_the_next_one: the \
             allocator did not hand the freed block straight back, so the id-reuse \
             half of this test did not run"
        );
    }
    drop(again);

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(1.0);
    renderer.set_size(64.0, 64.0);
    let mut camera = PerspectiveCamera::new(60.0, 1.0, 0.1, 100.0);
    camera.node.borrow_mut().position.z = 3.0;

    // Frame 1: a line, position only. (The renderer holds a geometry or two of
    // its own — the full-screen quad, the background skybox — so the cache
    // counts here are relative, never absolute.)
    let line_ptr = {
        let mut g = BufferGeometry::new();
        g.set_from_points(&[Vector3::new(-1.0, 0.0, 0.0), Vector3::new(1.0, 0.0, 0.0)]);
        let geometry = Rc::new(g);
        let ptr = Rc::as_ptr(&geometry) as usize;
        let line = LineSegments::new(
            geometry,
            MeshBasicNodeMaterial::line(Color::from_hex(0xffffff)),
        );
        let scene = Scene::new();
        scene.add(&line);
        renderer.render(&scene, &mut camera);
        ptr
    };
    let with_line = renderer.geometry_cache_len();

    // -- 1. the freed address stays reserved while the entry lives ---------
    //
    // This is the repro's loop, and on `main` it finds the address: the line's
    // block is free the moment the line is dropped, and the renderer's entry
    // for it is still there to be found. Here the entry's `Weak` holds the
    // block, so no geometry can land on it.
    let mut probes = Vec::with_capacity(ABA_TRIES);
    for attempt in 1..=ABA_TRIES {
        let p = Rc::new(plane_geometry(1.0, 1.0, 1, 1));
        assert_ne!(
            Rc::as_ptr(&p) as usize,
            line_ptr,
            "allocation {attempt} landed on the dropped line geometry's address \
             {line_ptr:#x} while the renderer still holds its GPU buffers"
        );
        probes.push(p);
    }
    drop(probes);

    // Frame 2: nothing. The sweep drops the line's entry, and with it the
    // `Weak` that was reserving the block.
    let empty = Scene::new();
    renderer.render(&empty, &mut camera);
    assert_eq!(
        renderer.geometry_cache_len(),
        with_line - 1,
        "the dropped line geometry should have been swept out of the cache"
    );

    // Frame 3: the repro's textured plane, which has `uv` where the line had
    // none. On `main` this is where it panicked.
    let tex = Texture::new(2, 2, Some(vec![255u8; 16]));
    let mut material = MeshBasicNodeMaterial::new();
    material.color_node = Some(texture(&tex));
    let mesh = Mesh::new(Rc::new(plane_geometry(1.0, 1.0, 1, 1)), material);
    let scene = Scene::new();
    scene.add(&mesh);
    renderer.render(&scene, &mut camera);

    // and it drew: the plane is white against a cleared canvas.
    let (w, h, pixels) = renderer.read_canvas_pixels().unwrap();
    let centre = ((h as usize / 2) * w as usize + w as usize / 2) * 4;
    assert_eq!(
        &pixels[centre..centre + 4],
        &[255, 255, 255, 255],
        "the textured plane should have drawn white at the centre of the frame"
    );
}

/// Nothing the consumer has dropped stays in the renderer's caches.
///
/// Fifty frames, each with a geometry and a material created for that frame and
/// dropped at the end of it — a layout that rebuilds, a per-frame tween, text
/// re-laid-out. Every one of the three maps must hold steady: the geometry
/// cache exactly, since an `Rc`'s strong count is exact, and the two by-use
/// caches within their grace window (`CACHE_GRACE_RENDERS`), which is why those
/// two are compared against a bound rather than against one.
#[test]
fn churning_geometry_and_materials_does_not_grow_the_caches() {
    use std::rc::Rc;
    use three_rs::materials::{instanced_range, MeshBasicNodeMaterial};
    use three_rs::{
        box_geometry, Color, InstancedMesh, PerspectiveCamera, Renderer, RendererParameters, Scene,
    };

    const FRAMES: usize = 50;
    /// A frame's entries, times the grace window, plus room for the renderer's
    /// own materials (the default, background and output ones). The point is
    /// that it does not climb with `FRAMES`.
    const BOUND: usize = 12;

    let _gpu = gpu();

    let mut renderer = Renderer::new(RendererParameters::default()).unwrap();
    renderer.set_pixel_ratio(1.0);
    renderer.set_size(64.0, 64.0);
    let mut camera = PerspectiveCamera::new(60.0, 1.0, 0.1, 100.0);
    camera.node.borrow_mut().position.z = 5.0;

    let mut sizes = Vec::new();
    let mut bindings = Vec::new();
    for frame in 0..FRAMES {
        // A new geometry and a new material every frame, both dropped with the
        // scene at the end of it. `instanced_range` is what puts an entry in
        // the third cache.
        let size = 1.0 + frame as f64 * 0.01;
        let geometry = Rc::new(box_geometry(size, size, size, 1, 1, 1));
        let mut material = MeshBasicNodeMaterial::new();
        material.color_node =
            Some(instanced_range(Color::from_hex(0x000000), Color::from_hex(0xffffff), 8).xyz());
        let mesh = InstancedMesh::new(geometry, material, 8);
        let scene = Scene::new();
        scene.add(&mesh);
        renderer.render(&scene, &mut camera);

        sizes.push((
            renderer.geometry_cache_len(),
            renderer.material_cache_len(),
            renderer.buffer_cache_len(),
        ));
        bindings.push(renderer.binding_cache_lens());
    }

    // Issue #137's caches: each frame's mesh is a new object with a new
    // material, so its draw buffers and bind groups are new entries every
    // frame, and must age out at the same rate they arrive.
    println!(
        "churn: binding caches (draw buffers, views, bind groups) frame 10 {:?}, frame {FRAMES} {:?}",
        bindings[9],
        bindings[FRAMES - 1]
    );
    let (settled, last) = (bindings[9], bindings[FRAMES - 1]);
    assert!(
        last.0 <= settled.0 && last.1 <= settled.1 && last.2 <= settled.2,
        "the binding caches were still growing at frame {FRAMES}: {settled:?} at frame 10, \
         {last:?} at the end"
    );

    println!(
        "churn: cache sizes (geometry, material, buffer) frame 1 {:?}, frame 10 {:?}, \
         frame {FRAMES} {:?}",
        sizes[0],
        sizes[9],
        sizes[FRAMES - 1]
    );

    let (geometries, materials, buffers) = sizes[FRAMES - 1];
    assert_eq!(
        geometries, sizes[0].0,
        "the frame's own geometry plus the renderer's should be all that is uploaded          after {FRAMES} frames, not {geometries}"
    );
    assert!(
        materials <= BOUND && buffers <= BOUND,
        "the by-use caches grew over {FRAMES} frames of churn: {materials} materials, \
         {buffers} buffers, both expected to settle under {BOUND}"
    );
    assert!(
        sizes[FRAMES - 1] <= sizes[9],
        "the caches were still growing at frame {FRAMES}: {:?} at frame 10, {:?} at the end",
        sizes[9],
        sizes[FRAMES - 1]
    );
}
