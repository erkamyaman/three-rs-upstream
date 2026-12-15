# three.js → three-rs parity

This matrix judges every exported name in three.js revision 5f610f5 (r187) — `src/`, the TSL exports and `examples/jsm` addons, 1317 rows — against three-rs `main` at 22d8630. A row counts as **Present** only when a QUnit port, a bit-exact oracle (the WGSL gates that diff generated shaders against three's own dumps count) or a graded e2e example verifies it, **Partial** when it exists but has a named gap or its only check is an ungraded example (a TSL function called by material or renderer code that graded examples render counts as verified), **Absent** when there is no definition (a name in a comment or TODO counts as Absent), and **N.A.** when it cannot apply to a native WebGPU port; coverage percentages leave N.A. rows out.

## Changes since the snapshot

This table preserves the upstream snapshot and its totals. The historical
`BezierInterpolant` and `KeyframeTrack` rows below predate the playable
[Bézier tracks](verification.md#play-a-clip). See
`tests/animation_keyframe_track.rs` and `tests/animation_animation_mixer.rs`
for the current checks. No new WebGPU page is counted for that change.

The current WebGPU suite adds 55 graded scenes to the original 100. The 215
gradeable pages comprise 155 graded entries, 56 ignored reference tests
and 4 other pages. An entry in the suite can still fail on a given GPU.
Run the [verification steps](verification.md#four-webgpu-scenes) to check
the new entries on your machine.

The table below supersedes the corresponding older rows for the listed
features. The export totals under Summary remain a historical snapshot.
An implementation of one path does not imply all overloads work.

| Area | Current support | Evidence |
| --- | --- | --- |
| Math and time | MathUtils random functions, UUIDs, proper Euler angles, normalized components, Clock and FrustumArray | `math_native`, `core_clock`, `math_frustum_array` |
| Objects | LOD levels, hysteresis, selection, cloning and raycasting. No JSON serialization | `objects_lod`, render list unit test |
| Geometry | EdgesGeometry, WireframeGeometry, BoxLineGeometry, wide wireframes and line distances | `geometries_edges`, `webgpu_lines_fat_wireframe` |
| Texture utilities | contain, cover, fill, byte lengths, block rounding and nearest-filtered red data arrays | `extras_texture_utils`, `webgpu_textures_2d-array` |
| Loading | AnimationLoader, Cache, Loader, LoaderUtils, default and explicit LoadingManager, synchronous FileLoader for local and preloaded assets | `loaders_animation`, `loaders_manager` |
| Mesh files | STL and PLY with binary and text decoding. PLY stores double values as Float32. Invalid data and polygons larger than quads are rejected | `loaders_stl`, `loaders_ply` |
| JSON and Phong | ObjectLoader for a single static mesh. MaterialLoader for Phong with local textures. Phong consumes light and specular maps | `loaders_object`, `webgpu_materials_lightmap` |
| Physical materials | glTF dispersion and per-channel transmission, including the dispersion uniform | `gltf_loader`, `webgpu_loader_gltf_dispersion` |
| Animated glTF | Bind unnamed single-primitive mesh tracks and update ordinary mesh weights. Decode normalized animation data as Float32 before interpolation | `gltf_meshopt`, `gltf_loader`, `webgpu_morphtargets_face` |
| Material inputs | Vertex displacement in visible, override and shadow draws, parallax UV with mapped normals, linear output for offscreen masks | `renderer_material_map`, `nodes_tsl_batch`, `webgpu_mrt_mask` |
| Environment and volume | Ground projection, tone mapping and cloud volume sampling | `webgpu_materials_envmaps_groundprojected`, `webgpu_tonemapping`, `webgpu_volume_cloud` |
| Storage texture feedback | Two half-float textures with alternating compute passes and a reset clock | `pingpong_blurs_the_previous_frame_and_defers_reseeding` |

## Summary

| area | rows | Present | Partial | Absent | N.A. | Present of applicable |
|---|---|---|---|---|---|---|
| math | 29 | 26 | 2 | 1 | 0 | 90% |
| core | 29 | 11 | 8 | 7 | 3 | 42% |
| geometries | 21 | 19 | 0 | 2 | 0 | 90% |
| extras | 21 | 17 | 0 | 2 | 2 | 89% |
| animation | 14 | 13 | 1 | 0 | 0 | 93% |
| cameras | 6 | 6 | 0 | 0 | 0 | 100% |
| scenes | 3 | 3 | 0 | 0 | 0 | 100% |
| objects | 14 | 12 | 0 | 1 | 1 | 92% |
| lights | 11 | 7 | 1 | 3 | 0 | 64% |
| helpers | 13 | 9 | 4 | 0 | 0 | 69% |
| audio | 5 | 0 | 0 | 0 | 5 | — |
| materials | 36 | 4 | 19 | 11 | 2 | 12% |
| textures | 18 | 8 | 4 | 1 | 5 | 62% |
| loaders | 20 | 2 | 2 | 12 | 4 | 12% |
| renderers | 39 | 10 | 8 | 3 | 18 | 48% |
| nodes | 141 | 101 | 27 | 8 | 5 | 74% |
| tsl | 683 | 567 | 50 | 41 | 25 | 86% |
| addons/controls | 11 | 1 | 6 | 4 | 0 | 9% |
| addons/loaders | 71 | 9 | 3 | 59 | 0 | 13% |
| addons/postprocessing | 30 | 0 | 0 | 0 | 30 | — |
| addons/other | 102 | 15 | 4 | 60 | 23 | 19% |
| **total** | **1317** | **840** | **139** | **215** | **123** | **70%** |

TSL by family:

| family | rows | Present | Partial | Absent | N.A. |
|---|---|---|---|---|---|
| math | 109 | 108 | 1 | 0 | 0 |
| operators | 68 | 51 | 1 | 2 | 14 |
| conditionals/flow | 13 | 9 | 1 | 3 | 0 |
| textures | 23 | 17 | 1 | 5 | 0 |
| lighting/material | 121 | 100 | 8 | 13 | 0 |
| accessors | 95 | 79 | 8 | 7 | 1 |
| display/postprocessing | 75 | 62 | 7 | 6 | 0 |
| compute/storage | 53 | 46 | 7 | 0 | 0 |
| materialx | 49 | 48 | 0 | 1 | 0 |
| utils | 77 | 47 | 16 | 4 | 10 |

Graded examples: 155 (the rows of the README's graded table, `webgpu_textures_2d-array_compressed` among them; its `rung!` spells the name with an underscore). 56 more have opt-in screenshot tests because the reference also fails in Three on the hardware listed below or the scene requires an external decoder. A row whose only check is one of those is Partial.

### Pages

three ships 231 `webgpu_*` pages at 5f610f5. The README headline counts graded pages out of the gradeable ones, and the two tables below are what takes a page out of that denominator or keeps it out of the graded count (#293). A page is **N.A.** when no frame of it can be diffed against three's reference on a headless, session-less, media-less grading machine; the pieces of an N.A. page that are portable are judged as rows above, and the page itself is not a port target. A page is **ignored** when it is ported and its e2e test exists but is `#[ignore]`d because three.js itself fails its own reference screenshot on a tested GPU or the example requires an external decoder. The original 15 results use Intel Iris Xe, Mesa 25.3, Vulkan. The ping-pong, point light, particle, storage buffer, bitonic sort, centroid sampling, projector, area light, box-projected reflection, bird, attractor, material capture, cloth, reduction, linked particle, KTX2 gallery, MaterialX noise, compute rasterizer, custom fog, instanced morphs, HDR, volumetric light, fire, depth panels, video, generated city, ShaderToy, particle fluid, Sponza, array render target, progressive shadow, IBL, ball pool, HTML texture, MaterialX, VXGI and individual skinning results use Apple M4 Metal. Of the 17 pages #293 lists, 16 are N.A. and one (`webgpu_sandbox`) turns out to be an ordinary scene and now passes the grader. In total, 56 pages are ignored. The suite grades 155 of the 215 gradeable pages.

Three's own `test/e2e/puppeteer.js` still screenshots 13 of the 17 (it excepts only the three TSL editors and `webgpu_compute_audio`), so most have a reference JPEG; the third column says what that JPEG is a picture of and why diffing the port against it would not verify the page.

| page | verdict | why | what three's reference shows | portable pieces |
|---|---|---|---|---|
| `webgpu_xr_cubes` | N.A. | needs an immersive XR session (`renderer.xr`, `XRButton`); the page's content is the session's stereo layers and the controller input | the desktop fallback frame: the cube field through a mono camera, no XR | none beyond what the graded cube and instancing pages cover |
| `webgpu_xr_native_layers` | N.A. | needs a session with `XRWebGLBinding` layers (`renderer.xr`, `VRButton`); the quad, cylinder and equirect layers only exist inside it | the desktop fallback frame without the layers | none; native layers are an XR-only API |
| `webgpu_xr_rollercoaster` | N.A. | needs a session (`renderer.xr`, `VRButton`); the ride advances on `performance.now()` inside the animation loop | the desktop fallback frame at whatever time the screenshot landed | the `RollerCoaster` geometries are one addon row (Absent) |
| `webgpu_xr_shadows` | N.A. | needs a session (`renderer.xr`, `VRButton`); the controllers cast the shadows | the desktop fallback frame | shadow maps are graded by the `webgpu_shadowmap*` pages |
| `webgpu_tsl_editor` | N.A. | a Monaco editor page: the output is the DOM editor and its compiled-shader text, not a renderer frame; three excepts it from its own e2e | not graded by three | the TSL transpiler addon has no row yet; the WGSL text itself is what the port's dump gates compare |
| `webgpu_tsl_transpiler` | N.A. | a Monaco editor page: GLSL in, TSL out, no renderer frame; three excepts it | not graded by three | the transpiler addon has no row yet |
| `webgpu_tsl_graph` | N.A. | an `Inspector` TSL-graph panel (`three/addons/inspector`) over a glTF scene, with the panel in the viewport; three excepts it | not graded by three | the scene itself is the ordinary glTF + HDR path the graded loader pages cover; the inspector is DOM |
| `webgpu_sandbox` | gradeable | #293 lists it among the tooling UIs, but it is a plain scene: a `MeshBasicNodeMaterial` box with a UV texture mixed with `checker()` on a `time`-scrolled UV, a sphere displaced by a texture, a `DataTexture` plane, a KTX2 plane with `oscSine()` emissive and alpha test, a random point cloud and a vertex-coloured line; three grades it, and every ingredient is ported and graded elsewhere | the scene at the harness's frozen time | — (grade it; its random points need the harness's seeded `Math.random`, which the other random-scene rungs already reproduce) |
| `webgpu_test_memory` | N.A. | a leak test: every frame creates, renders and disposes random spheres and lights, and the point is `renderer.info.memory` after N frames, not any one frame | one frame of random spheres | the `Renderer` row's `info` counters |
| `webgpu_performance` | N.A. | a frame-time benchmark of `compileAsync` over many materials; the frame is a normal scene but what the page measures is wall-clock | the scene after compilation | `compileAsync` belongs to the `Renderer` row; the materials are graded elsewhere |
| `webgpu_performance_renderbundle` | N.A. | a benchmark of `BundleGroup` render bundles against plain draws over thousands of random meshes, measured in ms per frame; the frame is the same either way, so a diff would verify the random scene, not the bundle | the random mesh cloud, in one of the two modes | the `BundleGroup` row (Absent) |
| `webgpu_compile_async` | N.A. | a wall-clock comparison of `compileAsync` against synchronous compilation, written to the DOM on a `setTimeout`; the frame is a plain scene | the scene after compilation | `compileAsync` belongs to the `Renderer` row |
| `webgpu_video_frame` | N.A. | needs `VideoFrame` objects from WebCodecs on a playing `<video>`; the grading machine has no media pipeline and the port has no decoder | the first decoded video frame | `VideoFrameTexture` is an N.A. texture row; the sampling path is the ordinary 2D texture path |
| `webgpu_video_panorama` | N.A. | a playing `<video>` on a sphere; the reference frame is whichever frame the browser had decoded when the screenshot landed | one decoded frame of the panorama video | `VideoTexture` is an N.A. texture row; equirect sampling is graded by `webgpu_equirectangular` |
| `webgpu_multiple_canvas` | N.A. | one renderer drawing into a scrolled list of `<canvas>` elements through `CanvasTarget` and `renderer.setCanvasTarget()`; the output is DOM layout, and each canvas is a separate swap chain | the list of per-canvas views at their page positions | the `CanvasTarget` row (Partial: private) |
| `webgpu_multiple_elements` | N.A. | one page-sized renderer with `setScissor`/`setViewport` per `<div>` from `getBoundingClientRect`; the output is DOM layout | the scrolled list of per-element views | `setScissor`/`setViewport` are exercised by `webgpu_camera` (ignored, below) |
| `webgpu_compute_audio` | N.A. | needs an `AudioContext` and a decoded sound buffer; the compute shader processes samples and the frame is a waveform of them; three excepts it from its own e2e | not graded by three | compute storage rows; the `webgpu_compute_*` pages grade the compute path |

Ported, `#[ignore]`d. Each row gives three's own score against its reference JPEG on the grading machine, the port's score against the same JPEG, and the port's frame against three's own frame here (`tools/dump-webgpu.mjs`' `actual_full.png`, max channel difference, pixels over 2 of 255). The limit is 0.1%, 100 of 100000 pixels. #293 offers three resolutions: a looser per-page threshold with the reason recorded; a reference re-captured where three passes; or a decision that the page cannot grade here. Each e2e doc comment and `docs/<page>-progress.md` records that loosening the threshold is forbidden by the ladder's rules, so that resolution is proposed for none of them. What the pixel-identical pages need is a reference that is three's own frame on the grading GPU: the dumper already writes that frame, and a `rung!` variant that grades against `target/dump-webgpu/<page>/actual_full.png` at the same 0.1% when it exists, and skips with a reason when it does not, would turn the "ignored" verdict into "graded against three's local frame". That harness change is the proposed resolution below wherever the table says *local frame*; it is a follow-up, not part of this classification.

| page | three vs its reference | port vs reference | port vs three's local frame | failure mode | proposed resolution |
|---|---|---|---|---|---|
| `webgpu_instance_path` | 314 | 314 | identical (0) | the reference GPU's rasterisation of the path's thin triangles | local frame |
| `webgpu_postprocessing_afterimage` | 521 | 521 | identical (0) | 50000 one-pixel additive sprites; the reference's coverage differs | local frame |
| `webgpu_postprocessing_retro` | 1503 | 1503 | 4243 over 2 of 255 (max 49), all on the JPEG-textured mug and table | the mug's JPEG texture is decoded by a different decoder than the browser's; the retro quantisation amplifies the last-bit differences | cannot grade here until the texture is fed as PNG to both sides; keep ignored |
| `webgpu_upscaling_fsr1` | 703 | 698 | 690 over 2 of 255 (max 31), scattered over the model; three's own compare against three's local screenshot finds 0 | single edge pixels over the model's fine detail, the same in three's diff and the port's: the reference GPU's MSAA coverage of the half-resolution scene, which FSR upscales and sharpens | local frame |
| `webgpu_refraction` | 344 | 336 | 13 over 2 of 255 | the reference GPU's resolve of the normal-mapped backdrop edges | local frame (13 pixels is under the limit) |
| `webgpu_postprocessing` | 107 | 107 | identical (0) | 7 pixels over the limit on bloom edges | local frame |
| `webgpu_postprocessing_smaa` | 258 | 258 | identical (0) | the boxes' diagonal wireframe lines rasterise differently from the reference GPU | local frame |
| `webgpu_postprocessing_pixel` | 405 | 405 | identical (0) | `BasicShadowMap` and the pixelation edges on the reference GPU | local frame |
| `webgpu_materials_alphahash` | 3782 | 3782 | identical (0) | `fract(10000 * sin(...))` hashed alpha turns a last-bit `sin` difference into a different grain | local frame |
| `webgpu_materials_arrays` | 251 | 251 | identical (0) | MSAA-resolved silhouette edges | local frame |
| `webgpu_multisampled_renderbuffers` | 2405 | 2405 | identical (0) | the wireframe `line-list` coverage on the reference GPU | local frame |
| `webgpu_camera` | 922 | 922 | identical (0) | wireframe lines and the `CameraHelper` lines on the reference GPU | local frame |
| `webgpu_textures_anisotropy` | 9234 | 9234 | identical (0) | the reference's minified texels come from another GPU's anisotropic sampler, in both halves | local frame |
| `webgpu_upscaling_taau` | 540 | 539 | 25 over 2 of 255 (max 12) | the model's thin wires, poles and rails, drawn at half resolution, rasterise differently on the reference GPU; the diff sits along their edges | local frame (25 pixels is under the limit) |
| `webgpu_lights_custom` | 416 | 416 | identical (0) | 500000 one-pixel MSAA points; three's frame matches the reference under SwiftShader, so the reference is SwiftShader's coverage | local frame |
| `webgpu_compute_texture_pingpong` | 11169 | 11169 | identical (0) | Apple M4 Metal. The noise hash amplifies GPU differences in `sin` | [same-device comparison and GPU readback](verification.md#check-the-gpu-blur) |
| `webgpu_lights_pointlights` | 208 | 208 | identical (0) | Same 208 pixels on Apple M4. Both moving lights independently displace the mesh. | [local frame and deformation checks](verification.md#six-graded-scenes-and-two-controls) |
| `webgpu_compute_particles` | 464 | 464 | identical (0) | Both implementations draw the same particle grid on Apple M4. | [local frame and buffer checks](verification.md#six-graded-scenes-and-two-controls) |
| `webgpu_storage_buffer` | 864 | 864 | 0 first, up to 630 over four runs | Three missed 239 to 864 pixels. The final bar on the WebGPU side changes across four captures. Rust uses exactly 32 lanes for its 32 elements. | [buffer readback and timing](verification.md#storage-buffer-and-tornado) |
| `webgpu_lights_rectarealight` | 129 | 129 | 0 | Both M4 frames miss the JPEG. | Check rotation and emission independently. |
| `webgpu_materials_envmaps_bpcem` | 2698 | 2703 | 0 | The floor opts in to Adobe RGB (1998) conversion on texture load. | Switch box projection without rebuilding the probe. |
| `webgpu_tsl_compute_attractors_particles` | 2093 | 2093 | 0 | Both M4 frames miss the JPEG. | Compare the same frame and verify that moving a handle changes the next dispatch. |
| `webgpu_compute_reduce` | 1609 | 1864 | 1815 | The two GPU displays agree above the HTML panel. The Rust panel draws Droid Sans Mono outlines. | Check all six algorithms and the hover state separately. |
| `webgpu_compute_cloth` | 60477 | 60121 | 0 | The first pinned frame differs substantially from the JPEG on both paths. | Check spring and collision behavior after advancing the simulation. |
| `webgpu_tsl_vfx_linkedparticles` | 25246 | 25246 | 0 | The first spawn is dark on both paths. | Check visible links after time advances, then their decay. |
| `webgpu_materials_matcap` | 126 | 126 | 0 | Both miss the JPEG by the same amount. | Replace the EXR and restore it to check that the surface reacts. |
| `webgpu_loader_texture_ktx2` | 651 | 1738 | 1968 | All three visible 200 × 200 swatches matched byte for byte. The native layout uses a different font and card shadows. | Scroll through all three sections and resize to a single column. |
| `webgpu_materialx_noise` | 154 | 154 | 0 | Both M4 frames miss the JPEG. | Advance time and check all 21 samples. |
| `webgpu_compute_rasterizer` | 291 | 290 | 1 | The software and hardware paths differ slightly near the horizon. | Verify indirect dispatch and the two visibility buffers. |
| `webgpu_custom_fog` | 202 | 202 | 0 | The seeded terrain and forest match within tolerance. | Check the terrain and tree buffers independently. Rust refreshes shadows every frame. |
| `webgpu_instancing_morph` | 2350 | 2352 | 0 | Both M4 frames miss the JPEG. | Check independent weight rows, animation and pipeline reuse. |
| `webgpu_volume_lighting` | 460 | 550 | 93 | The first draw differs around the teapot. | Check a second draw after the Bayer texture is ready and vary light positions. |
| `webgpu_volume_lighting_rectarea` | 908 | 908 | 0 | Both miss the reference. | Vary scattering and rotate the emitter. |
| `webgpu_volume_lighting_traa` | 1188 | 1188 | 0 | Both miss the reference. | Check temporal jitter with a stationary light. |
| `webgpu_hdr` | 1089 | 2408 | 2312 | The viewer has an SDR surface and displays a different warning. | Press H to inspect highlights. Test radiance and decay on the unclipped half-float history target. Native HDR presentation is unverified. |
| `webgpu_skinning_instancing_individual` | 176 | 177 | 0 | Both snapshots miss the JPEG. | Compare GPU positions and normals against independently posed skeletons. |
| `webgpu_volume_fire` | 22043 | 22043 | 0 | Both M4 first frames miss the JPEG. | Check dye, temperature and motion on the GPU over multiple steps, plus dragging the teapot. A separate 34 ms step comparison diverged by 1384 pixels at step 119. |
| `webgpu_camera_logarithmicdepthbuffer` | 1461 | 1485 | 590 | Native captions and divider. | Drag the split, move the pointer and scroll to compare depths. |
| `webgpu_reversed_depth_buffer` | 2097 | 2206 | 1062 | Captions use a local font. | Check depth readback at long range, including the reversed clear value. |
| `webgpu_materials_video` | 0 | 0 | 0 | The native viewer requires `ffmpeg` on PATH. | Decode the pinned Sintel MP4 at 3 seconds. A separate test replaces the texture on all 200 tiles and checks motion reversal without a decoder. |
| `webgpu_generator_city` | 74268 | 74268 | 0 | Both M4 frames miss the JPEG. | Verify the generated props, tower transforms and light probe bounces separately. |
| `webgpu_shadertoy` | 5969 | 5969 | 0 | Both M4 frames miss the JPEG. | These two specific shaders were ported to WGSL ahead of time. The test checks both ends of the blend at a second resolution. |
| `webgpu_compute_particles_fluid` | 34617 | 34627 | 0 | Hardware-dependent particle positions. | Test indirect dispatch counts and momentum transfer after a pointer event. |
| `webgpu_lightprobes_sponza` | 31034 | 31162 | 131 | Shadow edges still differ. | Run `node tools/prepare-sponza.mjs` for the pinned Khronos model, then `cargo test --test renderer_lightprobes_sponza -- --ignored`. |
| `webgpu_rendertarget_2d-array_3d` | 487 | 9761 | 9945 | The browser interval had copied 53 layers by capture. The first native draw has one. | The test advances the clock and verifies both destinations. Matching the 53-layer state leaves 770 differing pixels including the native captions. |
| `webgpu_shadowmap_progressive` | 46251 | 46251 | 0 | Both M4 frames miss the JPEG. | Move the light and compare the running light map with a fresh accumulation. |
| `webgpu_compute_rasterizer_ibl` | 1673 | 1676 | 22 | Requires generated meshlets. | Run `node tools/prepare-rasterizer-ibl.mjs`, then `cargo test --test renderer_rasterizer_ibl ibl_visibility -- --ignored`. Check hardware and software queues and occlusion against previous-frame depth. |
| `webgpu_postprocessing_ssgi_ballpool` | 80051 | 80233 | 10046 | Stochastic GI and different collision order. | The native sphere solver uses fixed steps and pairwise impulses. Against 412 first-frame JS centers the RMS position error was 0.002485 and the largest was 0.013905. It does not reproduce the full Bounce engine or sleeping. |
| `webgpu_materials_texture_html` | 20794 | 18667 | 18015 | The original still shows an unpainted panel at capture time. Rust waits for the first HTML paint. | Keep the difference visible. Test the UV ray, hover, click, text editing and resize separately in headless Chromium. |
| `webgpu_loader_materialx` | 0 | 0 | 0 | Needs a separate preparation step. | Both renders use the same pinned material inputs. The original page with missing remote inputs differs from the JPEG by 16895 pixels. Test both visibility switches and glass draw order. |
| `webgpu_vxgi` | 684 | 706 | 0 | Both renders miss the JPEG. | Test bouncing light, the optional directional volume and resizing independently. |
| `webgpu_vxgi_sponza` | 10704 | 9101 | 169 | Concurrent writes to shared voxels. Two JS captures differed by 194 pixels. | Run `node tools/prepare-sponza.mjs`. Check 274627 split triangles and lighting controls in `renderer_vxgi_sponza`. |
| `webgpu_compute_birds` | 508 | 508 | 0 | Both M4 frames miss the JPEG. | Check the first frame here and velocity changes separately. Rust double buffers velocities to avoid a cross-workgroup race. |
| `webgpu_lights_projector` | 106 | 106 | 0 | Both Metal renders miss the upstream JPEG. | [Compare projected lighting](verification.md#check-shadows-and-reflections) |
| `webgpu_centroid_sampling` | 422 | 450 | 325 | All RGB changes are in the 24-pixel caption band on M4. | [Five sampling modes](verification.md#centroid-sampling) |
| `webgpu_compute_sort_bitonic` | 378 | 16758 | 16574 on timers, 0 at step one | The timer can run more than one sorting step before the screenshot. | [GPU state and first-step comparison](verification.md#gpu-bitonic-sort) |

## math

29 rows: 26 Present, 2 Partial, 1 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `QuaternionLinearInterpolant` | Present | QuaternionLinearInterpolant alias (src/math/interpolants/quaternion_linear.rs:11) | tests/math_interpolants.rs |  |
| `LinearInterpolant` | Present | LinearInterpolant alias (src/math/interpolants/linear.rs:10) | tests/math_interpolants.rs |  |
| `DiscreteInterpolant` | Present | DiscreteInterpolant alias (src/math/interpolants/discrete.rs:11) | tests/math_interpolants.rs |  |
| `CubicInterpolant` | Present | CubicInterpolant alias (src/math/interpolants/cubic.rs:38) | tests/math_interpolants.rs |  |
| `BezierInterpolant` | Absent | — | — | not ported; Bezier tracks get no interpolant; comment only: src/animation/keyframe_track.rs:31 |
| `Interpolant` | Present | Interpolant<I> (src/math/interpolant.rs:110) | tests/math_interpolant.rs |  |
| `Triangle` | Present | Triangle (src/math/triangle.rs:10) | tests/math_triangle.rs |  |
| `MathUtils` | Partial | math_utils fns (src/math/math_utils.rs:16) | tests/math_math_utils.rs | no generateUUID/randInt/randFloat/randFloatSpread/seededRandom/setQuaternionFromProperEuler/normalize/denormalize |
| `Spherical` | Present | Spherical (src/math/spherical.rs:8) | tests/math_spherical.rs |  |
| `Cylindrical` | Present | Cylindrical (src/math/cylindrical.rs:7) | tests/math_cylindrical.rs |  |
| `Plane` | Present | Plane (src/math/plane.rs:9) | tests/math_plane.rs |  |
| `Frustum` | Present | Frustum (src/math/frustum.rs:9) | tests/math_frustum.rs |  |
| `FrustumArray` | Partial | crate-private ProjectCamera.sub_frustums (src/renderer/render_list.rs:152) | webgpu_camera_array | behaviour inlined in culling; no public type |
| `Sphere` | Present | Sphere (src/math/sphere.rs:9) | tests/math_sphere.rs |  |
| `Ray` | Present | Ray (src/math/ray.rs:8) | tests/math_ray.rs |  |
| `Matrix4` | Present | Matrix4 (src/math/matrix4.rs:24) | tests/math_matrix4.rs |  |
| `Matrix3` | Present | Matrix3 (src/math/matrix3.rs:9) | tests/math_matrix3.rs |  |
| `Matrix2` | Present | Matrix2 (src/math/matrix2.rs:11) | tests/math_matrix2.rs |  |
| `Box3` | Present | Box3 (src/math/box3.rs:11) | tests/math_box3.rs |  |
| `Box2` | Present | Box2 (src/math/box2.rs:8) | tests/math_box2.rs |  |
| `Line3` | Present | Line3 (src/math/line3.rs:9) | tests/math_line3.rs |  |
| `Euler` | Present | Euler (src/math/euler.rs:38) | tests/math_euler.rs |  |
| `Vector4` | Present | Vector4 (src/math/vector4.rs:11) | tests/math_vector4.rs |  |
| `Vector3` | Present | Vector3 (src/math/vector3.rs:13) | tests/math_vector3.rs |  |
| `Vector2` | Present | Vector2 (src/math/vector2.rs:10) | tests/math_vector2.rs |  |
| `Quaternion` | Present | Quaternion (src/math/quaternion.rs:10) | tests/math_quaternion.rs |  |
| `Color` | Present | Color (src/math/color.rs:29) | tests/math_color.rs |  |
| `ColorManagement` | Present | ColorManagement (src/math/color_management.rs:90) | tests/math_color_management.rs |  |
| `SphericalHarmonics3` | Present | SphericalHarmonics3 (src/math/spherical_harmonics3.rs:7) | tests/math_spherical_harmonics3.rs |  |

## core

29 rows: 11 Present, 7 Partial, 8 Absent, 3 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `Float32BufferAttribute` | Present | BufferAttribute::new, f32 storage (src/core/buffer_geometry.rs:136) | tests/core_buffer_attribute.rs | BufferAttribute is the Float32 case |
| `Float16BufferAttribute` | Absent | — | — | f32 storage only; no half-float attribute; comment only: tests/core_buffer_attribute.rs:7 |
| `Uint32BufferAttribute` | Partial | BufferAttribute::new_integer (src/core/buffer_geometry.rs:162) | no test | values held as f32, uploaded as u32; no typed array |
| `Int32BufferAttribute` | Partial | BufferAttribute::new (src/core/buffer_geometry.rs:136) | no test | no signed-int upload; values widened to f32 |
| `Uint16BufferAttribute` | Partial | BufferAttribute::new_integer (src/core/buffer_geometry.rs:162) | gltf skinIndex | values held as f32, uploaded as u32; no typed array/normalized |
| `Int16BufferAttribute` | Partial | BufferAttribute::new (src/core/buffer_geometry.rs:136) | no test | no signed-int/normalized storage; values widened to f32 |
| `Uint8ClampedBufferAttribute` | Absent | — | — | no clamped/normalized u8 attribute; comment only: tests/core_buffer_attribute.rs:7 |
| `Uint8BufferAttribute` | Partial | BufferAttribute::new_integer (src/core/buffer_geometry.rs:162) | no test | values held as f32, uploaded as u32; no normalized |
| `Int8BufferAttribute` | Partial | BufferAttribute::new (src/core/buffer_geometry.rs:136) | no test | no signed-int/normalized storage; values widened to f32 |
| `BufferAttribute` | Present | BufferAttribute (src/core/buffer_geometry.rs:102) | tests/core_buffer_attribute.rs | no usage/normalized/typed arrays |
| `RenderTarget` | Present | RenderTarget (src/renderer/render_target.rs:122) | webgpu_rtt, webgpu_multiple_rendertargets |  |
| `RenderTarget3D` | Absent | — | — | not ported |
| `Uniform` | N.A. | — | — | WebGL-only; TSL uniform() (src/nodes/tsl.rs:438) is the node counterpart |
| `UniformsGroup` | N.A. | — | — | WebGL-only |
| `InstancedBufferGeometry` | Present | BufferGeometry.instance_count (src/core/buffer_geometry.rs:532) | webgpu_struct_drawindirect, tests/nodes_instanced_attributes.rs | a field on BufferGeometry, not a type |
| `BufferGeometry` | Present | BufferGeometry (src/core/buffer_geometry.rs:504) | tests/core_buffer_geometry.rs |  |
| `InterleavedBufferAttribute` | Absent | — | — | geometry has no interleaved attributes; comment only: src/objects/sprite.rs:24, src/nodes/lines.rs:7 |
| `InstancedInterleavedBuffer` | Partial | nodes::node::InstanceBuffer item_size stride (src/nodes/node.rs:854) | tests/nodes_instanced_attributes.rs, webgpu_lines_fat | node-level only (instance matrix, Line2); no geometry-level type |
| `InterleavedBuffer` | Absent | — | — | geometry has no interleaved buffers; comment only: src/objects/sprite.rs:24 |
| `InstancedBufferAttribute` | Present | BufferAttribute::new_instanced (src/core/buffer_geometry.rs:149) + objects::InstancedBufferAttribute (src/objects/instanced_mesh.rs:17) | webgpu_struct_drawindirect, webgpu_instance_mesh |  |
| `GLBufferAttribute` | N.A. | — | — | WebGL-only |
| `Object3D` | Present | Object3D (src/core/object3d.rs:30) + scene-graph ObjectRef (src/core/object_ref.rs:28) | tests/core_object3d.rs | toJSON/clone/copy QUnit cases skipped |
| `Raycaster` | Present | Raycaster (src/core/raycaster.rs:179) | tests/core_raycaster.rs; webgpu_lines_fat_raycasting | no reversed-depth cases |
| `Layers` | Present | Layers (src/core/layers.rs:12) | tests/core_layers.rs; webgpu_layers |  |
| `EventDispatcher` | Partial | typed per dispatcher: SceneEvent + ObjectRef::add_event_listener (src/core/events.rs) | tests/core_event_dispatcher.rs, tests/core_object3d.rs | no string-keyed dispatcher by design (docs/api.md decision 12); the mixer's `loop`/`finished` are a drained `MixerEvent` queue (#326); the controls' `change` is not dispatched (#153) |
| `Clock` | Absent | — | — | deprecated r183; Timer ported instead |
| `Timer` | Present | Timer (src/core/timer.rs:26) | webgpu_shadowmap, webgpu_deferred, webgpu_loader_gltf | no connect()/page-visibility (DOM) |
| `RendererUtils` | Absent | — | — | state save/restore inlined privately; no public API; comment only: src/nodes/display/bloom.rs:468, src/nodes/display/rtt.rs:221 |
| `TSL` | Present | nodes::tsl module (src/nodes/tsl.rs:1) | webgpu_tsl_* graded examples | coverage per node rows |

## geometries

21 rows: 19 Present, 0 Partial, 2 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `BoxGeometry` | Present | box_geometry (src/geometries/box_geometry.rs:31) | tests/geometry/batch1.rs (samples from three) |  |
| `CapsuleGeometry` | Present | capsule_geometry (src/geometries/capsule.rs:7) | tests/geometry/batch1.rs |  |
| `CircleGeometry` | Present | circle_geometry (src/geometries/circle.rs:8) | tests/geometry/batch1.rs |  |
| `ConeGeometry` | Present | cone_geometry (src/geometries/cone.rs:8) | tests/geometry/batch1.rs |  |
| `CylinderGeometry` | Present | cylinder_geometry (src/geometries/cylinder.rs:8) | tests/geometry/batch1.rs |  |
| `DodecahedronGeometry` | Present | dodecahedron_geometry (src/geometries/polyhedron.rs:335) | tests/geometry/batch1.rs |  |
| `EdgesGeometry` | Absent | — | — | not ported |
| `ExtrudeGeometry` | Present | extrude_geometry (src/geometries/extrude.rs:176) | tests/geometries_shape_oracle.rs | raw rs_symbol pointed at addons TextGeometry |
| `IcosahedronGeometry` | Present | icosahedron_geometry (src/geometries/polyhedron.rs:288) | tests/geometry/batch1.rs |  |
| `LatheGeometry` | Present | lathe_geometry (src/geometries/lathe.rs:16) | tests/geometry/batch1.rs |  |
| `OctahedronGeometry` | Present | octahedron_geometry (src/geometries/polyhedron.rs:308) | tests/geometry/batch1.rs |  |
| `PlaneGeometry` | Present | plane_geometry (src/geometries/plane.rs:6) | tests/geometry/batch1.rs |  |
| `PolyhedronGeometry` | Present | polyhedron_geometry (src/geometries/polyhedron.rs:9) | tests/geometry/batch2.rs |  |
| `RingGeometry` | Present | ring_geometry (src/geometries/ring.rs:8) | tests/geometry/batch1.rs |  |
| `ShapeGeometry` | Present | shape_geometry (src/geometries/shape.rs:20) | tests/geometries_shape_oracle.rs |  |
| `SphereGeometry` | Present | sphere_geometry (src/geometries/sphere.rs:8) | tests/geometry/batch0.rs |  |
| `TetrahedronGeometry` | Present | tetrahedron_geometry (src/geometries/polyhedron.rs:324) | tests/geometry/batch1.rs |  |
| `TorusGeometry` | Present | torus_geometry (src/geometries/torus.rs:8) | tests/geometry/batch1.rs |  |
| `TorusKnotGeometry` | Present | torus_knot_geometry (src/geometries/torus_knot.rs:7) | tests/geometry/batch0.rs |  |
| `TubeGeometry` | Present | tube_geometry (src/geometries/tube.rs:22) | tests/geometries_shape_oracle.rs |  |
| `WireframeGeometry` | Absent | — | — | not ported (material wireframe index exists, not the geometry class) |

## extras

21 rows: 17 Present, 0 Partial, 2 Absent, 2 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `ArcCurve` | Present | EllipseCurve::arc (src/extras/ellipse_curve.rs:78) | tests/extras_curves.rs | constructor on EllipseCurve, not a type |
| `CatmullRomCurve3` | Present | CatmullRomCurve3 (src/extras/catmull_rom_curve3.rs:99) | tests/extras_catmull_rom_curve3.rs |  |
| `CubicBezierCurve` | Present | CubicBezierCurve (src/extras/bezier_curves.rs:82) | tests/extras_curves.rs |  |
| `CubicBezierCurve3` | Present | CubicBezierCurve3 alias (src/extras/bezier_curves.rs:94) | tests/extras_curves.rs |  |
| `EllipseCurve` | Present | EllipseCurve (src/extras/ellipse_curve.rs:12) | tests/extras_curves.rs |  |
| `LineCurve` | Present | LineCurve (src/extras/line_curve.rs:10) | tests/extras_curves.rs |  |
| `LineCurve3` | Present | LineCurve3 alias (src/extras/line_curve.rs:18) | tests/extras_curves.rs |  |
| `QuadraticBezierCurve` | Present | QuadraticBezierCurve (src/extras/bezier_curves.rs:47) | tests/extras_curves.rs |  |
| `QuadraticBezierCurve3` | Present | QuadraticBezierCurve3 alias (src/extras/bezier_curves.rs:57) | tests/extras_curves.rs |  |
| `SplineCurve` | Present | SplineCurve (src/extras/spline_curve.rs:10) | tests/extras_curves.rs |  |
| `Shape` | Present | Shape (src/extras/shape.rs:18) | tests/extras_core.rs, tests/geometries_shape_oracle.rs |  |
| `Path` | Present | Path (src/extras/path.rs:22) | tests/extras_core.rs |  |
| `ShapePath` | Present | ShapePath (src/extras/shape_path.rs:25) | tests/extras_core.rs |  |
| `CurvePath` | Present | CurvePath (src/extras/curve_path.rs:35) | tests/extras_core.rs |  |
| `Curve` | Present | Curve trait (src/extras/curve.rs:126) | tests/extras_curves.rs, tests/extras_core.rs |  |
| `Controls` | Absent | — | — | no shared Controls base (connect/disconnect/update); no base type; OrbitControls, FirstPersonControls, FlyControls and TransformControls (src/addons/controls/) each stand alone |
| `DataUtils` | Present | to_half_float/from_half_float (src/extras/data_utils.rs:71) | tests/hdr_loader.rs (bit-exact vs three) |  |
| `ImageUtils` | N.A. | — | — | DOM canvas |
| `ShapeUtils` | Present | area/is_clock_wise/triangulate_shape (src/extras/shape_utils.rs:8) | tests/extras_core.rs, tests/geometries_shape_oracle.rs |  |
| `TextureUtils` | Absent | — | — | contain/cover/fill/getByteLength not ported |
| `PMREMGenerator` | N.A. | — | — | WebGL-only; WebGPU PmremGenerator (src/renderer/pmrem.rs:174) is Present: tests/pmrem.rs, webgpu_pmrem_* graded |

## animation

14 rows: 13 Present, 1 Partial, 0 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `VectorKeyframeTrack` | Present | KeyframeTrack::vector / TrackValueType::Vector (src/animation/keyframe_track.rs:276) | tests/animation_keyframe_track.rs |  |
| `StringKeyframeTrack` | Present | KeyframeTrack::string / TrackValueType::String (src/animation/keyframe_track.rs:269) | tests/animation_keyframe_track.rs |  |
| `QuaternionKeyframeTrack` | Present | KeyframeTrack::quaternion / TrackValueType::Quaternion (src/animation/keyframe_track.rs:253) | tests/animation_keyframe_track.rs |  |
| `NumberKeyframeTrack` | Present | KeyframeTrack::number / TrackValueType::Number (src/animation/keyframe_track.rs:243) | tests/animation_keyframe_track.rs |  |
| `ColorKeyframeTrack` | Present | KeyframeTrack::color / TrackValueType::Color (src/animation/keyframe_track.rs:233) | tests/animation_keyframe_track.rs |  |
| `BooleanKeyframeTrack` | Present | KeyframeTrack::boolean / TrackValueType::Bool (src/animation/keyframe_track.rs:227) | tests/animation_keyframe_track.rs |  |
| `PropertyMixer` | Present | PropertyMixer (src/animation/property_mixer.rs:62) | tests/animation_property_mixer.rs |  |
| `PropertyBinding` | Partial | parse_track_name (src/animation/property_binding.rs:278) + SceneResolver (src/animation/object3d_target.rs:113) | tests/animation_property_binding.rs; webgpu_skinning | binds only position/quaternion/scale/morphTargetInfluences; no material.*, bones[n], by-name morph |
| `KeyframeTrack` | Present | KeyframeTrack (src/animation/keyframe_track.rs:177) | tests/animation_keyframe_track.rs | Bezier interpolation returns None |
| `AnimationUtils` | Present | animation_utils module fns (src/animation/animation_utils.rs:29) | tests/animation_animation_utils.rs | no convertArray/isTypedArray (JS-only) |
| `AnimationObjectGroup` | Present | AnimationObjectGroup (src/animation/animation_object_group.rs:303) | tests/animation_animation_object_group.rs |  |
| `AnimationMixer` | Present | AnimationMixer (src/animation/animation_mixer.rs:328) | tests/animation_animation_mixer.rs; webgpu_skinning | `loop`/`finished` are a `MixerEvent` queue, `take_events()`, not listeners (#326) |
| `AnimationClip` | Present | AnimationClip (src/animation/animation_clip.rs:101) | tests/animation_animation_clip.rs |  |
| `AnimationAction` | Present | AnimationAction (src/animation/animation_action.rs:70) | tests/animation_animation_action.rs | no finished/loop events (#153) |

## cameras

6 rows: 6 Present, 0 Partial, 0 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `StereoCamera` | Present | StereoCamera (src/cameras/stereo_camera.rs:37) | tests/cameras_stereo_camera.rs (eyes and projection cache vs three r187dev, tools/stereo_camera_reference.mjs), tests/stereo_frames.rs, webgpu_display_stereo | eye offset kept per camera (three's is module-scoped); not `Clone` |
| `PerspectiveCamera` | Present | PerspectiveCamera (src/cameras/perspective_camera.rs:32) | tests/cameras_perspective_camera.rs |  |
| `OrthographicCamera` | Present | OrthographicCamera (src/cameras/orthographic_camera.rs:15) | tests/cameras_orthographic_camera.rs; webgpu_compute_points |  |
| `CubeCamera` | Present | CubeCamera (src/cameras/cube_camera.rs:27) | webgpu_sky, webgpu_lightprobe_cubecamera (graded); tests/renderer_cube_camera.rs | renders the six faces into a CubeRenderTarget, mips via generate_cube_mipmaps |
| `ArrayCamera` | Present | ArrayCamera (src/cameras/array_camera.rs:21) | webgpu_camera_array |  |
| `Camera` | Present | RenderCamera trait (src/cameras/mod.rs:88) | tests/cameras_perspective_camera.rs, tests/core_raycaster.rs | base is a sealed trait; no reversedDepth |

## scenes

3 rows: 3 Present, 0 Partial, 0 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `FogExp2` | Present | FogExp2 (src/objects/fog.rs:62) | tests/scenes_fog_exp2.rs |  |
| `Fog` | Present | Fog (src/objects/fog.rs:20) | tests/scenes_fog.rs; webgpu_shadowmap |  |
| `Scene` | Present | Scene (src/objects/scene.rs:66) | tests/scenes_scene.rs |  |

## objects

14 rows: 12 Present, 0 Partial, 1 Absent, 1 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `Sprite` | Present | Sprite (src/objects/sprite.rs:53) | tests/objects_sprite.rs; webgpu_sprites |  |
| `LOD` | Absent | — | — | not ported (docs/scene-graph.md:453); comment only: src/core/raycaster.rs:290 |
| `SkinnedMesh` | Present | SkinnedMesh (src/objects/skinned_mesh.rs:29) | tests/objects_skinned_mesh.rs; webgpu_skinning |  |
| `Skeleton` | Present | Skeleton (src/objects/skeleton.rs:13) | tests/objects_skinned_mesh.rs; webgpu_skinning |  |
| `Bone` | Present | Bone (src/objects/bone.rs:10) | tests/objects_skinned_mesh.rs; webgpu_skinning |  |
| `Mesh` | Present | Mesh (src/objects/mesh.rs:15) | tests/objects_mesh.rs |  |
| `InstancedMesh` | Present | InstancedMesh (src/objects/instanced_mesh.rs:39) | tests/objects_instanced_mesh.rs; webgpu_instance_mesh |  |
| `BatchedMesh` | Present | BatchedMesh (src/objects/batched_mesh.rs:110) | tests/objects_batched_mesh.rs; webgpu_mesh_batch |  |
| `LineSegments` | Present | LineSegments (src/objects/line.rs:186) | tests/objects_line_segments.rs |  |
| `LineLoop` | N.A. | — | — | WebGPU-unsupported; deliberately absent: docs/scene-graph.md:155, docs/lines-progress.md:21 |
| `Line` | Present | Line (src/objects/line.rs:26) | tests/objects_line.rs |  |
| `Points` | Present | Points (src/objects/points.rs:21) | tests/objects_points.rs; webgpu_particles |  |
| `Group` | Present | Group (src/objects/group.rs:9) | tests/objects_group.rs | raw hit core::Group (geometry groups) is a different thing |
| `ClippingGroup` | Present | ClippingGroup (src/objects/clipping_group.rs:22) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | `clippingPlanes`, `clipIntersection` and `clipShadows`; the planes reach each draw as a `ClippingContext` (src/nodes/clipping.rs:34) |

## lights

11 rows: 7 Present, 1 Partial, 3 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `SpotLight` | Partial | SpotLight (src/lights/light_object.rs:224) | webgpu_shadowmap | no SpotLight.map (projected texture) |
| `PointLight` | Present | PointLight (src/lights/light_object.rs:182) | webgpu_lights_phong, webgpu_shadowmap_pointlight |  |
| `RectAreaLight` | Absent | — | — | not ported; comment only: src/materials/lighting_model.rs:117 |
| `HemisphereLight` | Present | HemisphereLight (src/lights/light_object.rs:204) | webgpu_lights_physical |  |
| `DirectionalLight` | Present | DirectionalLight (src/lights/light_object.rs:240) | webgpu_shadowmap, webgpu_fog_height |  |
| `AmbientLight` | Present | AmbientLight (src/lights/light_object.rs:166) | webgpu_shadowmap_pointlight, webgpu_camera_array |  |
| `Light` | Present | Light (src/lights/light.rs:10) + LightObject/LightKind (src/lights/light_object.rs:18) | webgpu_lights_phong |  |
| `LightShadow` | Present | LightShadow (src/lights/light_shadow.rs:132) | webgpu_shadowmap, webgpu_shadowmap_vsm, webgpu_shadowmap_pointlight | no autoUpdate/needsUpdate/mapType/biasNode |
| `LightProbe` | Present | LightProbe (src/lights/light_object.rs:288) | webgpu_lightprobe, webgpu_lightprobe_cubecamera (graded) |  |
| `IESSpotLight` | Absent | — | — | not ported |
| `ProjectorLight` | Absent | — | — | not ported |

## helpers

13 rows: 9 Present, 4 Partial, 0 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `SpotLightHelper` | Present | SpotLightHelper (src/helpers/spot_light_helper.rs:27) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `SkeletonHelper` | Partial | SkeletonHelper (src/helpers/skeleton_helper.rs:35) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 3 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | updateMatrixWorld override is an explicit `update_matrix_world(force)` the caller runs each frame (after the graph update, before render); three's renderer runs it for you, so a scene that only adds the helper and renders draws it with its construction-time vertices, not the bones' current pose; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `PointLightHelper` | Present | PointLightHelper (src/helpers/point_light_helper.rs:25) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `HemisphereLightHelper` | Present | HemisphereLightHelper (src/helpers/hemisphere_light_helper.rs:26) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | three's `this.material` is the octahedron's own material, reached here through `mesh`: one object on both sides, so a different access path, not a behaviour gap; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `GridHelper` | Present | GridHelper (src/helpers/grid_helper.rs:22) | tests/scene_webgpu_materials.rs; webgpu_materials, webgpu_particles |  |
| `PolarGridHelper` | Present | PolarGridHelper (src/helpers/polar_grid_helper.rs:22) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 3 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `DirectionalLightHelper` | Present | DirectionalLightHelper (src/helpers/directional_light_helper.rs:25) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | three's one material shared by both lines is a clone per line; update() writes both, so it differs only when a caller mutates one line's material directly; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `CameraHelper` | Partial | CameraHelper (src/helpers/camera_helper.rs:27) | webgpu_camera (#[ignore]d, ungraded) | no graded check: webgpu_camera is ignored because three fails its own reference here |
| `BoxHelper` | Present | BoxHelper (src/helpers/box_helper.rs:31) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | copy() not ported (the port has no Object3D.copy to extend); `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `Box3Helper` | Partial | Box3Helper (src/helpers/box3_helper.rs:32) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 1 scenario, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | updateMatrixWorld override is an explicit `update_matrix_world(force)` the caller runs each frame (after the graph update, before render); three's renderer runs it for you, so a scene that only adds the helper and renders draws it as a unit box at the origin, not around its box; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `PlaneHelper` | Partial | PlaneHelper (src/helpers/plane_helper.rs:29) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 1 scenario, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | updateMatrixWorld override is an explicit `update_matrix_world(force)` the caller runs each frame (after the graph update, before render); three's renderer runs it for you, so a scene that only adds the helper and renders draws it without its plane's orientation, offset and size; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `ArrowHelper` | Present | ArrowHelper (src/helpers/arrow_helper.rs:40) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 4 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | copy() not ported (the port has no Object3D.copy to extend); `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |
| `AxesHelper` | Present | AxesHelper (src/helpers/axes_helper.rs:17) | tests/helpers_core.rs (three's class under node via tools/helpers_reference.mjs, 2 scenarios, 1e-9, geometry 1e-6 relative; node for node); tests/helpers.rs | `toneMapped: false` dropped (no tone-mapping switch on the port's materials); dispose() not ported (freed on drop) |

## audio

5 rows: 0 Present, 0 Partial, 0 Absent, 5 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `AudioListener` | N.A. | — | — | audio DOM |
| `PositionalAudio` | N.A. | — | — | audio DOM |
| `AudioContext` | N.A. | — | — | audio DOM |
| `AudioAnalyser` | N.A. | — | — | audio DOM |
| `Audio` | N.A. | — | — | audio DOM |

## materials

36 rows: 4 Present, 19 Partial, 11 Absent, 2 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `ShadowMaterial` | Absent | — | — | no shadow-catcher material / ShadowMaskModel; no definition (shadow_material src/materials/node_material.rs:175 is the shadow-pass override, not this) |
| `SpriteMaterial` | Present | MaterialKind::Sprite, MeshBasicNodeMaterial::sprite (src/materials/mod.rs:794) | tests/objects_sprite.rs, tests/renderer_sprites.rs; webgpu_sprites | same impl as SpriteNodeMaterial |
| `RawShaderMaterial` | N.A. | — | — | GLSL shaders |
| `ShaderMaterial` | N.A. | — | — | GLSL shaders |
| `PointsMaterial` | Partial | MaterialKind::Points, ::points (src/materials/mod.rs:811) | tests/renderer_points.rs; webgpu_instance_points, webgpu_compute_points | no size scalar (materialPointSize) or attenuated sprite-size branch (node_material.rs:880) |
| `MeshPhysicalMaterial` | Partial | MaterialKind::Physical, ::physical (src/materials/mod.rs:939) | webgpu_clearcoat, webgpu_loader_gltf_sheen, webgpu_furnace_test, webgpu_loader_gltf_iridescence, webgpu_materials_transmission | no dispersion, sheen/diffuseRoughness maps, anisotropic direct BRDF |
| `MeshStandardMaterial` | Partial | MaterialKind::Standard, ::standard (src/materials/mod.rs:925) | webgpu_lights_physical, webgpu_loader_gltf | no displacementMap, lightMap, per-material envMapIntensity/Rotation; raw envMap ignored (needs pmrem_env) |
| `MeshPhongMaterial` | Partial | MaterialKind::Phong, ::phong (src/materials/mod.rs:884) | webgpu_lights_phong, webgpu_shadowmap | no lightMap, specularMap, displacementMap; envMap and aoMap ignored (docs/api.md §7) |
| `MeshToonMaterial` | Partial | MaterialKind::Toon, ::toon (src/materials/mod.rs:914) | webgpu_materials_toon | no lightMap, displacementMap; aoMap ignored |
| `MeshNormalMaterial` | Partial | MaterialKind::Normal, ::normal (src/materials/mod.rs:874) | webgpu_materials | no displacementMap or normalMapType |
| `MeshLambertMaterial` | Partial | MaterialKind::Lambert, ::lambert (src/materials/mod.rs:898) | tests/room_environment.rs (kind only) | no graded render; no lightMap/specularMap/displacementMap, envMap/aoMap ignored |
| `MeshDepthMaterial` | Absent | — | — | not ported |
| `MeshDistanceMaterial` | Absent | — | — | not ported |
| `MeshBasicMaterial` | Partial | MeshBasicNodeMaterial (src/materials/mod.rs:204), MaterialKind::Basic | webgpu_materials_basic, webgpu_materials | no lightMap, specularMap, combine; aoMap ignored (api.md §7) |
| `MeshMatcapMaterial` | Absent | — | — | not ported |
| `LineDashedMaterial` | Absent | — | — | not ported; comment only: src/objects/line.rs:13 |
| `LineBasicMaterial` | Present | ::line (src/materials/mod.rs:838), LineBasicNodeMaterial alias (src/materials/mod.rs:981) | tests/renderer_lines.rs, tests/renderer_vertex_colors.rs; webgpu_modifier_curve | same impl as LineBasicNodeMaterial |
| `Material` | Partial | MeshBasicNodeMaterial (src/materials/mod.rs:204) carries Material fields | all graded examples; webgpu_clipping_stencil (stencil*, colorWrite) | no polygonOffset, dithering, shadowSide, toJSON; clippingPlanes is WebGLRenderer-only in three and not ported (docs/nodes.md §6); no QUnit port |
| `NodeMaterialObserver` | Absent | — | — | no change detection; set_needs_update + per-frame uniform upload instead |
| `NodeMaterial` | Partial | MeshBasicNodeMaterial node fields (src/materials/mod.rs:204), setup (src/materials/node_material.rs:413) | tests/nodes_*_wgsl.rs, webgpu_materials | no envNode, aoNode, backdropNode, geometryNode, receivedShadowNode |
| `LineBasicNodeMaterial` | Present | LineBasicNodeMaterial alias (src/materials/mod.rs:981), ::line (src/materials/mod.rs:838) | tests/renderer_lines.rs; webgpu_modifier_curve |  |
| `LineDashedNodeMaterial` | Absent | — | — | not ported; comment only: src/objects/line.rs:13 |
| `Line2NodeMaterial` | Partial | Line2NodeMaterial alias (src/materials/mod.rs:977), src/materials/line2.rs | tests/nodes_line2_layout.rs; webgpu_lines_fat, webgpu_lines_fat_raycasting | dashes not ported (line2.rs:23) |
| `MeshNormalNodeMaterial` | Partial | MeshNormalNodeMaterial alias (src/materials/mod.rs:973) | webgpu_materials | no displacementMap or normalMapType |
| `MeshBasicNodeMaterial` | Partial | MeshBasicNodeMaterial (src/materials/mod.rs:204) | webgpu_materials_basic, webgpu_materials | no lightMap, specularMap, combine; aoMap ignored (api.md §7) |
| `MeshLambertNodeMaterial` | Partial | MeshLambertNodeMaterial alias (src/materials/mod.rs:954) | tests/room_environment.rs (kind only) | no graded render; no lightMap/specularMap/displacementMap, envMap/aoMap ignored |
| `MeshPhongNodeMaterial` | Partial | MeshPhongNodeMaterial alias (src/materials/mod.rs:950), src/materials/phong.rs | webgpu_lights_phong | no lightMap, specularMap, displacementMap; envMap and aoMap ignored (docs/api.md §7) |
| `MeshStandardNodeMaterial` | Partial | MeshStandardNodeMaterial alias (src/materials/mod.rs:966), src/materials/physical.rs | webgpu_lights_physical, webgpu_deferred | no displacementMap, lightMap, per-material envMapIntensity/Rotation |
| `MeshPhysicalNodeMaterial` | Partial | MeshPhysicalNodeMaterial alias (src/materials/mod.rs:969), src/materials/physical.rs | webgpu_clearcoat, webgpu_loader_gltf_iridescence, webgpu_materials_transmission | no dispersion, sheen/diffuseRoughness maps, anisotropic direct BRDF |
| `MeshSSSNodeMaterial` | Absent | — | — | not ported |
| `MeshToonNodeMaterial` | Partial | MeshToonNodeMaterial alias (src/materials/mod.rs:958), src/materials/toon.rs | webgpu_materials_toon | no lightMap, displacementMap; aoMap ignored |
| `MeshMatcapNodeMaterial` | Absent | — | — | not ported |
| `PointsNodeMaterial` | Partial | PointsNodeMaterial alias (src/materials/mod.rs:963) | tests/nodes_compute_indirect_wgsl.rs; webgpu_instance_points, webgpu_compute_points | no materialPointSize scalar; attenuated sprite-size branch not ported |
| `SpriteNodeMaterial` | Present | SpriteNodeMaterial alias (src/materials/mod.rs:961), ::sprite (src/materials/mod.rs:794) | tests/renderer_sprites.rs; webgpu_sprites, webgpu_instance_sprites |  |
| `ShadowNodeMaterial` | Absent | — | — | no ShadowMaskModel |
| `VolumeNodeMaterial` | Absent | — | — | not ported |

## textures

18 rows: 8 Present, 4 Partial, 1 Absent, 5 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `VideoTexture` | N.A. | — | — | DOM video |
| `VideoFrameTexture` | N.A. | — | — | DOM video |
| `FramebufferTexture` | Partial | framebuffer_texture (src/nodes/display/viewport_texture.rs:53) | webgpu_backdrop (graded) | crate-private copy behind viewportSharedTexture; no public class or copyFramebufferToTexture |
| `DataTexture` | Present | DataTexture (src/textures/data_texture.rs:42), Texture::data_* (src/textures/texture.rs:314) | webgpu_materials_toon, webgpu_textures_partialupdate |  |
| `DataArrayTexture` | Partial | DataArrayTexture (src/textures/data_array_texture.rs:24) | tests/nodes_morph.rs; webgpu_morphtargets | rgba32float morph store only; no sampled/layer-update use |
| `Data3DTexture` | Present | Data3DTexture (src/textures/data3d_texture.rs:60) | webgpu_volume_perlin |  |
| `CompressedTexture` | Present | Texture::compressed (src/textures/compressed_texture.rs:33) | tests/ktx2_loader.rs; webgpu_loader_gltf_compressed |  |
| `CompressedArrayTexture` | Present | Texture::compressed_array (src/textures/compressed_texture.rs:58) | tests/ktx2_loader.rs; webgpu_textures_2d-array_compressed |  |
| `CompressedCubeTexture` | Partial | Ktx2Class::CompressedCubeTexture (src/loaders/ktx2_loader.rs:115) | tests/ktx2_loader.rs | parsed only; into_texture errors, no upload path (docs/nodes.md:2990) |
| `CubeTexture` | Present | CubeTexture (src/textures/cube_texture.rs:109) | webgpu_cubemap_mix, webgpu_materials_envmaps |  |
| `CanvasTexture` | N.A. | — | — | DOM canvas; no definition (FlakesTexture builds a Texture) |
| `HTMLTexture` | N.A. | — | — | DOM element |
| `DepthTexture` | Present | DepthTexture (src/textures/depth_texture.rs:89) | tests/nodes_shadow_filters.rs; webgpu_depth_texture |  |
| `CubeDepthTexture` | Present | CubeDepthTexture (src/textures/cube_depth_texture.rs:33) | webgpu_shadowmap_pointlight | internal point-shadow use |
| `ExternalTexture` | Partial | Texture::external (src/textures/texture.rs:262) | tests/renderer_external_device.rs | constructor on Texture; no graded/oracle check |
| `Texture` | Present | Texture (src/textures/texture.rs:151) | tests/renderer_textures.rs; webgpu_textures_2d, webgpu_materials_texture_manualmipmap | no QUnit port |
| `TextureSource` | Absent | — | — | no shared source; clone_texture re-uploads; comment only: src/textures/texture.rs:466 (nodes::TextureSource is unrelated) |
| `Source` | N.A. | — | — | deprecated alias; no definition (raw error.rs `source` is unrelated) |

## loaders

20 rows: 2 Present, 2 Partial, 12 Absent, 4 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `AnimationLoader` | Absent | — | — | not ported |
| `CompressedTextureLoader` | Absent | — | — | not ported (Ktx2Loader is not one) |
| `CubeTextureLoader` | Present | CubeTextureLoader (src/loaders/cube_texture_loader.rs:16) | webgpu_cubemap_mix, webgpu_materials_envmaps | synchronous, path-based |
| `DataTextureLoader` | Partial | folded into HdrLoader::load (src/loaders/hdr_loader.rs:113) | tests/hdr_loader.rs; webgpu_pmrem_equirectangular | no generic base loader |
| `TextureLoader` | Present | TextureLoader (src/loaders/texture_loader.rs:21) | tests/loaders_webp.rs; webgpu_textures_2d, webgpu_sprites | synchronous; no AVIF |
| `ObjectLoader` | Absent | — | — | not ported |
| `MaterialLoader` | Absent | — | — | not ported |
| `BufferGeometryLoader` | Partial | BufferGeometryLoader (src/loaders/buffer_geometry_loader.rs:13) | webgpu_instance_mesh | no interleaved attrs, morphAttributes, groups, drawRange, bounds |
| `DefaultLoadingManager` | Absent | — | — | loaders are synchronous; no manager |
| `LoadingManager` | Absent | — | — | loaders are synchronous; no manager |
| `ImageLoader` | N.A. | — | — | DOM image; comment only: src/loaders/cube_texture_loader.rs |
| `ImageBitmapLoader` | N.A. | — | — | DOM API; comment only: src/loaders/gif.rs |
| `FileLoader` | N.A. | — | — | browser fetch; no definition (src/io.rs is the byte seam) |
| `Loader` | Absent | — | — | no common Loader trait; no definition (per-loader set_path only) |
| `LoaderUtils` | Absent | — | — | not ported |
| `Cache` | Absent | — | — | not ported; no definition (raw builder `cache` is unrelated) |
| `AudioLoader` | N.A. | — | — | audio DOM |
| `NodeLoader` | Absent | — | — | no JSON node loading |
| `NodeObjectLoader` | Absent | — | — | no JSON node loading |
| `NodeMaterialLoader` | Absent | — | — | no JSON node loading |

## renderers

39 rows: 10 Present, 8 Partial, 3 Absent, 18 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `WebGLArrayRenderTarget` | N.A. | — | — | WebGL-only |
| `WebGL3DRenderTarget` | N.A. | — | — | WebGL-only |
| `WebGLRenderTarget` | N.A. | — | — | WebGL-only |
| `WebXRController` | N.A. | — | — | WebXR |
| `WebGLRenderer` | N.A. | — | — | WebGL-only |
| `WebGLCubeRenderTarget` | N.A. | — | — | WebGL-only |
| `ShaderLib` | N.A. | — | — | WebGL-only |
| `UniformsLib` | N.A. | — | — | WebGL-only |
| `UniformsUtils` | N.A. | — | — | WebGL-only |
| `ShaderChunk` | N.A. | — | — | WebGL-only |
| `WebGLUtils` | N.A. | — | — | WebGL-only |
| `WebGPURenderer` | Partial | Renderer (src/renderer/mod.rs:649) | tests/e2e/main.rs (all graded examples) | native backend fixed to Vulkan, no backend/powerPreference choice (#48) |
| `WebGPUBackend` | Present | folded into Renderer over wgpu (src/renderer/mod.rs:649) | tests/e2e/main.rs | no separate backend object; wgpu is the backend |
| `WebGLBackend` | N.A. | — | — | WebGL-only; comment only: src/renderer/mod.rs |
| `Renderer` | Partial | Renderer (src/renderer/mod.rs:649) | tests/e2e/main.rs, tests/renderer_*.rs | no copyFramebufferToTexture, compileAsync; caches never evict (#237) |
| `Backend` | N.A. | — | — | single backend |
| `WebGLCapabilities` | N.A. | — | — | WebGL-only |
| `Lighting` | Partial | Renderer.lighting_enabled (src/renderer/mod.rs:714) | webgpu_deferred, webgpu_lights_selective | flag only; no swappable Lighting object (TiledLighting) |
| `BundleGroup` | Absent | — | — | not ported; comment only: docs/scene-graph.md:453 |
| `QuadMesh` | Present | QuadMesh (src/objects/quad_mesh.rs:12), Renderer::render_quad | webgpu_rtt, webgpu_deferred, webgpu_depth_texture |  |
| `PMREMGenerator` | Present | PmremGenerator (src/renderer/pmrem.rs:174) | tests/pmrem.rs, tests/pmrem_scene.rs, tests/pmrem_equirect.rs; webgpu_pmrem_test, webgpu_pmrem_scene |  |
| `RenderPipeline` | Present | RenderPipeline (src/renderer/render_pipeline.rs:31) | tests/renderer_pipeline_hooks.rs; webgpu_postprocessing_bloom |  |
| `DirectRenderPipeline` | Present | DirectRenderPipeline (src/renderer/direct_render_pipeline.rs:36) | webgpu_postprocessing_direct |  |
| `PostProcessing` | N.A. | — | — | deprecated alias; comment only: src/renderer/render_pipeline.rs |
| `ReadbackBuffer` | Partial | Renderer::read_storage_buffer (src/renderer/mod.rs:3863) | tests/renderer_compute_points.rs | synchronous one-shot read; no reusable ReadbackBuffer object |
| `CubeRenderTarget` | Present | CubeRenderTarget (src/renderer/cube_render_target.rs:70) | webgpu_sky, webgpu_lightprobe_cubecamera (graded); tests/renderer_cube_camera.rs | layered cube target for CubeCamera plus from_equirectangular_texture |
| `StorageTexture` | Present | Texture::storage (src/textures/texture.rs:225), tsl::storage_texture (src/nodes/tsl.rs:3169) | webgpu_compute_texture |  |
| `Storage3DTexture` | Partial | Data3DTexture::storage (src/textures/data3d_texture.rs:103) | tests/nodes_texture_wgsl.rs (naga at the audit revision) | now graded by `webgpu_compute_texture_3d` and checked by voxel readback |
| `StorageArrayTexture` | Absent | — | — | not ported |
| `StorageBufferAttribute` | Partial | StorageArray via tsl::storage_data (src/nodes/tsl.rs:3708) | webgpu_compute_points | no attribute class; storage buffer is a node-side StorageArray |
| `StorageInstancedBufferAttribute` | Partial | StorageArray via tsl::instanced_array / storage_data (src/nodes/tsl.rs:3633) | webgpu_instance_points, webgpu_particles | no attribute class; storage buffer is a node-side StorageArray |
| `IndirectStorageBufferAttribute` | Present | IndirectStorageBufferAttribute (src/core/indirect_storage_buffer_attribute.rs:22) | tests/renderer_compute_indirect.rs; webgpu_struct_drawindirect |  |
| `InspectorBase` | Absent | — | — | not ported |
| `CanvasTarget` | Partial | private CanvasTarget (src/renderer/mod.rs:228) | tests/renderer_viewport.rs | private; one canvas per renderer, no setCanvasTarget |
| `BlendMode` | Present | BlendMode (src/materials/blending.rs:141), MrtNode::set_blend_mode (src/nodes/mrt.rs:138) | tests/renderer_blending.rs, webgpu_oit (CustomBlending One/One and Zero/OneMinusSrcColor per MRT attachment) | copy()/clone() are Rust's Copy |
| `GLSLNodeBuilder` | N.A. | — | — | WebGL-only |
| `BasicNodeLibrary` | N.A. | — | — | static dispatch |
| `StandardNodeLibrary` | N.A. | — | — | static dispatch |
| `WGSLNodeBuilder` | Present | NodeBuilder (src/nodes/builder.rs:650) | tests/nodes_*_wgsl.rs vs three dumps |  |

## nodes

141 rows: 101 Present, 27 Partial, 8 Absent, 5 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `NodeShaderStage` | Partial | Stage (src/nodes/builder.rs:50, pub(crate)) | all *_wgsl gates | crate-private; users cannot name it |
| `NodeUpdateType` | Present | NodeUpdateType (src/nodes/frame.rs:30) | tests/nodes_frame.rs |  |
| `NodeType` | Present | Type (src/nodes/node.rs:22) | all *_wgsl gates |  |
| `NodeAccess` | Present | StorageAccess (src/nodes/node.rs:943) | webgpu_compute_texture |  |
| `ArrayNode` | Partial | const_array / Node::ConstArray (src/nodes/tsl.rs:323) | webgpu_depth_texture; webgpu_postprocessing_godrays (graded, vec2 elements via const_array_of) | float or vector literals only; no array(type,count) or arrays of nodes |
| `AssignNode` | Present | Node::Assign (src/nodes/node.rs:1403) | webgpu_compute_points |  |
| `AttributeNode` | Present | Node::Attribute (src/nodes/node.rs:1346), attribute (src/nodes/tsl.rs:345) | all *_wgsl gates |  |
| `BypassNode` | Present | bypass (src/nodes/tsl/utils.rs:63) | tests/nodes_tsl_batch.rs | a statement-then-value `Node::Block` |
| `ConstNode` | Present | Node::Const (src/nodes/node.rs:1313) | all *_wgsl gates |  |
| `ContextNode` | Present | Node::Context (src/nodes/node.rs:1669), context (src/nodes/tsl.rs:145) | tests/nodes_custom.rs |  |
| `IndexNode` | Present | Builtin::VertexIndex/InstanceIndex/InvocationLocalIndex/SubgroupIndex/InvocationSubgroupIndex (src/nodes/node.rs:1156) | webgpu_compute_points, tests/nodes_tsl_batch.rs | drawIndex is WebGL-only (three's WGSL builder returns `null`); the subgroup indices are compute only (docs/nodes.md §84.2) |
| `InputNode` | Present | Node::Const/Uniform (src/nodes/node.rs:1313,1337) | all *_wgsl gates | role only (no base class) |
| `InspectorNode` | N.A. | — | — | DOM inspector |
| `IsolateNode` | Present | Node::Isolate (src/nodes/node.rs:1679), isolate (src/nodes/tsl.rs:158) | tests/nodes_custom.rs |  |
| `LightingModel` | Partial | trait LightingModel (src/materials/lighting_model.rs:119) | webgpu_lights_custom (ungraded) | no directRectArea/ambientOcclusion; only ungraded example |
| `MRTNode` | Present | MrtNode (src/nodes/mrt.rs:71) | tests/renderer_mrt.rs, webgpu_mrt, webgpu_oit | setBlendMode takes a full BlendMode; setClearColor/getClearColor per attachment (src/nodes/mrt.rs:171) |
| `Node` | Present | NodeRef / enum Node (src/nodes/node.rs:1687,1311) | all *_wgsl gates | name clashes with core::Node #250 |
| `NodeAttribute` | Present | AttributeSlot (src/nodes/builder.rs:180) | all *_wgsl gates |  |
| `NodeBuilder` | Present | NodeBuilder (src/nodes/builder.rs:650) | all *_wgsl gates |  |
| `NodeCache` | Present | NodeCache (src/nodes/builder.rs:439) | all *_wgsl gates | r187 nodeConstN sharing not followed #156 |
| `NodeCode` | Present | CodeDef / StageState.codes (src/nodes/code.rs:31, src/nodes/builder.rs:617) | webgpu_tsl_interoperability |  |
| `NodeError` | N.A. | — | — | JS diagnostics |
| `NodeFrame` | Present | NodeFrame (src/nodes/node.rs:459), frame.rs | tests/nodes_frame.rs | some passes not yet on NodeFrame #210 |
| `NodeFunctionInput` | Present | CodeDef.params (src/nodes/code.rs:31) | webgpu_tsl_interoperability |  |
| `NodeUniform` | Present | UniformMember (src/nodes/builder.rs:106) | all *_wgsl gates |  |
| `NodeVar` | Present | VarDef (src/nodes/node.rs:1111) | all *_wgsl gates |  |
| `NodeVarying` | Present | VaryingDef (src/nodes/node.rs:1124) | tests/nodes_wgsl_varying.rs |  |
| `OutputStructNode` | Present | MrtNode output struct (src/nodes/mrt.rs:70) | tests/renderer_mrt.rs |  |
| `OverrideContextNode` | Partial | OverrideNodes / with_override_nodes (src/nodes/tsl.rs:65,89) | webgpu_deferred | fixed to positionView/positionViewDirection/normalView |
| `ParameterNode` | Present | Node::Param (src/nodes/node.rs:1396) | webgpu_tsl_interoperability |  |
| `PropertyNode` | Present | Node::Property (src/nodes/node.rs:1389), property (src/nodes/tsl.rs:500) | all *_wgsl gates |  |
| `StackNode` | Present | Node::Block (src/nodes/node.rs:1523) + builder stacks | all *_wgsl gates |  |
| `StackTrace` | N.A. | — | — | JS diagnostics |
| `StructNode` | Absent | — | — | no struct value constructor; struct_type only declares storage layouts |
| `StructTypeNode` | Present | struct_type (src/nodes/tsl.rs:3837) | webgpu_struct_drawindirect |  |
| `SubBuildNode` | Present | in_sub_build (src/nodes/tsl.rs:168) | webgpu_materials |  |
| `TempNode` | Partial | increase_usage (src/nodes/builder.rs:845) | all *_wgsl gates | r187 let nodeConstN temp rule not followed #156 |
| `UniformGroupNode` | Present | UniformGroup (src/nodes/node.rs:130) | all *_wgsl gates |  |
| `UniformNode` | Present | UniformNode (src/nodes/node.rs:673), uniform (src/nodes/tsl.rs:456) | all *_wgsl gates, tests/nodes_tsl_batch.rs | `setName()`/`label()` rename in place through `NodeRef::set_name`/`label` |
| `VarNode` | Present | Node::Var/Let (src/nodes/node.rs:1380,1384), to_var (src/nodes/tsl.rs:454) | all *_wgsl gates |  |
| `VaryingNode` | Present | Node::Varying (src/nodes/node.rs:1386), to_varying (src/nodes/tsl.rs:489) | tests/nodes_wgsl_varying.rs |  |
| `BufferAttributeNode` | Partial | instanced_buffer_attribute (src/nodes/tsl.rs:4395), to_attribute (3758) | tests/nodes_instanced_attributes.rs | no plain/dynamic bufferAttribute() |
| `BufferNode` | Present | BufferNode (src/nodes/node.rs:869) | webgpu_skinning |  |
| `BuiltinNode` | Partial | enum Builtin (src/nodes/node.rs:1156) | tests/nodes_compute_wgsl.rs | closed enum; no generic builtin(name) |
| `ClippingNode` | Present | clipping, clipping_alpha, hardware_clipping (src/nodes/clipping.rs:175,216,262) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | all three modes; the plane buffers' binding numbers differ (docs/nodes.md §8) |
| `CubeTextureNode` | Present | cube_texture (src/nodes/tsl.rs:3581) | webgpu_materials_envmaps |  |
| `MaterialNode` | Partial | material_color etc. (src/nodes/tsl.rs:2143) | webgpu_lights_physical | no dash accessors; `material_metalness_value()` / `material_roughness_value()` are the map-resolved values (docs/nodes.md §89.2) |
| `MaterialReferenceNode` | Partial | UniformSource::Material* (src/nodes/node.rs:172) | webgpu_lights_physical | fixed sources; no materialReference(name) |
| `ModelNode` | Partial | model_world_matrix etc. (src/nodes/tsl.rs:2123,2133,2335) | all *_wgsl gates | no modelPosition/Scale/Direction/ViewPosition/Radius |
| `Object3DNode` | Partial | object_world_matrix (src/nodes/tsl.rs:3789) | webgpu_skinning_points | only objectWorldMatrix |
| `PointUVNode` | N.A. | — | — | GLSL-only |
| `ReferenceBaseNode` | Absent | — | — | no reference() |
| `ReferenceElementNode` | Absent | — | — | no referenceBuffer() |
| `ReferenceNode` | Partial | user_data (src/nodes/tsl.rs:419) | webgpu_sprites | no reference()/referenceBuffer() |
| `RendererReferenceNode` | Partial | tone_mapping_exposure (src/nodes/tsl.rs:1409) | tests/nodes_custom.rs | fixed exposure only; no rendererReference(name) |
| `StorageBufferNode` | Present | instanced_array (src/nodes/tsl.rs:3633) | webgpu_compute_points, webgpu_particles |  |
| `StorageTexture3DNode` | Present | storage_texture_3d (src/nodes/tsl.rs:4137) | tests/nodes_texture_wgsl.rs, tests/nodes_tsl_batch.rs |  |
| `StorageTextureNode` | Present | StorageTextureNode (src/nodes/tsl.rs:3164) | webgpu_compute_texture |  |
| `Texture3DNode` | Present | Texture3DNode (src/nodes/tsl.rs:3086) | webgpu_volume_perlin, tests/nodes_texture_wgsl.rs |  |
| `TextureNode` | Present | Node::Texture (src/nodes/node.rs:1469), texture (src/nodes/tsl.rs:3056) | all *_wgsl gates |  |
| `TextureSizeNode` | Present | Node::TextureSize (src/nodes/node.rs:1480), texture_size (src/nodes/tsl.rs:4303) | tests/nodes_display_wgsl.rs, webgpu_mrt |  |
| `UniformArrayNode` | Partial | UniformArray (src/nodes/tsl.rs:4013) | webgpu_postprocessing_bloom, webgpu_postprocessing_fxaa | f32/vec3 elements only |
| `UserDataNode` | Present | user_data (src/nodes/tsl.rs:419) | webgpu_sprites |  |
| `VelocityNode` | Present | velocity (src/nodes/velocity.rs:64) | webgpu_postprocessing_motion_blur (graded); tests/velocity_frames.rs | previous model, camera and bone matrices tracked per frame; issue 163 closed |
| `VertexColorNode` | Present | vertex_color (src/nodes/tsl.rs:2020) | webgpu_lines_fat, tests/renderer_vertex_colors.rs | no white fallback (deliberate, docs/nodes.md s8) |
| `CodeNode` | Present | Node::Code (src/nodes/node.rs:1510), wgsl_fn (src/nodes/code.rs:59) | webgpu_tsl_interoperability |  |
| `ExpressionNode` | Present | Node::Expression (src/nodes/node.rs:1850), expression (src/nodes/tsl/utils.rs:113) | tests/nodes_tsl_batch.rs | `discard`/`return`/`break` keep their own variants |
| `FunctionCallNode` | Present | Node::CodeCall (src/nodes/node.rs:1513), call_wgsl (src/nodes/tsl.rs:4443) | webgpu_tsl_interoperability |  |
| `FunctionNode` | Present | emit_code_fn (src/nodes/builder.rs:2766) | webgpu_tsl_interoperability |  |
| `BumpMapNode` | Present | bump_map (src/nodes/tsl.rs:3312) | webgpu_tsl_earth, webgpu_lights_physical |  |
| `ColorSpaceNode` | Partial | srgb_to_working (src/nodes/tsl.rs:4654), render_output | tests/nodes_custom.rs | sRGB/linear only; no convertColorSpace or Display-P3 |
| `FrontFacingNode` | Present | front_facing / Builtin::FrontFacing (src/nodes/tsl.rs:2064) | webgpu_loader_gltf_compressed |  |
| `NormalMapNode` | Partial | normal_map (src/nodes/tsl.rs:1456) | webgpu_lights_phong, webgpu_clearcoat | tangent space only; no object-space normal map |
| `PassNode` | Present | pass / PassNode (src/renderer/pass.rs:117,54) | webgpu_postprocessing_bloom; webgpu_portal (a pass of a second scene with its own `backgroundNode`, read at `screenUV` inside the main render) | `.context( { getUV } )` is the narrow `sample()` (#352) |
| `RenderOutputNode` | Present | render_output (src/materials/node_material.rs:1040) | tests/nodes_custom.rs |  |
| `ScreenNode` | Present | screen_uv, viewport_size, viewport_coordinate, viewport_uv (src/nodes/tsl.rs) | webgpu_mrt, webgpu_tsl_halftone; tests/nodes_tsl_batch.rs (viewport_coords_match) |  |
| `ToneMappingNode` | Partial | tone_mapping_node (src/materials/node_material.rs:1078) | tests/nodes_custom.rs, tests/nodes_tsl_batch.rs (cineon_tone_mapping_node_matches), webgpu_custom_fog_background | no Custom tone mapping |
| `ToonOutlinePassNode` | Present | toon_outline_pass (src/nodes/display/toon_outline_pass.rs:40) | webgpu_materials_toon |  |
| `ViewportDepthNode` | Partial | perspective_depth_to_view_z (src/nodes/tsl.rs:845) | webgpu_depth_texture | no viewportDepth/linearDepth #169 |
| `ViewportDepthTextureNode` | Partial | viewport_depth_texture (src/nodes/display/viewport_texture.rs:173) | — | defined; no gate or graded example reads the depth copy yet |
| `ViewportSharedTextureNode` | Present | ViewportTextureNode, Framebuffer::Shared (src/nodes/display/viewport_texture.rs:70) | webgpu_backdrop (graded); tests/nodes_display_wgsl.rs refraction_backdrop_matches_three; tests/nodes_water_wgsl.rs (Water2Mesh) | issue 169 closed |
| `ViewportTextureNode` | Present | ViewportTextureNode (src/nodes/display/viewport_texture.rs:70) | webgpu_backdrop (graded) | one node type behind viewportTexture, viewportSharedTexture and viewportDepthTexture; transmission's viewportOpaqueMipTexture stays separate |
| `RangeNode` | Present | instanced_range (src/materials/node_material.rs:1017) | tests/nodes_range_buffers.rs, webgpu_instance_mesh |  |
| `AtomicFunctionNode` | Present | Node::Atomic (src/nodes/node.rs:1646), atomic_add (src/nodes/tsl.rs:3942) | webgpu_struct_drawindirect, tests/nodes_compute_wgsl.rs |  |
| `BarrierNode` | Present | Node::Barrier (src/nodes/node.rs:1878), workgroup_barrier, texture_barrier (src/nodes/tsl.rs:5318,5329) | tests/nodes_compute_indirect_wgsl.rs, tests/nodes_tsl_batch.rs | `setup()`'s `allowEarlyReturns`/`allowGlobalVariables = false` ported: no bounds check, vars local to `main` (docs/nodes.md §84.6) |
| `ComputeBuiltinNode` | Present | Builtin::WorkgroupId/LocalId/GlobalId/NumWorkgroups/SubgroupSize (src/nodes/node.rs:1156) | tests/nodes_compute_wgsl.rs, tests/nodes_tsl_batch.rs |  |
| `ComputeNode` | Present | compute_node (src/nodes/tsl.rs:3778) | webgpu_compute_points |  |
| `SubgroupFunctionNode` | Partial | Node::Subgroup (src/nodes/node.rs:1886), src/nodes/tsl/gpgpu.rs | tests/nodes_tsl_batch.rs, tests/renderer_compute_subgroups.rs | every method ported and its WGSL gated; naga 30 cannot run `subgroupElect` or a non-`u32` broadcast/shuffle id (docs/nodes.md §84.4) |
| `WorkgroupInfoNode` | Present | Node::Workgroup (src/nodes/node.rs:1656), workgroup_array (src/nodes/tsl.rs:3967) | tests/nodes_compute_indirect_wgsl.rs |  |
| `AmbientLightNode` | Present | ambient_lights (src/materials/phong.rs:386,223) | webgpu_materials_toon |  |
| `AnalyticLightNode` | Present | setup_light (src/materials/phong.rs:214) | webgpu_lights_phong |  |
| `AONode` | Partial | aoMap path (src/materials/physical.rs:870) | webgpu_loader_gltf | PBR only; ao_map loud on Basic/Phong |
| `BasicEnvironmentNode` | Partial | env_map on MeshBasic (src/materials/environment.rs) | webgpu_materials_envmaps | MeshBasic only; env_map loud on Phong/Lambert |
| `BasicLightMapNode` | Absent | — | — | no lightMap |
| `DirectionalLightNode` | Present | setup_light Directional arm (src/materials/phong.rs:280) | webgpu_shadowmap |  |
| `EnvironmentNode` | Present | EnvironmentNode (src/materials/environment.rs:94) | webgpu_pmrem_scene |  |
| `HemisphereLightNode` | Present | setup_light Hemisphere arm (src/materials/phong.rs:229) | webgpu_lights_physical |  |
| `IESSpotLightNode` | Absent | — | — | no IES lights |
| `IrradianceNode` | Absent | — | — | no lightMap |
| `LightingContextNode` | Present | lighting context (src/materials/node_material.rs:1509) | webgpu_lights_physical | role only |
| `LightingNode` | Present | setup_light / lights_node (src/materials/phong.rs:214) | webgpu_lights_phong | base role only |
| `LightProbeNode` | Present | BufferSource::LightProbe (src/nodes/node.rs:739), LightKind::Probe in lights_node (src/materials/node_material.rs:1156) | webgpu_lightprobe (graded); tests/nodes_light_probe.rs |  |
| `LightsNode` | Present | lights_node (src/materials/lighting_model.rs:140) | webgpu_lights_physical |  |
| `PointLightNode` | Present | setup_light Point arm (src/materials/phong.rs:255) | webgpu_lights_physical |  |
| `PointShadowNode` | Present | point_shadow (src/lights/point_shadow.rs:157) | webgpu_shadowmap_pointlight |  |
| `ProjectorLightNode` | Absent | — | — | no ProjectorLight |
| `RectAreaLightNode` | Absent | — | — | no RectAreaLight |
| `ShadowBaseNode` | Present | shadow_node (src/materials/phong.rs:171) | webgpu_shadowmap | role merged into ShadowNode |
| `ShadowNode` | Present | shadow_node (src/materials/phong.rs:171), shadow_filter.rs | webgpu_shadowmap, tests/nodes_shadow_filters.rs |  |
| `SpotLightNode` | Present | setup_light Spot arm (src/materials/phong.rs:264) | webgpu_shadowmap, webgpu_shadowmap_vsm |  |
| `BitcastNode` | Present | bitcast / float_bits_to_int (src/nodes/tsl/wrappers.rs:454,475) | tests/nodes_tsl_batch.rs |  |
| `BitcountNode` | Present | count_one_bits (src/nodes/tsl/wrappers.rs:1114) | tests/nodes_tsl_batch.rs |  |
| `ConditionalNode` | Present | Node::Select/IfVar (src/nodes/node.rs:1624,1590), select (src/nodes/tsl.rs:1835) | webgpu_compute_points |  |
| `MathNode` | Present | Node::Math (src/nodes/node.rs:1421) | all *_wgsl gates |  |
| `OperatorNode` | Present | Node::Op (src/nodes/node.rs:1410) | all *_wgsl gates |  |
| `PackFloatNode` | Present | pack_snorm_2x16 … unpack_unorm_4x8 (src/nodes/tsl/wrappers.rs:589), generate_packing (src/nodes/builder.rs) | tests/nodes_tsl_batch.rs |  |
| `Packed4x8IntegerNode` | Present | pack_4x_i8 … dot_4i8_packed (src/nodes/tsl/wrappers.rs:614), generate_packing (src/nodes/builder.rs) | tests/nodes_tsl_batch.rs | native builtins only; the no-feature emulation is not ported |
| `UnpackFloatNode` | Present | unpack_snorm_2x16 … unpack_unorm_4x8 (src/nodes/tsl/wrappers.rs:589), generate_packing (src/nodes/builder.rs) | tests/nodes_tsl_batch.rs |  |
| `GLSLNodeParser` | N.A. | — | — | GLSL-only |
| `PMREMNode` | Present | pmrem_texture (src/nodes/pmrem_node.rs:157) | tests/pmrem*.rs, webgpu_pmrem_scene |  |
| `ArrayElementNode` | Present | Node::Element (src/nodes/node.rs:1460), element (src/nodes/tsl.rs:1796) | webgpu_compute_points |  |
| `ConvertNode` | Present | Node::Cast (src/nodes/node.rs:1439), convert_type (src/nodes/tsl/wrappers.rs:77) | all *_wgsl gates |  |
| `CubeMapNode` | Present | from_equirectangular_texture (src/renderer/cube_render_target.rs:61) | webgpu_materials_envmaps |  |
| `DebugNode` | Present | Node::Debug (src/nodes/node.rs:1858), debug (src/nodes/tsl/utils.rs:125) | tests/nodes_tsl_batch.rs |  |
| `EventNode` | Partial | EventNode / on_*_update (src/nodes/tsl/utils.rs:263), on_before_render (src/renderer/render_pipeline.rs:89) | tests/nodes_frame.rs, tests/renderer_pipeline_hooks.rs | callbacks get the Renderer, not the NodeFrame; the render-pipeline events are pipeline methods |
| `FlipNode` | Present | flip_y (src/nodes/tsl.rs:1859) | webgpu_materials |  |
| `FunctionOverloadingNode` | Partial | by_position (src/nodes/mx_noise.rs:833) | tests/nodes_mx_noise.rs | internal MaterialX use only; no overloadingFn() |
| `JoinNode` | Present | Node::Join (src/nodes/node.rs:1453), vec4 (src/nodes/tsl.rs:298) | all *_wgsl gates |  |
| `LoopNode` | Present | Node::Loop (src/nodes/node.rs:1530), loop_index (src/nodes/tsl.rs:4266) | webgpu_volume_perlin, webgpu_tsl_raging_sea |  |
| `MaxMipLevelNode` | Present | max_mip_level (src/nodes/tsl.rs:4432) | tests/nodes_tsl_batch.rs | a live object uniform, read when the buffer is written |
| `MemberNode` | Present | Node::StructMember (src/nodes/node.rs:1636), .get (src/nodes/tsl.rs:3904) | webgpu_struct_drawindirect |  |
| `ReflectorNode` | Present | ReflectorNode (src/nodes/reflector_node.rs:186) | webgpu_mirror, webgpu_ocean; tests/nodes_water_wgsl.rs (Water2Mesh) |  |
| `RotateNode` | Present | rotate (src/nodes/tsl.rs:733) | tests/nodes_tsl_batch.rs, webgpu_layers |  |
| `RTTNode` | Present | rtt (src/nodes/display/rtt.rs:73) | webgpu_procedural_texture |  |
| `SampleNode` | Partial | SampleNode, sample (src/nodes/tsl/utils.rs:146,202) | tests/nodes_tsl_batch.rs | `convert_to_texture` draws it into an RTT where three returns it unchanged (docs/nodes.md §70.4) |
| `SetNode` | Partial | set_z (src/nodes/tsl.rs:1779) | webgpu_depth_texture | only .set_z; no general set() |
| `SplitNode` | Present | Node::Swizzle (src/nodes/node.rs:1430) | all *_wgsl gates | a whole-vector swizzle collapses into its node at construction, except `saturation()`'s shared `.rgb`, whose suffix the builder drops as `SplitNode.generate()` does (docs/nodes.md §89.2) |
| `StorageArrayElementNode` | Present | StorageArray.element (src/nodes/tsl.rs:3644) | webgpu_compute_points |  |
| `PhongLightingModel` | Present | brdf_blinn_phong (src/materials/phong.rs:90) | webgpu_lights_phong |  |
| `PhysicalLightingModel` | Partial | direct_light (src/materials/physical.rs:915) | webgpu_lights_physical, webgpu_loader_gltf, tests/nodes_display_wgsl.rs (ssr_denoise_page_floor) | no dispersion or direct anisotropic GGX; iridescence on webgpu_loader_gltf_iridescence (graded, docs/nodes.md §95); `webgpu_postprocessing_ssr_denoise`'s `indirectSpecular` patch is `MeshBasicNodeMaterial::environment_specular`, set per material (docs/nodes.md §89.2) |
| `NodeUtils` | Present | align_of/size_of (src/nodes/wgsl.rs:453,463), CacheKey (src/nodes/builder.rs:409) | all *_wgsl gates | role only |

## addons/controls

11 rows: 1 Present, 6 Partial, 4 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `ArcballControls` | Absent | — | — |  |
| `DragControls` | Absent | — | — |  |
| `FirstPersonControls` | Present | addons::controls::FirstPersonControls (src/addons/controls/first_person_controls.rs:53) | tests/addons_first_person_controls.rs (three's class under node, 7 scenarios, 1e-9) | DOM listener bookkeeping (connect/disconnect/dispose, contextmenu) replaced by input methods; see docs/controls.md |
| `FlyControls` | Partial | addons::controls::FlyControls (src/addons/controls/fly_controls.rs:88) | tests/addons_fly_controls.rs (three's class under node, 5 scenarios, 1e-9) | no change event (update() returns its condition); DOM listener bookkeeping replaced by input methods; the `domElement === document` branch of _getContainerDimensions (window.innerWidth/innerHeight, zero offset) dropped, the host passes the size via set_element_size |
| `MapControls` | Partial | three_rs_controls::MapControls (addons/controls/src/map_controls.rs:216) | addons/controls unit tests | own ground-grab design, not a port; JS preset (OrbitControls screenSpacePanning=false, LEFT=PAN) not provided |
| `OrbitControls` | Partial | addons::controls::OrbitControls (src/addons/controls/orbit_controls.rs:209) | tests/addons_orbit_controls.rs; webgpu_loader_gltf et al. | no touch gestures, no OrthographicCamera branch, no change/start/end events |
| `PointerLockControls` | Absent | — | — |  |
| `TrackballControls` | Absent | — | — |  |
| `TransformControls` | Partial | addons::controls::TransformControls (src/addons/controls/transform_controls.rs:1151) | tests/addons_transform_controls.rs (three's class under node, 18 scenarios, 1e-9; gizmo graph compared node for node) | drag math and gizmo/picker/helper graph match three; `toneMapped: false` dropped (no tone-mapping switch on the port's materials); `enabled`, `show*`, `min*`/`max*` are plain fields that dispatch no `-changed`/`change`; events returned as values, DOM listeners replaced by input methods, the host calls update(camera) where three's renderer runs the helper's updateMatrixWorld; see docs/controls.md |
| `TransformControlsGizmo` | Partial | built by addons::controls::TransformControls, the first child of get_helper() (private `Gizmo`, src/addons/controls/transform_controls.rs:502) | tests/addons_transform_controls.rs (the_gizmo_graph_is_three_js_graph: groups and handles node for node; per-frame placement, visibility and highlight in the 18 scenarios) | not a public type; its updateMatrixWorld override is part of TransformControls::update(camera); `toneMapped: false` dropped (no tone-mapping switch on the port's materials) |
| `TransformControlsPlane` | Partial | built by addons::controls::TransformControls, the second child of get_helper() (src/addons/controls/transform_controls.rs:1273) | tests/addons_transform_controls.rs (the_gizmo_graph_is_three_js_graph for its material and geometry; its orientation after every scenario step, its world matrix on marked steps) | not a public type; its updateMatrixWorld override is part of TransformControls::update(camera); `toneMapped: false` dropped |

## addons/loaders

71 rows: 9 Present, 3 Partial, 59 Absent, 0 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `3DMLoader` | Absent | — | — |  |
| `3MFLoader` | Absent | — | — |  |
| `AMFLoader` | Absent | — | — |  |
| `BVHLoader` | Absent | — | — |  |
| `ColladaLoader` | Absent | — | — |  |
| `DDSLoader` | Absent | — | — |  |
| `DRACOLoader` | Partial | loaders::draco (src/loaders/draco.rs:1, doc(hidden)) | tests/gltf_draco.rs | glTF-driven half only; no standalone .drc load/parse to BufferGeometry |
| `EXRLoader` | Absent | — | — |  |
| `FBXLoader` | Absent | — | — |  |
| `FontLoader` | Present | FontLoader, Font (src/loaders/font_loader.rs:14) | tests/geometries_shape_oracle.rs; webgpu_materials_toon |  |
| `GCodeLoader` | Absent | — | — |  |
| `GLTFGaussianSplatLoaderExtension` | Absent | — | — |  |
| `GLTFLoader` | Partial | GltfLoader (src/loaders/gltf_loader.rs:456) | tests/gltf_loader.rs, gltf_draco.rs, gltf_meshopt.rs; webgpu_loader_gltf | no cameras, KHR_lights_punctual, CUBICSPLINE (linearised), AVIF, primitive modes/dedup, dispersion/instancing exts. KHR_materials_iridescence: tests/gltf_loader.rs iridescence_lamp_materials, webgpu_loader_gltf_iridescence; KHR_materials_unlit is a basic material (build_unlit_material, src/loaders/gltf_loader.rs:2019; tests/gltf_loader.rs coffee_mug_unlit_material) |
| `GaussianSplatPLYLoader` | Absent | — | — |  |
| `HDRCubeTextureLoader` | Present | HdrCubeTextureLoader (src/loaders/hdr_cube_texture_loader.rs:38) | tests/hdr_loader.rs; webgpu_pmrem_cubemap |  |
| `HDRLoader` | Present | HdrLoader (src/loaders/hdr_loader.rs:75) | tests/hdr_loader.rs (bit-exact oracle); webgpu_pmrem_test |  |
| `IESLoader` | Absent | — | — |  |
| `KMZLoader` | Absent | — | — |  |
| `KSPLATLoader` | Absent | — | — |  |
| `KTX2Loader` | Present | Ktx2Loader (src/loaders/ktx2_loader.rs:103) | tests/ktx2_loader.rs (byte oracle); webgpu_loader_gltf_compressed | cube/3D results parse but into_texture refuses them (no renderer path) |
| `KTXLoader` | Absent | — | — |  |
| `LDrawLoader` | Absent | — | — |  |
| `LUT3dlLoader` | Present | Lut3dlLoader (src/loaders/lut_3dl_loader.rs:49) | tests/loaders_lut.rs (byte oracle against three's parse under node); webgpu_postprocessing_3dlut | synchronous load(); setType() refuses types other than UnsignedByte/Float |
| `LUTCubeLoader` | Present | LutCubeLoader (src/loaders/lut_cube_loader.rs:58) | tests/loaders_lut.rs (byte oracle against three's parse under node); webgpu_postprocessing_3dlut (graded) | synchronous load(); setType() refuses types other than UnsignedByte/Float |
| `LUTImageLoader` | Present | LutImageLoader (src/loaders/lut_image_loader.rs:52) | tests/loaders_lut.rs (byte oracle against three's loader in Chrome, flip off and on); webgpu_postprocessing_3dlut | an image with fewer than size slices of size² texels is refused in load() rather than left to fail at the upload; a longer one is cut to the size³ texels three's upload reads |
| `LWOLoader` | Absent | — | — |  |
| `MD2Loader` | Absent | — | — |  |
| `MDDLoader` | Absent | — | — |  |
| `MTLLoader` | Absent | — | — |  |
| `MaterialXLoader` | Absent | — | — | mx_* TSL library exists (src/nodes/materialx), loader does not |
| `NRRDLoader` | Absent | — | — |  |
| `OBJLoader` | Partial | ObjLoader (src/loaders/obj_loader.rs:67) | tests/loaders_obj.rs (byte oracle against three's parse under node); webgpu_postprocessing_outline (graded) | faces only: `l`/`p` elements and the points fallback are refused; no setMaterials (no MTLLoader); usemtl names not carried onto materials |
| `PCDLoader` | Absent | — | — |  |
| `PDBLoader` | Absent | — | — |  |
| `PLYLoader` | Absent | — | — |  |
| `PVRLoader` | Absent | — | — |  |
| `RGBELoader` | Present | HdrLoader (src/loaders/hdr_loader.rs:75) | tests/hdr_loader.rs | deprecated alias of HDRLoader (r180); no RgbeLoader alias, use HdrLoader |
| `SPLATLoader` | Absent | — | — |  |
| `SPZLoader` | Absent | — | — |  |
| `STLLoader` | Absent | — | — |  |
| `SVGLoader` | Absent | — | — |  |
| `TDSLoader` | Absent | — | — |  |
| `TGALoader` | Absent | — | — |  |
| `TIFFLoader` | Absent | — | — |  |
| `TTFLoader` | Absent | — | — | sdf-text reads TTF via ttf-parser but is not a TTFLoader |
| `USDLoader` | Absent | — | — |  |
| `USDZLoader` | Absent | — | — |  |
| `UltraHDRLoader` | Present | UltraHdrLoader (src/loaders/ultra_hdr_loader.rs:190) | webgpu_loader_gltf, webgpu_custom_fog_background | ICC profile ignored (as upstream) |
| `VOXLoader` | Absent | — | — |  |
| `VRMLLoader` | Absent | — | — |  |
| `VTKLoader` | Absent | — | — |  |
| `XYZLoader` | Absent | — | — |  |
| `ColladaComposer` | Absent | — | — |  |
| `ColladaParser` | Absent | — | — |  |
| `IFFParser` | Absent | — | — |  |
| `LWO2Parser` | Absent | — | — |  |
| `LWO3Parser` | Absent | — | — |  |
| `MaterialXArchive` | Absent | — | — |  |
| `MaterialXDocument` | Absent | — | — |  |
| `MaterialXHextile` | Absent | — | — |  |
| `MaterialXInterfaceValidation` | Absent | — | — |  |
| `MaterialXLog` | Absent | — | — |  |
| `MaterialXNodeInterfaceRegistry` | Absent | — | — |  |
| `MaterialXNodeLibrary` | Absent | — | — |  |
| `MaterialXSurfaceMappings` | Absent | — | — |  |
| `MaterialXUtils` | Absent | — | — |  |
| `MaterialXCompileRegistry` | Absent | — | — |  |
| `MaterialXParser` | Absent | — | — |  |
| `USDAParser` | Absent | — | — |  |
| `USDCParser` | Absent | — | — |  |
| `USDComposer` | Absent | — | — |  |

## addons/postprocessing

30 rows: 0 Present, 0 Partial, 0 Absent, 30 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `AfterimagePass` | N.A. | — | — | WebGL composer; AfterimagePass -> AfterImageNode afterImage(): Present; after_image (src/nodes/display/after_image.rs:37); tests/nodes_display_wgsl.rs; webgpu_postprocessing_afterimage (ungraded) |
| `BloomPass` | N.A. | — | — | WebGL composer; BloomPass -> nearest BloomNode bloom(): Present; bloom (src/nodes/display/bloom.rs:219); webgpu_postprocessing_bloom |
| `BokehPass` | N.A. | — | — | WebGL composer; BokehPass -> DepthOfFieldNode dof(): Present |
| `ClearPass` | N.A. | — | — | WebGL composer; ClearPass -> no TSL node (renderer clear / autoClear): Present; Renderer clear (src/renderer); webgpu_postprocessing_masking |
| `CubeTexturePass` | N.A. | — | — | WebGL composer; CubeTexturePass -> no TSL node (scene.background cube): Present; CubeTexture background; webgpu_materials_envmaps |
| `DotScreenPass` | N.A. | — | — | WebGL composer; DotScreenPass -> DotScreenNode dotScreen(): Present; dot_screen (src/nodes/display/dot_screen.rs:15); tests/nodes_display_wgsl.rs; webgpu_postprocessing (ungraded) |
| `EffectComposer` | N.A. | — | — | WebGL composer; EffectComposer -> RenderPipeline (core): Present; RenderPipeline (src/renderer/render_pipeline.rs:31); webgpu_postprocessing_masking |
| `FXAAPass` | N.A. | — | — | WebGL composer; FXAAPass -> FXAANode fxaa(): Present; fxaa (src/nodes/display/fxaa.rs:26); webgpu_postprocessing_fxaa |
| `FilmPass` | N.A. | — | — | WebGL composer; FilmPass -> FilmNode film(): Present (supplementary tsl/display table) |
| `GTAOPass` | N.A. | — | — | WebGL composer; GTAOPass -> GTAONode ao(): Present; GtaoNode (src/nodes/display/gtao.rs:70); webgpu_postprocessing_ao (graded) |
| `GlitchPass` | N.A. | — | — | WebGL composer; GlitchPass -> no TSL counterpart: Absent |
| `HalftonePass` | N.A. | — | — | WebGL composer; HalftonePass -> no TSL node (inline TSL in webgpu_tsl_halftone, graded); webgpu_tsl_halftone |
| `LUTPass` | N.A. | — | — | WebGL composer; LUTPass -> Lut3DNode lut3D(): Present; lut_3d (src/nodes/display/lut_3d.rs:17); webgpu_postprocessing_3dlut |
| `MaskPass` | N.A. | — | — | WebGL composer; MaskPass -> pass().a mix pattern: Present; PassNode (src/renderer/pass.rs:54); webgpu_postprocessing_masking |
| `OutlinePass` | N.A. | — | — | WebGL composer; OutlinePass -> OutlineNode outline(): Present; outline (src/nodes/display/outline.rs:100); webgpu_postprocessing_outline |
| `OutputPass` | N.A. | — | — | WebGL composer; OutputPass -> renderOutput() (core): Present; render_output (src/materials/node_material.rs:1040); webgpu_postprocessing_bloom_emissive |
| `Pass` | N.A. | — | — | WebGL composer; Pass -> PassNode/TempNode (core): Present; PassNode (src/renderer/pass.rs:54); webgpu_postprocessing_masking |
| `RenderPass` | N.A. | — | — | WebGL composer; RenderPass -> pass(scene,camera) (core): Present; pass (src/renderer/pass.rs:117); webgpu_postprocessing_masking |
| `RenderPixelatedPass` | N.A. | — | — | WebGL composer; RenderPixelatedPass -> PixelationPassNode pixelationPass(): Present; pixelation_pass (src/nodes/display/pixelation_pass.rs:35); tests/nodes_display_wgsl.rs; webgpu_postprocessing_pixel (ported, ungraded) |
| `RenderTransitionPass` | N.A. | — | — | WebGL composer; RenderTransitionPass -> TransitionNode transition(): Present; transition (src/nodes/display/transition.rs:17); webgpu_postprocessing_transition |
| `SAOPass` | N.A. | — | — | WebGL composer; SAOPass -> SSAONode ssao(): Present; ssao (src/nodes/display/ssao.rs:55); GTAONode ao(): Present |
| `SMAAPass` | N.A. | — | — | WebGL composer; SMAAPass -> SMAANode smaa(): Present; smaa (src/nodes/display/smaa.rs:72); webgpu_postprocessing_ssr; webgpu_postprocessing_smaa (ported, ungraded) |
| `SSAARenderPass` | N.A. | — | — | WebGL composer; SSAARenderPass -> SSAAPassNode ssaaPass(): Present; SsaaPassNode (src/renderer/ssaa_pass.rs:130); webgpu_postprocessing_ssaa |
| `SSAOPass` | N.A. | — | — | WebGL composer; SSAOPass -> SSAONode ssao(): Present; ssao (src/nodes/display/ssao.rs:55); webgpu_postprocessing_ao's SSAO mode (not wired in the port's example yet) |
| `SSRPass` | N.A. | — | — | WebGL composer; SSRPass -> SSRNode ssr(): Present; ssr (src/nodes/display/ssr.rs:175); webgpu_postprocessing_ssr |
| `SavePass` | N.A. | — | — | WebGL composer; SavePass -> no TSL node (rtt()/convertToTexture()): Present; rtt (src/nodes/display/rtt.rs:73); webgpu_postprocessing_anamorphic |
| `ShaderPass` | N.A. | — | — | WebGL composer; ShaderPass -> no TSL node (Fn on RenderPipeline.outputNode): Present; RenderPipeline (src/renderer/render_pipeline.rs:31); webgpu_postprocessing_radial_blur |
| `TAARenderPass` | N.A. | — | — | WebGL composer; TRAANode traa() is the WebGPU counterpart (Present) |
| `TexturePass` | N.A. | — | — | WebGL composer; TexturePass -> no TSL node (texture() in outputNode): Present; RenderPipeline (src/renderer/render_pipeline.rs:31); webgpu_postprocessing_masking |
| `UnrealBloomPass` | N.A. | — | — | WebGL composer; UnrealBloomPass -> BloomNode bloom(): Present; bloom (src/nodes/display/bloom.rs:219); webgpu_postprocessing_bloom |

## addons/other

102 rows: 15 Present, 4 Partial, 60 Absent, 23 N.A.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `BoxLineGeometry` | Absent | — | — |  |
| `ConvexGeometry` | Absent | — | — |  |
| `DecalGeometry` | Absent | — | — |  |
| `LoftGeometry` | Absent | — | — |  |
| `ParametricFunctions` | Absent | — | — |  |
| `ParametricGeometry` | Absent | — | — |  |
| `RoundedBoxGeometry` | Present | rounded_box_geometry (src/geometries/rounded_box.rs:98) | tests/geometry/rounded_box.rs (bit-exact) |  |
| `TeapotGeometry` | Present | teapot_geometry (src/geometries/teapot.rs:105) | tests/geometry/teapot.rs; webgpu_materials |  |
| `TextGeometry` | Present | text_geometry, TextGeometryOptions (src/addons/text_geometry.rs:51) | tests/geometries_shape_oracle.rs; webgpu_materials_toon |  |
| `Line2` | N.A. | — | — | WebGL-only; LineMaterial GLSL pairing, webgpu/Line2 is the port; counterpart addons::lines::Line2 (src/addons/lines.rs:250) |
| `LineGeometry` | Partial | addons::lines::LineGeometry (src/addons/lines.rs:173) | tests/nodes_line2_layout.rs; webgpu_lines_fat | no setFromPoints, fromLine |
| `LineMaterial` | N.A. | — | — | GLSL-only; Line2NodeMaterial is the WebGPU counterpart (dashes not ported); counterpart Line2NodeMaterial (src/materials/mod.rs:977) |
| `LineSegments2` | N.A. | — | — | WebGL-only; webgpu/LineSegments2 is the port; counterpart addons::lines::LineSegments2 (src/addons/lines.rs:214) |
| `LineSegmentsGeometry` | Partial | addons::lines::LineSegmentsGeometry (src/addons/lines.rs:36) | tests/addons_lines_raycast.rs; webgpu_lines_fat_raycasting | no fromWireframeGeometry/fromEdgesGeometry/fromMesh/fromLineSegments, applyMatrix4, toJSON |
| `Wireframe` | N.A. | — | — | WebGL-only; no WebGPU Wireframe either |
| `WireframeGeometry2` | Absent | — | — | needs LineSegmentsGeometry.fromWireframeGeometry and core WireframeGeometry, both absent |
| `Line2` | Present | addons::lines::Line2 (src/addons/lines.rs:250) | webgpu_lines_fat, webgpu_lines_fat_raycasting |  |
| `LineSegments2` | Partial | addons::lines::LineSegments2 (src/addons/lines.rs:214) | tests/addons_lines_raycast.rs; webgpu_lines_fat_raycasting | no computeLineDistances (no dashes); #5 |
| `Wireframe` | Absent | — | — |  |
| `GaussianSplat` | Absent | — | — |  |
| `GroundedSkybox` | Absent | — | — |  |
| `Lensflare` | N.A. | — | — | WebGL-only; LensflareMesh counterpart Absent |
| `LensflareMesh` | Absent | — | — |  |
| `MarchingCubes` | Absent | — | — |  |
| `Reflector` | N.A. | — | — | WebGL-only; TSL reflector() Present; counterpart reflector() / ReflectorNode (src/nodes/reflector_node.rs:186); webgpu_mirror |
| `ReflectorForSSRPass` | N.A. | — | — | WebGL-only (SSRPass helper) |
| `Refractor` | N.A. | — | — | WebGL-only |
| `ShadowMesh` | Absent | — | — |  |
| `Sky` | N.A. | — | — | WebGL-only; SkyMesh is the WebGPU counterpart (Present) |
| `SkyMesh` | Present | SkyMesh (src/addons/objects/sky_mesh.rs:44) | webgpu_sky (graded); tests/nodes_sky_wgsl.rs |  |
| `Water` | N.A. | — | — | WebGL-only; WaterMesh is the WebGPU counterpart (Present) |
| `Water2` | N.A. | — | — | WebGL-only; Water2Mesh is the WebGPU counterpart (Present) |
| `Water2Mesh` | Present | Water2Mesh, Water2MeshOptions (src/addons/objects/water2_mesh.rs:127) | tests/nodes_water_wgsl.rs (both flow branches against three's dumps); tests/water2_frames.rs; webgpu_water (ungraded: three's e2e skips the page) | the graph and mirror are made at construction, the target still added at first build (docs/nodes.md §83); normal maps required; maps not swappable; no isWater |
| `WaterMesh` | Present | WaterMesh (src/addons/objects/water_mesh.rs:119) | webgpu_ocean (graded); tests/nodes_water_wgsl.rs | the mirror is created at construction rather than at first build; its target is still added at first build, as upstream (docs/nodes.md §76) |
| `BufferGeometryUtils` | Absent | — | — |  |
| `CameraUtils` | Present | frame_corners (src/addons/camera_utils.rs:23) | tests/cameras_stereo_camera.rs (vs three r187dev, tools/stereo_camera_reference.mjs) |  |
| `ColorUtils` | Absent | — | — |  |
| `GaussianSplatUtils` | Absent | — | — |  |
| `GeometryCompressionUtils` | Absent | — | — |  |
| `GeometryUtils` | Partial | hilbert_3d (src/addons/geometry_utils.rs:20) | tests/extras_spline_oracle.rs; webgpu_lines_fat | no hilbert2D, gosper |
| `LDrawUtils` | Absent | — | — |  |
| `SceneOptimizer` | Absent | — | — |  |
| `SceneUtils` | Absent | — | — |  |
| `ShadowMapViewer` | N.A. | — | — | WebGL-only |
| `ShadowMapViewerGPU` | Absent | — | — |  |
| `SkeletonUtils` | Absent | — | — |  |
| `SortUtils` | Present | radix_sort (src/utils/sort_utils.rs:153) | webgpu_mesh_batch |  |
| `UVsDebug` | N.A. | — | — | DOM canvas |
| `WebGLTextureUtils` | N.A. | — | — | WebGL-only |
| `WebGPUTextureUtils` | Absent | — | — | addon decompress() absent; comment only (core WebGPUTextureUtils refs): src/renderer/bindings.rs |
| `WorkerPool` | N.A. | — | — | Web Workers |
| `CurveModifier` | N.A. | — | — | WebGL-only (onBeforeCompile GLSL); counterpart Flow (src/addons/curve_modifier_gpu.rs:259) |
| `CurveModifierGPU` | Present | addons::curve_modifier_gpu::Flow (src/addons/curve_modifier_gpu.rs:259) | tests/geometries_shape_oracle.rs; webgpu_modifier_curve | Flow takes one mesh, not an Object3D clone |
| `EdgeSplitModifier` | Absent | — | — |  |
| `SimplifyModifier` | Absent | — | — |  |
| `TessellateModifier` | Absent | — | — |  |
| `Capsule` | Absent | — | — | raw hit is core CapsuleGeometry, not the math Capsule |
| `ColorConverter` | Absent | — | — |  |
| `ColorSpaces` | Absent | — | — | Display P3/Rec2020/extended sRGB absent; ColorSpace enum has NoColorSpace/Srgb/LinearSrgb only (src/math/color_management.rs:55) |
| `ConvexHull` | Absent | — | — |  |
| `ImprovedNoise` | Present | addons::improved_noise::ImprovedNoise (src/addons/improved_noise.rs:55) | webgpu_volume_perlin |  |
| `Lut` | Absent | — | — |  |
| `MeshSurfaceSampler` | Absent | — | — |  |
| `OBB` | Absent | — | — |  |
| `Octree` | Absent | — | — |  |
| `SimplexNoise` | Present | addons::simplex_noise::SimplexNoise (src/addons/simplex_noise.rs:79) | unit test against three's JS (2D/3D/4D, seeded); DenoiseNode's noise texture | takes its random source as an argument (three reads `Math.random`) |
| `ConvexObjectBreaker` | Absent | — | — |  |
| `GPUComputationRenderer` | N.A. | — | — | WebGL-only |
| `Gyroscope` | Absent | — | — |  |
| `MD2Character` | Absent | — | — |  |
| `MD2CharacterComplex` | Absent | — | — |  |
| `MorphAnimMesh` | Absent | — | — |  |
| `MorphBlendMesh` | Absent | — | — |  |
| `ProgressiveLightMap` | N.A. | — | — | WebGL-only |
| `ProgressiveLightMapGPU` | Absent | — | — |  |
| `RollerCoaster` | Absent | — | — |  |
| `Sculptor` | Absent | — | — |  |
| `SculptorMesh` | Absent | — | — |  |
| `SculptorTools` | Absent | — | — |  |
| `SculptorUtils` | Absent | — | — |  |
| `TileCreasedNormalsPlugin` | N.A. | — | — | JS-library plugin (3d-tiles-renderer) |
| `TubePainter` | Absent | — | — |  |
| `Volume` | Absent | — | — | raw hit webgpu_volume_perlin does not use Volume |
| `VolumeSlice` | Absent | — | — |  |
| `AnimationPathHelper` | Absent | — | — |  |
| `LightProbeGridHelper` | Absent | — | — |  |
| `LightProbeGridHelperWebGL` | N.A. | — | — | WebGL-only |
| `LightProbeHelper` | N.A. | — | — | WebGL-only |
| `LightProbeHelperGPU` | Present | LightProbeHelper (src/addons/helpers.rs:21) | webgpu_lightprobe, webgpu_lightprobe_cubecamera (graded) |  |
| `LightProbeGenerator` | Present | LightProbeGenerator (src/addons/lights.rs:14) | webgpu_lightprobe, webgpu_lightprobe_cubecamera (graded); tests/addons_light_probe_generator.rs | fromCubeTexture and fromCubeRenderTarget; row added after the first extraction missed it |
| `OctreeHelper` | Absent | — | — |  |
| `PositionalAudioHelper` | N.A. | — | — | audio DOM |
| `RapierHelper` | Absent | — | — |  |
| `RectAreaLightHelper` | Absent | — | — |  |
| `TextureHelper` | N.A. | — | — | WebGL-only |
| `TextureHelperGPU` | Absent | — | — |  |
| `VertexNormalsHelper` | Absent | — | — |  |
| `VertexTangentsHelper` | Absent | — | — |  |
| `ViewHelper` | Absent | — | — |  |
| `ColorEnvironment` | Absent | — | — |  |
| `DebugEnvironment` | Absent | — | — |  |
| `RoomEnvironment` | Present | RoomEnvironment (src/environments/room_environment.rs:38) | tests/room_environment.rs; webgpu_postprocessing_sobel |  |

### Supplementary: `examples/jsm/tsl/display/*.js`

These 48 files are absent from raw.csv (the extraction skipped `tsl/display`) and are not counted above. 44 Present, 4 Partial, 0 Absent.

| file | status | three-rs port and check |
|---|---|---|
| `AfterImageNode.js` | Present | after_image; tests/nodes_display_wgsl.rs; webgpu_postprocessing_afterimage (ported, ungraded) |
| `AnaglyphPassNode.js` | Present | anaglyph_pass/AnaglyphPassNode, all 21 algorithm × colour-mode matrices; tests/cameras_stereo_camera.rs (matrices and eyes vs three), tests/nodes_display_wgsl.rs (quad gate), tests/stereo_frames.rs; webgpu_display_stereo's anaglyph effect (not the graded default) |
| `BilateralBlurNode.js` | Present | bilateral_blur/BilateralBlurNode (src/nodes/display/bilateral_blur.rs:50); tests/nodes_display_wgsl.rs (horizontal and vertical gates); webgpu_postprocessing_godrays (graded); two materials instead of one with a swapped texture; no dispose() |
| `BleachBypass.js` | Present | bleach (src/nodes/display/bleach_bypass.rs:16); tests/nodes_display_wgsl.rs (three's dump of tools/dump-pages/film_sepia_bleach.html, m03; no webgpu page uses it) |
| `BloomNode.js` | Present | bloom/BloomNode; webgpu_postprocessing_bloom, _bloom_emissive, _bloom_selective, _anamorphic |
| `boxBlur.js` | Present | box_blur; tests/nodes_display_wgsl.rs; webgpu_postprocessing_dof_basic (graded) |
| `ChromaticAberrationNode.js` | Present | chromatic_aberration; webgpu_postprocessing_ca |
| `CRT.js` | Partial | barrel_uv, barrel_mask, color_bleeding, scanlines, vignette (src/nodes/display/crt.rs); tests/nodes_display_wgsl.rs (webgpu_postprocessing_retro m08, m10) gates all but barrelMask, which no page uses; webgpu_postprocessing_retro (ported, ungraded: three fails its own reference here) |
| `DenoiseNode.js` | Present | denoise/DenoiseNode (src/nodes/display/denoise.rs:49,59); tests/nodes_display_wgsl.rs (denoise and denoise_from_depth gates, tools/dump-pages/denoise.html m03 and m05), tests/denoise_frames.rs; no r187 page uses it (ungraded); the noise texture is seeded from the harness's deterministic sequence, not `Math.random`; log depth and dispose() are not ported |
| `depthAwareBlend.js` | Present | depth_aware_blend (src/nodes/display/depth_aware_blend.rs:96); tests/nodes_display_wgsl.rs; webgpu_postprocessing_godrays (graded); perspective camera only, as in three; a baseNode with its own uvNode is not ported |
| `depthAwareBlur.js` | Present | depth_aware_blur (src/nodes/tsl/depth_aware_blur.rs:53); tests/nodes_display_wgsl.rs (ssao_blur gate, tools/dump-pages/ssao.html m04), tests/ssao_frames.rs; webgpu_postprocessing_ao's SSAO mode (ungraded); the logarithmic-depth branch is not ported |
| `DepthOfFieldNode.js` | Present | dof/DepthOfFieldNode; tests/nodes_display_wgsl.rs (`dof_*`: all seven distinct quad shaders); webgpu_postprocessing_dof (ported, ungraded: three's own e2e exception list) |
| `DotScreenNode.js` | Present | dot_screen; tests/nodes_display_wgsl.rs; webgpu_postprocessing (ported, ungraded) |
| `FilmNode.js` | Present | film (src/nodes/display/film.rs:15); tests/nodes_display_wgsl.rs (film_sepia_bleach dump, m07 without an intensity, m09 with one; no webgpu page uses it) |
| `FSR1Node.js` | Present | fsr1/Fsr1Node (src/nodes/display/fsr1.rs); tests/nodes_display_wgsl.rs (fsr1_easu and fsr1_rcas gates, webgpu_upscaling_fsr1 m36 and m38), tests/fsr1_frames.rs; webgpu_upscaling_fsr1 (ported, ungraded: three fails its own reference here); contextNode and dispose() are not ported |
| `FXAANode.js` | Present | fxaa; webgpu_postprocessing_fxaa |
| `GaussianBlurNode.js` | Present | gaussian_blur; tests/nodes_display_wgsl.rs; webgpu_procedural_texture |
| `GodraysNode.js` | Partial | godrays/GodraysNode (src/nodes/display/godrays.rs:74); tests/nodes_display_wgsl.rs; webgpu_postprocessing_godrays (graded); point lights only: the DirectionalLight branch, log depth and dispose() are not ported |
| `GTAONode.js` | Present | gtao/GtaoNode, ao() (src/nodes/display/gtao.rs:61,70); tests/nodes_display_wgsl.rs (body and getScreenPositionFromClip gates), tests/gtao_frames.rs; webgpu_postprocessing_ao (graded) |
| `hashBlur.js` | Present | hash_blur; tests/nodes_display_wgsl.rs (loop gated against three's webgpu_backdrop_area dump, taps through viewportSharedTexture) |
| `ImportanceSampledEnvironment.js` | Present | ImportanceSampledEnvironment/EnvMapCdfGenerator (src/nodes/display/importance_sampled_environment.rs:324,227); tests/nodes_display_wgsl.rs (`env_sample_reflect`, `env_sample_brdf`, `env_sample_mis` and its `equirectDirPdf`/`misPowerHeuristic` function gates, against three's dump of tools/dump-pages/specular_helpers.html m05, m06, m08); the CDF tables by the module's 4×2 unit test; webgpu_postprocessing_ssr_denoise (ported, ungraded: three's own e2e exception list; the page leaves importance sampling off); a same-size `updateFrom()` rewrites the textures in place, a resized one allocates new textures only later graphs read (docs/nodes.md §85.2) |
| `LensflareNode.js` | Present | lensflare/LensflareNode (src/nodes/display/lensflare.rs:84); tests/nodes_display_wgsl.rs; webgpu_postprocessing_lensflare (graded); takes a texture: the caller writes convertToTexture()'s rtt(); no dispose() |
| `Lut3DNode.js` | Present | lut_3d; tests/nodes_display_wgsl.rs; webgpu_postprocessing_3dlut (graded); the table is fixed when the node is built (no `lutNode.value` swap) |
| `MotionBlur.js` | Present | motion_blur; tests/nodes_display_wgsl.rs; webgpu_postprocessing_motion_blur (graded) |
| `OITPassNode.js` | Present | oit_pass (src/nodes/display/oit_pass.rs:124); tests/nodes_display_wgsl.rs (composite and both accumulation materials gated against three's webgpu_oit dump); tests/oit_frames.rs (draw-order independence on the GPU); webgpu_oit (graded); WebGL samples=0 branch, transmissionNode clause, autoClearColor/Stencil copies, setMRT and dispose not ported (docs/nodes.md §82.5) |
| `OutlineNode.js` | Present | outline; tests/nodes_display_wgsl.rs (the depth and mask materials and the five quad shaders, dumped by three with an object selected, and the page's output); tests/outline_frames.rs; webgpu_postprocessing_outline (graded, empty selection) |
| `ParallaxBarrierPassNode.js` | Present | parallax_barrier_pass/ParallaxBarrierPassNode; tests/nodes_display_wgsl.rs (quad gate), tests/stereo_frames.rs; webgpu_display_stereo's parallax-barrier effect (not the graded default) |
| `PixelationPassNode.js` | Present | pixelation_pass/PixelationPassNode (src/nodes/display/pixelation_pass.rs:35,24); tests/nodes_display_wgsl.rs; webgpu_postprocessing_pixel (ported, ungraded: three.js fails its own reference on this machine) |
| `radialBlur.js` | Present | radial_blur; webgpu_postprocessing_radial_blur |
| `RecurrentDenoiseNode.js` | Present | recurrent_denoise/RecurrentDenoiseNode (src/nodes/display/recurrent_denoise.rs:177,188); tests/nodes_display_wgsl.rs (recurrent_denoise_diffuse and recurrent_denoise_specular gates, tools/dump-pages/recurrent_denoise.html m09 and m05, and function gates for getNeighborhoodStats, karisTemporalBlend, lobeNormalFalloff and four more), tests/recurrent_denoise_frames.rs; webgpu_postprocessing_ssr_denoise (ported, ungraded: three's own e2e exception list; ssr_denoise_page_denoise gate, tests/ssr_denoise_frames.rs); `raw = null` reads the input (three throws), contextNode is not ported, dispose() drops the node (docs/nodes.md §88.2); a restart allocates the target before the input's pass, which reads it as history (docs/nodes.md §89.2) |
| `RetroPassNode.js` | Partial | retro_pass/RetroPassNode (src/nodes/display/retro_pass.rs:104); tests/retro_frames.rs; webgpu_postprocessing_retro (ported, ungraded: three fails its own reference here). No MeshStandardMaterial + envMap reflection branch, no per-material cache; docs/nodes.md §79.3 |
| `RGBShiftNode.js` | Present | rgb_shift; tests/nodes_display_wgsl.rs; webgpu_postprocessing (ported, ungraded) |
| `Sepia.js` | Present | sepia (src/nodes/display/sepia.rs:13); tests/nodes_display_wgsl.rs (film_sepia_bleach dump, m05; no webgpu page uses it) |
| `Shape.js` | Present | circle (src/nodes/display/shape.rs:18; not core shapeCircle); tests/nodes_display_wgsl.rs (webgpu_postprocessing_retro m08 and m10, inside vignette and the bleed amount) |
| `SharpenNode.js` | Present | sharpen/SharpenNode (src/nodes/display/sharpen.rs:54,62); tests/nodes_display_wgsl.rs (sharpen_rcas and sharpen_rcas_denoise gates, tools/dump-pages/sharpen.html m03 and m06), tests/sharpen_frames.rs; webgpu_upscaling_taau (ported, ungraded: three.js fails its own reference on this machine; three's m40 there is byte-identical to the sharpen_rcas fixture); webgpu_postprocessing_ssr_denoise (ported, ungraded: three's own e2e exception list; ssr_denoise_page_sharpen gate); contextNode and dispose() are not ported |
| `SMAANode.js` | Present | smaa/SmaaNode (src/nodes/display/smaa.rs:72,77); tests/nodes_display_wgsl.rs (smaa_edges, smaa_weights and smaa_blend gates); webgpu_postprocessing_ssr (graded); webgpu_postprocessing_smaa (ported, ungraded: three.js fails its own reference on this machine) |
| `SobelOperatorNode.js` | Present | sobel; webgpu_postprocessing_sobel |
| `SSAAPassNode.js` | Present | SsaaPassNode (src/renderer/ssaa_pass.rs:130); webgpu_postprocessing_ssaa |
| `SSAONode.js` | Present | ssao/SsaoNode (src/nodes/display/ssao.rs:55,66); tests/nodes_display_wgsl.rs (ssao and ssao_blur gates, tools/dump-pages/ssao.html m03 and m04), tests/ssao_frames.rs; webgpu_postprocessing_ao's SSAO mode (ungraded; not wired in the port's example yet: PassNode has no per-pass MSAA sample count); RGBA8 targets in place of RedFormat, log depth and dispose() are not ported |
| `SSGINode.js` | Present | ssgi/SsgiNode (src/nodes/display/ssgi.rs:87,97); tests/nodes_display_wgsl.rs (SSGI body, spatialOffsets, GTAOFastAcos, the page's composite and TRAA resolve gates), tests/ssgi_frames.rs; webgpu_postprocessing_ssgi (ported, ungraded: three's own e2e exception list). An arbitrary `normalNode`, `normalNode = null` (getNormalFromDepth), log depth, the `SSGI.AO` name, `contextNode` and `dispose()` are not ported |
| `SSRNode.js` | Present | ssr/SsrNode (src/nodes/display/ssr.rs:175,186); both paths: stochastic = false (tests/nodes_display_wgsl.rs ssr, ssr_copy, ssr_blur and ssr_resolve gates; webgpu_postprocessing_ssr, graded) and stochastic = true with binaryRefine, reflectNonMetals, the environment fallback and setHistory() (ssr_stochastic, ssr_screen_border_factor, ssr_stochastic_refine and ssr_reflect_non_metals gates, tools/dump-pages/ssr_stochastic.html m10, m14 and m16; tests/ssr_stochastic_frames.rs; webgpu_postprocessing_ssr_denoise (ported, ungraded: three's own e2e exception list, ssr_denoise_page_ssr gate, tests/ssr_denoise_frames.rs); resolutionScale ≠ 1, orthographic cameras and log depth are not ported |
| `SSSNode.js` | Partial | sss/SssNode (src/nodes/display/sss.rs:102,111); tests/nodes_display_wgsl.rs (SSS quad and ground shadow-context gates), tests/sss_frames.rs; webgpu_postprocessing_sss (graded). No orthographic camera, no logarithmic depth, no `RedFormat` target |
| `StereoCompositePassNode.js` | Present | CompositeState (crate-private base of the two composite passes); tests/stereo_frames.rs; no `contextNode`, partial renderer-state save |
| `StereoPassNode.js` | Present | stereo_pass/StereoPassNode; tests/stereo_frames.rs; webgpu_display_stereo (graded) |
| `TAAUNode.js` | Present | taau/TaauNode (src/nodes/display/taau.rs:106,116), with the `TAAUtils.js` helpers it shares with TRAANode in src/nodes/display/taa_utils.rs; tests/nodes_display_wgsl.rs (taau_seed, taau_resolve, taau_clip_aabb and taau_flicker_reduction gates, webgpu_upscaling_taau m36 and m38), tests/taau_frames.rs; webgpu_upscaling_taau (ported, ungraded: three.js fails its own reference on this machine). Orthographic cameras, log and reversed depth, an RTT beauty input and a non-global velocity are not ported |
| `TemporalReprojectNode.js` | Present | temporal_reproject/TemporalReprojectNode (src/nodes/display/temporal_reproject.rs:131,143); tests/nodes_display_wgsl.rs (temporal_reproject seed, resolve, resolve_specular and layout-fn gates), tests/temporal_reproject_frames.rs; webgpu_postprocessing_ssr_denoise (pending); orthographic cameras and log depth are not ported |
| `TRAANode.js` | Present | traa/TraaNode; tests/nodes_display_wgsl.rs (resolve, subpixel correction, clip AABB, flicker reduction gates), tests/traa_frames.rs; webgpu_postprocessing_traa (ported, ungraded: three's own e2e exception list) |
| `TransitionNode.js` | Present | transition; webgpu_postprocessing_transition |

## TSL

683 names exported through `three/tsl`, grouped into families by the file that defines each name. Many Present rows are verified indirectly: the function is called by material or renderer code that graded examples render (shown as "indirect: used by …"). Methods count: `mixElement` is `NodeRef::mix`.

### math

108 of 109 applicable present (1 Partial, 0 Absent, 0 N.A.).

Partial: `bitcast`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `bitcast` | Partial | bitcast (src/nodes/tsl/wrappers.rs:454, private) | tests/nodes_tsl_batch.rs | private; reachable only via floatBitsToInt/intBitsToFloat family |
| `floatBitsToInt` | Present | float_bits_to_int (src/nodes/tsl/wrappers.rs:475) | tests/nodes_tsl_batch.rs |  |
| `floatBitsToUint` | Present | float_bits_to_uint (src/nodes/tsl/wrappers.rs:480) | tests/nodes_tsl_batch.rs |  |
| `intBitsToFloat` | Present | int_bits_to_float (src/nodes/tsl/wrappers.rs:485) | tests/nodes_tsl_batch.rs |  |
| `uintBitsToFloat` | Present | uint_bits_to_float (src/nodes/tsl/wrappers.rs:490) | tests/nodes_tsl_batch.rs |  |
| `countTrailingZeros` | Present | count_trailing_zeros (src/nodes/tsl/wrappers.rs:314) | tests/nodes_tsl_batch.rs |  |
| `countLeadingZeros` | Present | count_leading_zeros (src/nodes/tsl/wrappers.rs:318) | tests/nodes_tsl_batch.rs |  |
| `countOneBits` | Present | count_one_bits (src/nodes/tsl/wrappers.rs:309) | tests/nodes_tsl_batch.rs |  |
| `hash` | Present | hash (src/nodes/tsl/wrappers.rs:550) | tests/nodes_tsl_batch.rs |  |
| `parabola` | Present | parabola (src/nodes/tsl/wrappers.rs:400) | tests/nodes_tsl_batch.rs |  |
| `gain` | Present | gain (src/nodes/tsl/wrappers.rs:408) | tests/nodes_tsl_batch.rs |  |
| `pcurve` | Present | pcurve (src/nodes/tsl/wrappers.rs:418) | tests/nodes_tsl_batch.rs |  |
| `sinc` | Present | sinc (src/nodes/tsl/wrappers.rs:428) | tests/nodes_tsl_batch.rs |  |
| `packSnorm2x16` | Present | pack_snorm_2x16 (src/nodes/tsl/wrappers.rs:536) | tests/nodes_tsl_batch.rs |  |
| `packUnorm2x16` | Present | pack_unorm_2x16 (src/nodes/tsl/wrappers.rs:541) | tests/nodes_tsl_batch.rs |  |
| `packHalf2x16` | Present | pack_half_2x16 (src/nodes/tsl/wrappers.rs:547) | tests/nodes_tsl_batch.rs |  |
| `packSnorm4x8` | Present | pack_snorm_4x8 (src/nodes/tsl/wrappers.rs:553) | tests/nodes_tsl_batch.rs |  |
| `packUnorm4x8` | Present | pack_unorm_4x8 (src/nodes/tsl/wrappers.rs:559) | tests/nodes_tsl_batch.rs |  |
| `dot4U8Packed` | Present | dot_4u8_packed (src/nodes/tsl/wrappers.rs:608) | tests/nodes_tsl_batch.rs | native builtin only; the no-feature emulation is not ported |
| `dot4I8Packed` | Present | dot_4i8_packed (src/nodes/tsl/wrappers.rs:614) | tests/nodes_tsl_batch.rs | native builtin only; the no-feature emulation is not ported |
| `pack4xI8` | Present | pack_4x_i8 (src/nodes/tsl/wrappers.rs:619) | tests/nodes_tsl_batch.rs | native builtin only |
| `pack4xU8` | Present | pack_4x_u8 (src/nodes/tsl/wrappers.rs:624) | tests/nodes_tsl_batch.rs | native builtin only |
| `pack4xI8Clamp` | Present | pack_4x_i8_clamp (src/nodes/tsl/wrappers.rs:630) | tests/nodes_tsl_batch.rs | native builtin only |
| `pack4xU8Clamp` | Present | pack_4x_u8_clamp (src/nodes/tsl/wrappers.rs:636) | tests/nodes_tsl_batch.rs | native builtin only |
| `unpack4xI8` | Present | unpack_4x_i8 (src/nodes/tsl/wrappers.rs:641) | tests/nodes_tsl_batch.rs | native builtin only |
| `unpack4xU8` | Present | unpack_4x_u8 (src/nodes/tsl/wrappers.rs:646) | tests/nodes_tsl_batch.rs | native builtin only |
| `unpackSnorm2x16` | Present | unpack_snorm_2x16 (src/nodes/tsl/wrappers.rs:565) | tests/nodes_tsl_batch.rs |  |
| `unpackUnorm2x16` | Present | unpack_unorm_2x16 (src/nodes/tsl/wrappers.rs:571) | tests/nodes_tsl_batch.rs |  |
| `unpackHalf2x16` | Present | unpack_half_2x16 (src/nodes/tsl/wrappers.rs:577) | tests/nodes_tsl_batch.rs |  |
| `unpackSnorm4x8` | Present | unpack_snorm_4x8 (src/nodes/tsl/wrappers.rs:583) | tests/nodes_tsl_batch.rs |  |
| `unpackUnorm4x8` | Present | unpack_unorm_4x8 (src/nodes/tsl/wrappers.rs:589) | tests/nodes_tsl_batch.rs |  |
| `triNoise3D` | Present | tri_noise_3d (src/nodes/tsl/wrappers.rs:615) | tests/nodes_tsl_batch.rs |  |
| `EPSILON` | Present | epsilon (src/nodes/tsl/wrappers.rs:225) | tests/nodes_tsl_batch.rs |  |
| `INFINITY` | Present | infinity (src/nodes/tsl/wrappers.rs:231) | tests/nodes_tsl_batch.rs |  |
| `PI` | Present | pi (src/nodes/tsl/wrappers.rs:209) | tests/nodes_tsl_batch.rs |  |
| `PI2` | Present | pi2 (src/nodes/tsl/wrappers.rs:215) | tests/nodes_tsl_batch.rs |  |
| `TWO_PI` | Present | two_pi (src/nodes/tsl.rs:713) | webgpu_compute_points (graded) |  |
| `HALF_PI` | Present | half_pi (src/nodes/tsl/wrappers.rs:220) | tests/nodes_tsl_batch.rs |  |
| `all` | Present | all (src/nodes/tsl.rs:619) | tests/nodes_tsl_batch.rs |  |
| `any` | Present | any (src/nodes/tsl/wrappers.rs:455) | tests/nodes_tsl_batch.rs |  |
| `radians` | Present | radians (src/nodes/tsl/wrappers.rs:301) | tests/nodes_tsl_batch.rs |  |
| `degrees` | Present | degrees (src/nodes/tsl/wrappers.rs:297) | tests/nodes_tsl_batch.rs |  |
| `exp` | Present | exp (src/nodes/tsl.rs:684) | tests/nodes_fog.rs, webgpu_skinning_points (graded) |  |
| `exp2` | Present | exp2 (src/nodes/tsl.rs:663) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `log` | Present | log (src/nodes/tsl.rs:677) | tests/nodes_frame.rs |  |
| `log2` | Present | log2 (src/nodes/tsl.rs:670) | tests/pmrem.rs |  |
| `sqrt` | Present | sqrt (src/nodes/tsl.rs:1484) | webgpu_compute_texture (graded) |  |
| `inverseSqrt` | Present | inverse_sqrt (src/nodes/tsl.rs:1419) | indirect: used by src/nodes/pmrem_utils.rs |  |
| `floor` | Present | floor (src/nodes/tsl.rs:642) | tests/nodes_compute_indirect_wgsl.rs, webgpu_instance_uniform (graded) |  |
| `ceil` | Present | ceil (src/nodes/tsl.rs:628) | indirect: used by src/nodes/alpha_hash.rs |  |
| `normalize` | Present | .normalize() (src/nodes/tsl.rs:1621) | webgpu_deferred (graded) |  |
| `fract` | Present | fract (src/nodes/tsl.rs:649) | tests/nodes_tsl_batch.rs, webgpu_tsl_interoperability (graded) |  |
| `sin` | Present | .sin() (src/nodes/tsl.rs:1629) | tests/nodes_compute_indirect_wgsl.rs, webgpu_clearcoat (graded) |  |
| `sinh` | Present | sinh (src/nodes/tsl/wrappers.rs:265) | tests/nodes_tsl_batch.rs |  |
| `cos` | Present | .cos() (src/nodes/tsl.rs:1625) | tests/nodes_custom.rs, webgpu_clearcoat (graded) |  |
| `cosh` | Present | cosh (src/nodes/tsl/wrappers.rs:269) | tests/nodes_tsl_batch.rs |  |
| `tan` | Present | tan (src/nodes/tsl/wrappers.rs:261) | tests/nodes_tsl_batch.rs, webgpu_loader_gltf (graded) |  |
| `tanh` | Present | tanh (src/nodes/tsl/wrappers.rs:273) | tests/nodes_tsl_batch.rs |  |
| `asin` | Present | asin (src/nodes/tsl/wrappers.rs:257) | tests/nodes_tsl_batch.rs |  |
| `asinh` | Present | asinh (src/nodes/tsl/wrappers.rs:277) | tests/nodes_tsl_batch.rs |  |
| `acos` | Present | acos (src/nodes/tsl/wrappers.rs:253) | tests/nodes_tsl_batch.rs |  |
| `acosh` | Present | acosh (src/nodes/tsl/wrappers.rs:281) | tests/nodes_tsl_batch.rs |  |
| `atan` | Present | atan (src/nodes/tsl/wrappers.rs:248) | tests/nodes_tsl_batch.rs, webgpu_pmrem_test (graded) |  |
| `atanh` | Present | atanh (src/nodes/tsl/wrappers.rs:285) | tests/nodes_tsl_batch.rs |  |
| `abs` | Present | abs (src/nodes/tsl.rs:784) | tests/nodes_range_buffers.rs, webgpu_compute_points (graded) |  |
| `sign` | Present | sign (src/nodes/tsl.rs:656) | webgpu_tsl_vfx_flames (graded) |  |
| `length` | Present | length (src/nodes/tsl.rs:698) | tests/scene_webgpu_materials.rs, webgpu_compute_points (graded) |  |
| `negate` | Present | .negate() (src/nodes/tsl.rs:1612) | tests/scene_webgpu_materials.rs, webgpu_compute_points (graded) |  |
| `oneMinus` | Present | .one_minus() (src/nodes/tsl.rs:1607) | webgpu_deferred (graded) |  |
| `dFdx` | Present | dpdx (src/nodes/tsl.rs:818) | indirect: used by src/nodes/alpha_hash.rs |  |
| `dFdy` | Present | dpdy (src/nodes/tsl.rs:827) | indirect: used by src/nodes/alpha_hash.rs |  |
| `round` | Present | round (src/nodes/tsl/wrappers.rs:289) | tests/nodes_tsl_batch.rs, webgpu_instance_points (graded) |  |
| `reciprocal` | Present | .reciprocal() (src/nodes/tsl.rs:1684) | indirect: used by src/materials/physical.rs |  |
| `trunc` | Present | trunc (src/nodes/tsl/wrappers.rs:293) | tests/nodes_tsl_batch.rs, webgpu_volume_perlin (graded) |  |
| `fwidth` | Present | fwidth (src/nodes/tsl.rs:792) | indirect: used by sdf-text/src/batched_text.rs |  |
| `transpose` | Present | transpose (src/nodes/tsl/wrappers.rs:305) | tests/nodes_tsl_batch.rs |  |
| `determinant` | Present | determinant (src/nodes/tsl/wrappers.rs:324) | tests/nodes_tsl_batch.rs |  |
| `inverse` | Present | inverse (src/nodes/tsl/wrappers.rs:331) | tests/nodes_tsl_batch.rs |  |
| `min` | Present | min_of (src/nodes/tsl.rs:691) | indirect: used by src/nodes/pmrem_utils.rs |  |
| `max` | Present | max (src/nodes/tsl.rs:1491) | tests/nodes_instanced_attributes.rs, webgpu_compute_points (graded) |  |
| `step` | Present | step (src/nodes/tsl.rs:4893) | tests/nodes_display_wgsl.rs, webgpu_mrt (graded) |  |
| `reflect` | Present | reflect (src/nodes/tsl.rs:635) | indirect: used by src/materials/environment.rs |  |
| `distance` | Present | distance (src/nodes/tsl.rs:707) | webgpu_layers (graded) |  |
| `difference` | Present | difference (src/nodes/tsl/wrappers.rs:370) | tests/nodes_tsl_batch.rs |  |
| `dot` | Present | dot (src/nodes/tsl.rs:609) | tests/nodes_dot_widening.rs, webgpu_materials (graded) |  |
| `cross` | Present | cross (src/nodes/tsl.rs:614) | webgpu_struct_drawindirect (graded) |  |
| `pow` | Present | .pow() (src/nodes/tsl.rs:1674) | webgpu_instance_mesh (graded) |  |
| `pow2` | Present | pow2 (src/nodes/tsl/wrappers.rs:353) | tests/nodes_tsl_batch.rs |  |
| `pow3` | Present | .pow3() (src/nodes/tsl.rs:1679) | tests/nodes_tsl_batch.rs, webgpu_tsl_galaxy (graded) |  |
| `pow4` | Present | pow4 (src/nodes/tsl/wrappers.rs:364) | tests/nodes_tsl_batch.rs |  |
| `transformDirection` | Present | transform_direction (src/nodes/tsl.rs:4918) | webgpu_tsl_raging_sea (graded) |  |
| `transformNormalByViewMatrix` | Present | transform_normal_by_view_matrix (src/nodes/tsl/wrappers.rs:463) | tests/nodes_tsl_batch.rs |  |
| `transformNormalByInverseViewMatrix` | Present | transform_normal_by_inverse_view_matrix (src/nodes/tsl/wrappers.rs:513) | tests/nodes_tsl_batch.rs |  |
| `cbrt` | Present | cbrt (src/nodes/tsl/wrappers.rs:376) | tests/nodes_tsl_batch.rs |  |
| `lengthSq` | Present | length_sq (src/nodes/tsl/wrappers.rs:382) | tests/nodes_tsl_batch.rs |  |
| `mix` | Present | mix (src/nodes/tsl.rs:598) | tests/nodes_custom.rs, webgpu_cubemap_mix (graded) |  |
| `clamp` | Present | .clamp() (src/nodes/tsl.rs:1701) | webgpu_particles (graded) |  |
| `saturate` | Present | .saturate() (src/nodes/tsl.rs:1659) | tests/renderer_sprites.rs, webgpu_shadowmap (graded) |  |
| `refract` | Present | refract (src/nodes/tsl.rs:621) | indirect: used by src/materials/transmission.rs |  |
| `smoothstep` | Present | smoothstep (src/nodes/tsl.rs:807) | tests/nodes_custom.rs, webgpu_tsl_earth (graded) |  |
| `faceForward` | Present | face_forward (src/nodes/tsl/wrappers.rs:388) | tests/nodes_tsl_batch.rs |  |
| `rand` | Present | rand (src/nodes/tsl/wrappers.rs:564) | tests/nodes_tsl_batch.rs |  |
| `mixElement` | Present | NodeRef::mix (src/nodes/tsl.rs:1713) | webgpu_cubemap_mix (graded) | method form |
| `smoothstepElement` | Present | NodeRef::smoothstep (src/nodes/tsl/wrappers.rs:1154) | tests/nodes_tsl_batch.rs | method form |
| `stepElement` | Present | NodeRef::step (src/nodes/tsl/wrappers.rs:1160) | tests/nodes_tsl_batch.rs | method form |
| `faceforward` | Present | faceforward (src/nodes/tsl/wrappers.rs:438) | tests/nodes_tsl_batch.rs | deprecated alias of faceForward |
| `inversesqrt` | Present | inversesqrt (src/nodes/tsl/wrappers.rs:449) | tests/nodes_tsl_batch.rs | deprecated alias of inverseSqrt |
| `checker` | Present | checker (src/nodes/tsl.rs:835) | webgpu_lights_phong (graded) |  |
| `shapeCircle` | Present | shape_circle (src/nodes/tsl.rs:3813) | webgpu_instance_points (graded) |  |

### operators

51 of 54 applicable present (1 Partial, 2 Absent, 14 N.A.).

Missing (Absent): `Switch`, `Stack`.

Partial: `mat4`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `assign` | Present | .assign() (src/nodes/tsl.rs:1933) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_points (graded) |  |
| `addMethodChaining` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `defined` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `getConstNodeType` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `ShaderNode` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeObject` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeObjectIntent` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeObjects` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeArray` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeProxy` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeImmutable` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeProxyIntent` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `nodeProxyConstructor` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `Fn` | Present | shader_fn (src/nodes/tsl.rs:4473) | tests/nodes_mx_library.rs |  |
| `setCurrentStack` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `getCurrentStack` | N.A. | — | — | JS metaprogramming; TSLCore.js |
| `If` | Present | if_else (src/nodes/tsl.rs:4845) | webgpu_texturegather (graded) |  |
| `Switch` | Absent | — | — | comment only: src/animation/animation_action.rs (false positive) |
| `Stack` | Absent | — | — | bodies are Vec<NodeRef>; block() at src/nodes/tsl.rs:4725 |
| `color` | Present | color (src/nodes/tsl/wrappers.rs:112) | tests/nodes_tsl_batch.rs | takes hex only |
| `float` | Present | float (src/nodes/tsl.rs:267) | tests/nodes_custom.rs, webgpu_compute_texture (graded) |  |
| `int` | Present | int (src/nodes/tsl.rs:272) | tests/nodes_mx_library.rs, webgpu_shadowmap (graded) |  |
| `uint` | Present | uint (src/nodes/tsl.rs:4900) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_texture (graded) |  |
| `bool` | Present | boolean (src/nodes/tsl.rs:277) | webgpu_volume_perlin (graded) |  |
| `vec2` | Present | vec2 (src/nodes/tsl.rs:282), vec2_join (:308) | tests/nodes_custom.rs |  |
| `ivec2` | Present | ivec2 (src/nodes/tsl.rs:4297) | webgpu_texturegather (graded) |  |
| `uvec2` | Present | uvec2 (src/nodes/tsl/wrappers.rs:136) | tests/nodes_tsl_batch.rs |  |
| `bvec2` | Present | bvec2 (src/nodes/tsl/wrappers.rs:156) | tests/nodes_tsl_batch.rs |  |
| `vec3` | Present | vec3 (src/nodes/tsl.rs:287), vec3_join (:313) | tests/nodes_custom.rs |  |
| `ivec3` | Present | ivec3 (src/nodes/tsl/wrappers.rs:148) | tests/nodes_tsl_batch.rs |  |
| `uvec3` | Present | uvec3 (src/nodes/tsl/wrappers.rs:140) | tests/nodes_tsl_batch.rs |  |
| `bvec3` | Present | bvec3 (src/nodes/tsl/wrappers.rs:160) | tests/nodes_tsl_batch.rs |  |
| `vec4` | Present | vec4 (src/nodes/tsl.rs:298), vec4_join (:318) | tests/nodes_custom.rs |  |
| `ivec4` | Present | ivec4 (src/nodes/tsl/wrappers.rs:152) | tests/nodes_tsl_batch.rs |  |
| `uvec4` | Present | uvec4 (src/nodes/tsl/wrappers.rs:144) | tests/nodes_tsl_batch.rs |  |
| `bvec4` | Present | bvec4 (src/nodes/tsl/wrappers.rs:164) | tests/nodes_tsl_batch.rs |  |
| `mat2` | Present | mat2 (src/nodes/tsl/wrappers.rs:174) | tests/nodes_tsl_batch.rs |  |
| `mat3` | Present | mat3 (src/nodes/tsl/wrappers.rs:179) | indirect: used by src/nodes/display/sobel.rs |  |
| `mat4` | Partial | mat4 (src/nodes/tsl/wrappers.rs:184) | webgpu_multisampled_renderbuffers (#[ignore]d) | no graded or test check |
| `element` | Present | StorageArray::element (src/nodes/tsl.rs:3644) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_points (graded) |  |
| `convert` | Present | NodeRef::to(Type) (src/nodes/tsl.rs) | tests/nodes_custom.rs | method form |
| `split` | Present | NodeRef::swizzle (src/nodes/tsl.rs) | tests/nodes_custom.rs | method form |
| `array` | Present | const_array (src/nodes/tsl.rs:323) | indirect: used by src/nodes/display/bloom.rs |  |
| `add` | Present | .add() (src/nodes/tsl.rs:1528) | tests/nodes_compute_indirect_wgsl.rs, webgpu_clearcoat (graded) |  |
| `sub` | Present | .sub() (src/nodes/tsl.rs:1532) | tests/nodes_custom.rs, webgpu_compute_points (graded) |  |
| `mul` | Present | .mul() (src/nodes/tsl.rs:1536) | tests/nodes_custom.rs, webgpu_compute_points (graded) |  |
| `div` | Present | .div() (src/nodes/tsl.rs:1540) | tests/nodes_texture_wgsl.rs, webgpu_compute_texture (graded) |  |
| `mod` | Present | mod_ (src/nodes/tsl/wrappers.rs:523) | tests/nodes_tsl_batch.rs, webgpu_tsl_halftone (graded) |  |
| `equal` | Present | .equal() (src/nodes/tsl.rs:1549) | webgpu_tsl_interoperability (graded) |  |
| `notEqual` | Present | .not_equal() (src/nodes/tsl.rs:1553) | indirect: used by src/nodes/morph.rs |  |
| `lessThan` | Present | .less_than() (src/nodes/tsl.rs:1569) | tests/nodes_tsl_batch.rs, webgpu_texturegrad (graded) |  |
| `greaterThan` | Present | .greater_than() (src/nodes/tsl.rs:1561) | tests/nodes_mx_noise.rs, webgpu_shadowmap (graded) |  |
| `lessThanEqual` | Present | .less_than_equal() (src/nodes/tsl.rs:1557) | webgpu_compute_points (graded) |  |
| `greaterThanEqual` | Present | .greater_than_equal() (src/nodes/tsl.rs:1565) | webgpu_compute_points (graded) |  |
| `and` | Present | .and() (src/nodes/tsl.rs:1573) | tests/nodes_frame.rs, webgpu_texturegrad (graded) |  |
| `or` | Present | .or() (src/nodes/tsl.rs:1577) | tests/e2e/main.rs |  |
| `not` | Present | .not() (src/nodes/tsl.rs:1581) | tests/nodes_compute_wgsl.rs, webgpu_tsl_angular_slicing (graded) |  |
| `xor` | Present | xor (src/nodes/tsl/wrappers.rs:441) | tests/nodes_tsl_batch.rs |  |
| `bitAnd` | Present | .bit_and() (src/nodes/tsl.rs:1594) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `bitNot` | Present | bit_not (src/nodes/tsl/wrappers.rs:446) | tests/nodes_tsl_batch.rs |  |
| `bitOr` | Present | .bit_or() (src/nodes/tsl.rs:1598) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `bitXor` | Present | .bit_xor() (src/nodes/tsl.rs:1602) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `shiftLeft` | Present | .shift_left() (src/nodes/tsl.rs:1586) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `shiftRight` | Present | .shift_right() (src/nodes/tsl.rs:1590) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `incrementBefore` | Present | increment_before (src/nodes/tsl/wrappers.rs:509) | tests/nodes_tsl_batch.rs |  |
| `decrementBefore` | Present | decrement_before (src/nodes/tsl/wrappers.rs:514) | tests/nodes_tsl_batch.rs |  |
| `increment` | Present | increment (src/nodes/tsl/wrappers.rs:496) | tests/nodes_tsl_batch.rs |  |
| `decrement` | Present | decrement (src/nodes/tsl/wrappers.rs:503) | tests/nodes_tsl_batch.rs |  |

### conditionals/flow

9 of 13 applicable present (1 Partial, 3 Absent, 0 N.A.).

Missing (Absent): `parameter`, `stack`, `Continue`, `VarIntent`.

Partial: `overloadingFn`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `parameter` | Absent | — | — | Fn parameters are Rust closures |
| `stack` | Absent | — | — | bodies are Vec<NodeRef>; block() at src/nodes/tsl.rs:4725 |
| `overloadingFn` | Partial | by_position (src/nodes/materialx/mx_noise.rs:834, internal) | — | internal dispatch in MaterialX only |
| `Loop` | Present | loop_n (src/nodes/tsl.rs:4730) | webgpu_volume_perlin (graded) |  |
| `Continue` | Present | continue_loop (src/nodes/tsl.rs:6639) | webgpu_postprocessing_ssr (graded); tests/nodes_display_wgsl.rs (ssr_matches_three) |  |
| `Break` | Present | break_loop (src/nodes/tsl.rs:4831) | webgpu_volume_perlin (graded) |  |
| `call` | Present | call (src/nodes/tsl.rs:4511) | tests/nodes_custom.rs |  |
| `select` | Present | wgsl_select (src/nodes/tsl.rs:4887) | webgpu_volume_perlin (graded) |  |
| `Var` | Present | NodeRef::to_var (src/nodes/tsl.rs:454) | tests/nodes_custom.rs | method form |
| `Const` | Present | NodeRef::to_const (src/nodes/tsl.rs:466) | tests/nodes_custom.rs | method form |
| `VarIntent` | Absent | — | — |  |
| `Discard` | Present | discard (src/nodes/tsl.rs:4875) | webgpu_deferred (graded) |  |
| `Return` | Present | return_statement (src/nodes/tsl.rs:4870) | tests/nodes_custom.rs |  |

### textures

17 of 23 applicable present (1 Partial, 5 Absent, 0 N.A.).

Missing (Absent): `cubeTextureBase`, `uniformCubeTexture`, `uniformTexture`, `sampler`, `samplerComparison`.

Partial: `textureLoad`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `equirectUV` | Present | equirect_uv (src/nodes/tsl.rs:3464) | webgpu_equirectangular (graded) |  |
| `equirectDirection` | Present | equirect_direction (src/nodes/tsl.rs:4394) | tests/nodes_tsl_batch.rs |  |
| `matcapUV` | Present | matcap_uv (src/nodes/tsl.rs:4413) | tests/nodes_tsl_batch.rs |  |
| `maxMipLevel` | Present | max_mip_level (src/nodes/tsl.rs:4432) | tests/nodes_tsl_batch.rs | takes the Texture, not a texture node |
| `spritesheetUV` | Present | spritesheet_uv (src/nodes/tsl.rs:4449) | tests/nodes_tsl_batch.rs |  |
| `triplanarTextures` | Present | triplanar_textures (src/nodes/tsl.rs:4471) | tests/nodes_tsl_batch.rs | takes Textures, not texture nodes |
| `triplanarTexture` | Present | triplanar_texture (src/nodes/tsl.rs:3279) | webgpu_materials (graded) |  |
| `cubeTextureBase` | Absent | — | — |  |
| `cubeTexture` | Present | cube_texture (src/nodes/tsl.rs:3581) | tests/renderer_textures.rs, webgpu_instance_uniform (graded) |  |
| `uniformCubeTexture` | Absent | — | — |  |
| `textureBicubicLevel` | Present | texture_bicubic_level (src/nodes/tsl.rs:4511) | tests/nodes_tsl_batch.rs | takes the Texture and uv, not a texture node |
| `textureBicubic` | Present | texture_bicubic (src/nodes/tsl.rs:4502) | tests/nodes_tsl_batch.rs | takes the Texture and uv, not a texture node |
| `texture` | Present | texture (src/nodes/tsl.rs:3056) | tests/nodes_texture_wgsl.rs, webgpu_materials (graded) |  |
| `uniformTexture` | Absent | — | — |  |
| `textureLoad` | Partial | texture_load_texel (src/nodes/tsl.rs:4315), texture_load_array (:4331) | webgpu_mesh_batch (graded) | DataTexture/DataArrayTexture only; no general texture(map).load() |
| `textureLevel` | Present | texture_level (src/nodes/tsl.rs:3422) | webgpu_equirectangular (graded) |  |
| `sampler` | Absent | — | — | comment only: src/error.rs |
| `samplerComparison` | Absent | — | — | comment only: src/nodes/builder.rs |
| `textureSize` | Present | texture_size (src/nodes/tsl.rs:4303) | indirect: used by src/nodes/display/box_blur.rs |  |
| `texture3D` | Present | texture_3d (src/nodes/tsl.rs:3092) | tests/nodes_texture_wgsl.rs, webgpu_volume_perlin (graded) |  |
| `texture3DLoad` | Present | texture_3d_load (src/nodes/tsl.rs:4601) | tests/nodes_tsl_batch.rs | filterable volumes only, as texture3D; mip 0 only, no level argument |
| `texture3DLevel` | Present | texture_3d_level (src/nodes/tsl.rs:4613) | tests/nodes_tsl_batch.rs |  |
| `pmremTexture` | Present | PmremEnvironment::new (src/nodes/pmrem_node.rs:64) | tests/nodes_compute_indirect_wgsl.rs, webgpu_clearcoat (graded) |  |

### lighting/material

100 of 121 applicable present (8 Partial, 13 Absent, 0 N.A.).

Missing (Absent): `dashSize`, `gapSize`, `dispersion`, `retroreflectivity`, `materialLineScale`, `materialLineDashSize`, `materialLineGapSize`, `materialLineDashOffset`, `materialDispersion`, `materialRetroreflectivity`, `materialReference`, `lightingContext`, `shadow`.

Partial: `attenuationDistance`, `lights`, `pointShadow`, `BRDF_GGX`, `D_GGX`, `DFGLUT`, `EnvironmentBRDF`, `V_GGX_SmithCorrelated`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `property` | Present | property (src/nodes/tsl.rs:500) | indirect: used by src/nodes/materialx/mx_noise.rs |  |
| `varyingProperty` | Present | varying_property (src/nodes/tsl.rs:4325) | tests/nodes_wgsl_varying.rs, webgpu_struct_drawindirect (graded) |  |
| `diffuseColor` | Present | diffuse_color (src/nodes/tsl.rs:2749) | webgpu_deferred (graded) |  |
| `diffuseContribution` | Present | diffuse_contribution (src/nodes/tsl.rs:2857) | indirect: used by src/materials/physical.rs |  |
| `diffuseRoughness` | Present | diffuse_roughness (src/nodes/tsl.rs:2874) | webgpu_loader_gltf_diffuse_roughness (graded) |  |
| `emissive` | Present | emissive_color (src/nodes/tsl.rs:2783) | webgpu_mrt (graded) |  |
| `roughness` | Present | roughness (src/nodes/tsl.rs:2844) | tests/e2e/main.rs, webgpu_clearcoat (graded) |  |
| `metalness` | Present | metalness (src/nodes/tsl.rs:2839) | tests/e2e/main.rs, webgpu_clearcoat (graded) |  |
| `clearcoat` | Present | clearcoat (src/nodes/tsl.rs:2912) | webgpu_clearcoat (graded) |  |
| `clearcoatRoughness` | Present | clearcoat_roughness (src/nodes/tsl.rs:2915) | webgpu_clearcoat (graded) |  |
| `sheen` | Present | sheen (src/nodes/tsl.rs:2865) | webgpu_loader_gltf_sheen (graded) |  |
| `sheenRoughness` | Present | sheen_roughness (src/nodes/tsl.rs:2868) | webgpu_loader_gltf_sheen (graded) |  |
| `iridescence` | Present | iridescence (src/nodes/tsl.rs:4026) | webgpu_loader_gltf_iridescence (graded) |  |
| `iridescenceIOR` | Present | iridescence_ior (src/nodes/tsl.rs:4029) | webgpu_loader_gltf_iridescence (graded) |  |
| `iridescenceThickness` | Present | iridescence_thickness (src/nodes/tsl.rs:4033) | webgpu_loader_gltf_iridescence (graded) |  |
| `alphaT` | Present | alpha_t (src/nodes/tsl.rs:2903) | indirect: used by src/materials/node_material.rs |  |
| `anisotropy` | Present | anisotropy (src/nodes/tsl.rs:2900) | webgpu_loader_gltf_anisotropy (graded) | IBL only; direct anisotropic BRDF not ported |
| `anisotropyT` | Present | anisotropy_t (src/nodes/tsl.rs:2906) | indirect: used by src/materials/node_material.rs |  |
| `anisotropyB` | Present | anisotropy_b (src/nodes/tsl.rs:2909) | indirect: used by src/materials/node_material.rs |  |
| `specularColor` | Present | specular_color (src/nodes/tsl.rs:2780) | indirect: used by src/materials/physical.rs |  |
| `specularColorBlended` | Present | specular_color_blended (src/nodes/tsl.rs:2847) | indirect: used by src/materials/physical.rs |  |
| `specularF90` | Present | specular_f90 (src/nodes/tsl.rs:2850) | indirect: used by src/materials/physical.rs |  |
| `shininess` | Present | shininess (src/nodes/tsl.rs:2777) | webgpu_lights_phong (graded) |  |
| `output` | Present | output_property (src/nodes/tsl.rs:2771) | tests/renderer_mrt.rs, webgpu_mrt (graded) |  |
| `dashSize` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md:100), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs:23) |
| `gapSize` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md:100), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs:23) |
| `pointWidth` | Present | point_width (src/nodes/tsl.rs:3699) | tests/nodes_tsl_batch.rs (point_width_matches) |  |
| `ior` | Present | ior (src/nodes/tsl.rs:2854) | webgpu_furnace_test (graded) |  |
| `transmission` | Present | transmission (src/nodes/tsl.rs:2920) | webgpu_materials_transmission (graded), webgpu_loader_gltf_transmission (graded), webgpu_loader_gltf_anisotropy (graded); tests/nodes_transmission_wgsl.rs | back-side and front-side viewport copies as in three (docs/nodes.md §96.3); dispersion is its own row |
| `thickness` | Present | thickness (src/nodes/tsl.rs:2923) | webgpu_loader_gltf_transmission (graded, thicknessTexture); webgpu_materials_transmission (graded, at the default 0) |  |
| `attenuationDistance` | Partial | attenuation_distance (src/nodes/tsl.rs:2926) | webgpu_materials_transmission (graded, at the default) | no graded page sets a finite attenuation distance |
| `attenuationColor` | Present | attenuation_color (src/nodes/tsl.rs:2929) | webgpu_shadowmap_opacity (graded) |  |
| `dispersion` | Absent | — | — | needs a dispersion material field and the dispersion loop of getIBLVolumeRefraction, left out of src/materials/transmission.rs:15 |
| `retroreflectivity` | Absent | — | — | needs a retroreflectivity material field and the retroreflective lobe of PhysicalLightingModel.direct() (three r187 PhysicalLightingModel.js:689) |
| `ambientOcclusion` | Present | ambient_occlusion (src/nodes/tsl.rs:2826) | indirect: used by src/materials/physical.rs |  |
| `materialAlphaTest` | Present | material_alpha_test (src/nodes/tsl.rs:2161) | tests/nodes_display_wgsl.rs (gltf_transmission_gold_leaf_alpha_test_matches_three); webgpu_loader_gltf_transmission (graded) |  |
| `materialColor` | Present | material_color (src/nodes/tsl.rs:2141) | indirect: used by src/renderer/mod.rs |  |
| `materialShininess` | Present | material_shininess (src/nodes/tsl.rs:2183) | indirect: used by src/renderer/mod.rs |  |
| `materialEmissive` | Present | material_emissive (src/nodes/tsl.rs:2203) | indirect: used by src/renderer/mod.rs |  |
| `materialOpacity` | Present | material_opacity (src/nodes/tsl.rs:2151) | indirect: used by src/renderer/mod.rs |  |
| `materialSpecular` | Present | material_specular (src/nodes/tsl.rs:2193) | indirect: used by src/renderer/mod.rs |  |
| `materialSpecularIntensity` | Present | material_specular_intensity (src/nodes/tsl.rs:1233) | indirect: used by src/renderer/mod.rs |  |
| `materialSpecularColor` | Present | material_specular_color (src/nodes/tsl.rs:1243) | indirect: used by src/renderer/mod.rs |  |
| `materialSpecularStrength` | Present | material_specular_strength (src/nodes/tsl.rs:2674) | tests/nodes_tsl_batch.rs (material_defaults_match, material_maps_match) | takes the material; no material flow applies specularMap |
| `materialReflectivity` | Present | material_reflectivity (src/nodes/tsl.rs:2244) | indirect: used by src/renderer/mod.rs |  |
| `materialRoughness` | Present | material_roughness (src/nodes/tsl.rs:1389); with its map, material_roughness_value | indirect: used by src/renderer/mod.rs; tests/nodes_display_wgsl.rs (ssr_denoise_page_floor) | the uniform alone is material_roughness; the map-resolved node three's name stands for is material_roughness_value (docs/nodes.md §89.2) |
| `materialDiffuseRoughness` | Present | material_diffuse_roughness (src/nodes/tsl.rs:1287) | indirect: used by src/renderer/mod.rs |  |
| `materialMetalness` | Present | material_metalness (src/nodes/tsl.rs:1212); with its map, material_metalness_value | indirect: used by src/renderer/mod.rs; tests/nodes_display_wgsl.rs (ssr_denoise_page_floor) | the uniform alone is material_metalness; the map-resolved node three's name stands for is material_metalness_value (docs/nodes.md §89.2) |
| `materialNormal` | Present | material_normal (src/nodes/tsl.rs:2650) | tests/nodes_tsl_batch.rs (material_defaults_match, material_normal_maps_match, material_normal_map_matches, material_normal_bump_matches, material_normal_flat_matches) | takes the material and reads its side and flatShading, not a tangent attribute; built outside the NORMAL sub-build, as in a fragmentNode (docs/nodes.md §68.4) |
| `materialClearcoat` | Present | material_clearcoat (src/nodes/tsl.rs:1310) | indirect: used by src/renderer/mod.rs |  |
| `materialClearcoatRoughness` | Present | material_clearcoat_roughness (src/nodes/tsl.rs:1320) | indirect: used by src/renderer/mod.rs |  |
| `materialClearcoatNormal` | Present | material_clearcoat_normal (src/nodes/tsl.rs:2665) | tests/nodes_tsl_batch.rs (material_defaults_match, material_normal_maps_match, material_normal_flat_matches) | takes the material and reads its side and flatShading (docs/nodes.md §68.4) |
| `materialRotation` | Present | material_rotation (src/nodes/tsl.rs:2171) | indirect: used by src/renderer/mod.rs |  |
| `materialSheen` | Present | material_sheen (src/nodes/tsl.rs:1256) | indirect: used by src/renderer/mod.rs |  |
| `materialSheenRoughness` | Present | material_sheen_roughness (src/nodes/tsl.rs:1276) | indirect: used by src/renderer/mod.rs |  |
| `materialAnisotropy` | Present | material_anisotropy (src/nodes/tsl/lighting.rs:39) | tests/nodes_tsl_batch.rs (material_anisotropy_matches, material_anisotropy_map_matches); webgpu_loader_gltf_anisotropy (graded) | takes the material; the physical setup reads its vector from it |
| `materialIridescence` | Present | material_iridescence (src/nodes/tsl.rs:1720) | webgpu_loader_gltf_iridescence (graded) | no map branch, as in three |
| `materialIridescenceIOR` | Present | material_iridescence_ior (src/nodes/tsl.rs:1730) | webgpu_loader_gltf_iridescence (graded) |  |
| `materialIridescenceThickness` | Present | material_iridescence_thickness_max / _min (src/nodes/tsl.rs:1742), mapped in src/materials/node_material.rs | webgpu_loader_gltf_iridescence (graded); tests/nodes_display_wgsl.rs (gltf_iridescence_lamp_matches_three) | the range is two f32 uniforms, as three's two `reference`s |
| `materialTransmission` | Present | material_transmission (src/nodes/tsl.rs:1330) | indirect: used by src/renderer/mod.rs |  |
| `materialThickness` | Present | material_thickness (src/nodes/tsl.rs:1340) | indirect: used by src/renderer/mod.rs |  |
| `materialIOR` | Present | material_ior (src/nodes/tsl.rs:1223) | indirect: used by src/renderer/mod.rs |  |
| `materialAttenuationDistance` | Present | material_attenuation_distance (src/nodes/tsl.rs:1350) | indirect: used by src/renderer/mod.rs |  |
| `materialAttenuationColor` | Present | material_attenuation_color (src/nodes/tsl.rs:1360) | indirect: used by src/renderer/mod.rs |  |
| `materialLineScale` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md:100), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs:23) |
| `materialLineDashSize` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md:100), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs:23) |
| `materialLineGapSize` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md:100), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs:23) |
| `materialLineWidth` | Present | material_line_width (src/nodes/tsl.rs:2343) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `materialLineDashOffset` | Absent | — | — | needs LineDashedNodeMaterial and its lineDistance attribute (docs/lines-progress.md:100), or the useDash branch of Line2 and its instanceDistanceStart / instanceDistanceEnd attributes (src/materials/line2.rs:23) |
| `materialPointSize` | Present | material_point_size (src/nodes/tsl.rs:2613) | tests/nodes_tsl_batch.rs (material_point_size_matches) | the points flow sizes by sizeNode, not this uniform |
| `materialDispersion` | Absent | — | — | needs a dispersion material field and the dispersion loop of getIBLVolumeRefraction, left out of src/materials/transmission.rs:15 |
| `materialRetroreflectivity` | Absent | — | — | needs a retroreflectivity material field and the retroreflective lobe of PhysicalLightingModel.direct() (three r187 PhysicalLightingModel.js:689) |
| `materialLightMap` | Present | material_light_map (src/nodes/tsl.rs:2683) | tests/nodes_tsl_batch.rs (material_defaults_match, material_maps_match) | takes the material; no material flow applies lightMap |
| `materialAO` | Present | material_ao (src/nodes/tsl.rs:2692) | tests/nodes_tsl_batch.rs (material_defaults_match, material_maps_match) | takes the material |
| `materialAnisotropyVector` | Present | material_anisotropy_vector (src/nodes/tsl.rs:1300) | indirect: used by src/materials/node_material.rs |  |
| `materialRefractionRatio` | Present | material_refraction_ratio (src/nodes/tsl.rs:2728) | tests/nodes_tsl_batch.rs (reflect_refract_match), tests/nodes_accessor_uniforms.rs | `MeshBasicNodeMaterial::refraction_ratio`: 0.98 for Basic, Lambert and Phong, 0 for the other constructors (docs/nodes.md §67.3) |
| `materialEnvIntensity` | Present | material_env_intensity (src/nodes/tsl.rs:2234) | indirect: used by src/renderer/programs.rs |  |
| `materialEnvRotation` | Present | material_env_rotation (src/nodes/tsl.rs:2254) | webgpu_instance_uniform (graded) |  |
| `materialReference` | Absent | — | — | comment only: src/materials/toon.rs |
| `rangeFogFactor` | Present | range_fog_factor_with_view_z (src/nodes/tsl.rs:924) | tests/nodes_custom.rs |  |
| `densityFogFactor` | Present | density_fog_factor (src/nodes/tsl.rs:943) | indirect: used by src/objects/fog.rs |  |
| `exponentialHeightFogFactor` | Present | exponential_height_fog_factor (src/nodes/tsl.rs:974) | webgpu_fog_height (graded) |  |
| `fog` | Present | fog (src/nodes/tsl.rs:1001) | tests/nodes_custom.rs, webgpu_fog_height (graded) |  |
| `lightShadowMatrix` | Present | shadow_matrix (src/nodes/tsl.rs:1419) | tests/nodes_tsl_batch.rs (light_projection_uv_matches); src/renderer/mod.rs unit tests (shadow_matrix_follows_a_light_that_casts_no_shadow, shadow_matrix_refresh_depends_on_the_shadow_being_rendered) | one node per light; refreshed for a light whose shadow is not rendered (docs/nodes.md §68.1–68.2) |
| `lightProjectionUV` | Present | light_projection_uv (src/nodes/tsl.rs:1444) | tests/nodes_tsl_batch.rs (light_projection_uv_matches) | the light by index; position explicit |
| `lightPosition` | Present | light_world_position (src/nodes/tsl.rs:1081) | webgpu_lights_phong (graded) |  |
| `lightTargetPosition` | Present | light_target_position (src/nodes/tsl.rs:1091) | indirect: used by src/nodes/tsl.rs |  |
| `lightViewPosition` | Present | light_view_position (src/nodes/tsl.rs:1059) | indirect: used by src/materials/phong.rs |  |
| `lightTargetDirection` | Present | light_target_direction (src/nodes/tsl.rs:4926) | indirect: used by src/materials/phong.rs |  |
| `lights` | Partial | lights (src/nodes/tsl/lighting.rs:503) | webgpu_lights_selective (graded) | light indices for MeshBasicNodeMaterial::lights_node (src/materials/mod.rs:310), not a LightsNode a graph can use |
| `lightingContext` | Absent | — | — | Not ported: no context node to wrap with. The port drives a LightingModel from the material flow (MeshBasicNodeMaterial::lighting_model, lighting_model::lights_node) |
| `shadowPositionWorld` | Present | shadow_position_world (src/nodes/tsl.rs:4908) | indirect: used by src/lights/point_shadow.rs |  |
| `BasicPointShadowFilter` | Present | basic_point_shadow_filter (src/lights/point_shadow.rs:88) | indirect: used by src/lights/shadow_filter.rs |  |
| `PointShadowFilter` | Present | point_shadow_filter (src/lights/point_shadow.rs:107) | indirect: used by src/lights/shadow_filter.rs |  |
| `pointShadow` | Partial | point_shadow (src/lights/point_shadow.rs:157, pub(crate)) | webgpu_shadowmap_pointlight graded via renderer | internal only |
| `directPointLight` | Present | direct_point_light (src/nodes/tsl.rs:1458) | tests/nodes_tsl_batch.rs (direct_point_light_matches) | returns the (lightDirection, lightColor) pair |
| `getDistanceAttenuation` | Present | distance_attenuation (src/materials/phong.rs:29) | indirect: used by src/materials/phong.rs |  |
| `shadow` | Absent | — | — | Not ported: needs node-owned shadow maps. Three's ShadowNode renders its own map in updateBefore; the port's are owned by the renderer per light (ShadowMap, src/materials/phong.rs:107) |
| `BasicShadowFilter` | Present | basic_shadow_filter (src/lights/shadow_filter.rs:186) | indirect: used by src/lights/mod.rs |  |
| `PCFShadowFilter` | Present | pcf_shadow_filter (src/lights/shadow_filter.rs:194) | indirect: used by src/lights/mod.rs |  |
| `VSMShadowFilter` | Present | vsm_shadow_filter (src/lights/shadow_filter.rs:227) | indirect: used by src/lights/mod.rs |  |
| `BRDF_EON` | Present | brdf_eon (src/materials/physical.rs:364) | indirect: used by src/materials/physical.rs |  |
| `EON_DirectionalAlbedo` | Present | eon_directional_albedo (src/materials/physical.rs:339) | indirect: used by src/materials/physical.rs |  |
| `BRDF_GGX` | Partial | brdf_ggx (src/materials/physical.rs:126) | webgpu_clearcoat (graded) | anisotropic branch missing; the iridescence branch is ported but no graded page reaches it (docs/nodes.md §95.2) |
| `BRDF_Lambert` | Present | brdf_lambert (src/materials/phong.rs:66) | indirect: used by src/materials/toon.rs |  |
| `BRDF_Sheen` | Present | brdf_sheen (src/materials/physical.rs:228) | indirect: used by src/materials/physical.rs |  |
| `D_GGX` | Partial | d_ggx (src/materials/physical.rs:102) | — | internal only (not public) |
| `D_GGX_Anisotropic` | Present | d_ggx_anisotropic (src/nodes/tsl/lighting.rs:69) | tests/nodes_tsl_batch.rs (anisotropic_ggx_matches) | standalone: BRDF_GGX's anisotropic branch is not wired (docs/nodes.md §26.5) |
| `DFGLUT` | Partial | dfg_lut (src/materials/dfg_lut.rs:47) | — | internal only (not public) |
| `EnvironmentBRDF` | Partial | Physical::environment_brdf (src/materials/physical.rs:569) | — | internal only (not public) |
| `F_Schlick` | Present | f_schlick (src/materials/phong.rs:72) | indirect: used by src/materials/physical.rs |  |
| `Schlick_to_F0` | Present | schlick_to_f0 (src/nodes/tsl/lighting.rs:188) | tests/nodes_tsl_batch.rs (schlick_to_f0_matches) | PhysicalLightingModel.start()'s iridescence block calls it; webgpu_loader_gltf_iridescence (graded) |
| `V_GGX_SmithCorrelated` | Partial | v_ggx_smith_correlated (src/materials/physical.rs:63) | — | internal only (not public) |
| `V_GGX_SmithCorrelated_Anisotropic` | Present | v_ggx_smith_correlated_anisotropic (src/nodes/tsl/lighting.rs:123) | tests/nodes_tsl_batch.rs (anisotropic_ggx_matches) | standalone: BRDF_GGX's anisotropic branch is not wired (docs/nodes.md §26.5) |
| `LTC_Evaluate` | Present | ltc_evaluate (src/nodes/tsl/lighting.rs:379) | tests/nodes_tsl_batch.rs (ltc_matches) | standalone: no RectAreaLight (docs/nodes.md:3747) |
| `LTC_Evaluate_Volume` | Present | ltc_evaluate_volume (src/nodes/tsl/lighting.rs:442) | tests/nodes_tsl_batch.rs (ltc_matches) | standalone: no RectAreaLight (docs/nodes.md:3747) |
| `LTC_Uv` | Present | ltc_uv (src/nodes/tsl/lighting.rs:221) | tests/nodes_tsl_batch.rs (ltc_matches) | standalone: no RectAreaLight (docs/nodes.md:3747) |
| `getGeometryRoughness` | Present | geometry_roughness (src/materials/physical.rs:35) | indirect: used by src/materials/physical.rs |  |
| `getParallaxCorrectNormal` | Present | get_parallax_correct_normal (src/nodes/tsl.rs:1008) | tests/nodes_tsl_batch.rs (parallax_correct_normal_matches) |  |
| `getRoughness` | Present | get_roughness (src/materials/physical.rs:51) | indirect: used by src/materials/node_material.rs |  |
| `getShIrradianceAt` | Present | get_sh_irradiance_at (src/nodes/tsl.rs:4280) | webgpu_lightprobe (graded); tests/nodes_light_probe.rs |  |

### accessors

79 of 94 applicable present (8 Partial, 7 Absent, 1 N.A.).

Missing (Absent): `bufferAttribute`, `dynamicBufferAttribute`, `instancedDynamicBufferAttribute`, `buffer`, `cameraIndex`, `rendererReference`, `reference`.

Partial: `tangentViewFrame`, `bitangentViewFrame`, `builtin`, `cameraViewport`, `instance`, `instancedMesh`, `batchIndirectIndex`, `referenceBuffer`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `bufferAttribute` | Absent | — | — | comment only: src/core/buffer_geometry.rs |
| `dynamicBufferAttribute` | Absent | — | — |  |
| `instancedBufferAttribute` | Present | instanced_buffer_attribute (src/nodes/tsl.rs:4395) | indirect: used by src/nodes/lines.rs |  |
| `instancedDynamicBufferAttribute` | Absent | — | — |  |
| `TBNViewMatrix` | Present | tbn_view_matrix (src/nodes/tsl.rs:1427) | indirect: used by src/materials/node_material.rs |  |
| `parallaxDirection` | Present | parallax_direction (src/nodes/tsl.rs:3555) | tests/nodes_tsl_batch.rs (parallax_matches) |  |
| `parallaxUV` | Present | parallax_uv (src/nodes/tsl.rs:3565) | tests/nodes_tsl_batch.rs (parallax_matches) | returns a vec3, as three's does |
| `bentNormalView` | Present | bent_normal_view (src/nodes/tsl.rs:2990) | indirect: used by src/materials/environment.rs |  |
| `uniformArray` | Present | uniform_array_f32 (src/nodes/tsl.rs:4036) | indirect: used by src/nodes/display/fxaa.rs |  |
| `bitangentGeometry` | Present | bitangent_geometry (src/nodes/tsl.rs:3500) | tests/nodes_tsl_batch.rs (bitangent_geometry_matches) | three `.once( [ 'NORMAL' ] )`s `getBitangent`, so every bitangent in one shader shares the first one built; the port builds each from its own normal and tangent |
| `bitangentLocal` | Present | bitangent_local (src/nodes/tsl.rs:3518) | tests/nodes_tsl_batch.rs (bitangent_local_matches) | see bitangentGeometry |
| `bitangentView` | Present | bitangent_view (src/nodes/tsl.rs:3424) | indirect: used by src/nodes/tsl.rs |  |
| `bitangentWorld` | Present | bitangent_world (src/nodes/tsl.rs:3536) | tests/nodes_tsl_batch.rs (bitangent_world_matches) | see bitangentGeometry |
| `clipping` | Present | clipping (src/nodes/clipping.rs:175, pub(crate)) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | built by NodeMaterial.setupClipping() from a `ClippingGroup`, as in three; not public |
| `clippingAlpha` | Present | clipping_alpha (src/nodes/clipping.rs:216, pub(crate)) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | built by NodeMaterial.setupClipping() from a `ClippingGroup`, as in three; not public |
| `hardwareClipping` | Present | hardware_clipping (src/nodes/clipping.rs:262, pub(crate)) | tests/nodes_clipping_wgsl.rs; webgpu_clipping (graded) | built by NodeMaterial.setupHardwareClipping() from a `ClippingGroup`, as in three; not public |
| `tangentViewFrame` | Partial | inline in tangent_attribute_frame (src/nodes/tsl.rs:2983, internal) | — | internal only |
| `bitangentViewFrame` | Partial | inline in tangent_attribute_frame (src/nodes/tsl.rs:2983, internal) | — | internal only |
| `buffer` | Absent | — | — |  |
| `builtin` | Partial | Builtin enum (src/nodes/node.rs) | — | closed enum; no arbitrary builtin(name) |
| `cameraIndex` | Absent | — | — | UniformGroup::CameraIndex only (internal) |
| `cameraNear` | Present | camera_near (src/nodes/tsl.rs:2453) | tests/nodes_tsl_batch.rs (camera_near_far_and_normal_matrix_match) |  |
| `cameraFar` | Present | camera_far (src/nodes/tsl.rs:2463) | tests/nodes_tsl_batch.rs (camera_near_far_and_normal_matrix_match) |  |
| `cameraProjectionMatrix` | Present | camera_projection_matrix (src/nodes/tsl.rs:2079) | webgpu_materials (graded) |  |
| `cameraProjectionMatrixInverse` | Present | camera_projection_matrix_inverse (src/nodes/tsl.rs:2320) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `cameraViewMatrix` | Present | camera_view_matrix (src/nodes/tsl.rs:2089) | webgpu_tsl_raging_sea (graded) |  |
| `cameraWorldMatrix` | Present | camera_world_matrix (src/nodes/tsl.rs:2099) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `cameraNormalMatrix` | Present | camera_normal_matrix (src/nodes/tsl.rs:2480) | tests/nodes_tsl_batch.rs (camera_near_far_and_normal_matrix_match) | identity, as WebGPURenderer writes it; no ArrayCamera element |
| `cameraPosition` | Present | camera_position (src/nodes/tsl.rs:2109) | webgpu_tsl_earth (graded) |  |
| `cameraViewport` | Partial | camera_viewport (src/materials/transmission.rs:164, internal) | — | internal only |
| `vertexColor` | Present | vertex_color (src/nodes/tsl.rs:2020) | webgpu_loader_gltf_transmission (graded, COLOR_0 vec4) |  |
| `instanceColor` | Present | instance_color (src/nodes/tsl.rs:4133) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `instance` | Partial | renderer builds instancing (src/renderer/mod.rs) | — | internal only; no public instance() node |
| `instancedMesh` | Partial | renderer builds instancing (src/renderer/mod.rs) | — | internal only; graded via webgpu_instance_uniform |
| `batchColor` | Present | batch_color (src/nodes/batch.rs:36) | indirect: used by src/materials/node_material.rs |  |
| `batchIndirectIndex` | Partial | batch_indirect_index (src/nodes/batch.rs:42, internal) | — | internal only |
| `batch` | Present | batch (src/nodes/batch.rs:63) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `rendererReference` | Absent | — | — |  |
| `morphReference` | Present | morph_reference (src/nodes/morph.rs:162) | indirect: used by src/materials/node_material.rs |  |
| `modelDirection` | Present | model_direction (src/nodes/tsl.rs:2630) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelWorldMatrix` | Present | model_world_matrix (src/nodes/tsl.rs:2121) | tests/nodes_tsl_batch.rs |  |
| `modelPosition` | Present | model_position (src/nodes/tsl.rs:2636) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelScale` | Present | model_scale (src/nodes/tsl.rs:2642) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelViewPosition` | Present | model_view_position (src/nodes/tsl.rs:2648) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelRadius` | Present | model_radius (src/nodes/tsl.rs:2654) | tests/nodes_tsl_batch.rs (model_scopes_match) |  |
| `modelNormalMatrix` | Present | model_normal_matrix (src/nodes/tsl.rs:2131) | webgpu_tsl_raging_sea (graded) |  |
| `modelWorldMatrixInverse` | Present | model_world_matrix_inverse (src/nodes/tsl.rs:2332) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `modelViewMatrix` | Present | model_view_matrix (src/nodes/tsl.rs:2380) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `mediumpModelViewMatrix` | Present | mediump_model_view_matrix (src/nodes/tsl.rs:2573) | tests/nodes_tsl_batch.rs (model_view_precision_matches) | a fresh product per call (the port counts uses across both stages) |
| `highpModelViewMatrix` | Present | highp_model_view_matrix (src/nodes/tsl.rs:2585) | tests/nodes_tsl_batch.rs (model_view_precision_matches) | no ArrayCamera element |
| `highpModelNormalViewMatrix` | Present | highp_model_normal_view_matrix (src/nodes/tsl.rs:2601) | tests/nodes_tsl_batch.rs (model_view_precision_matches) | no ArrayCamera element |
| `modelViewProjection` | Present | model_view_projection (src/nodes/tsl.rs:2729) | indirect: used by src/materials/node_material.rs |  |
| `normalGeometry` | Present | normal_geometry (src/nodes/tsl.rs:1971) | indirect: used by src/nodes/tsl.rs |  |
| `normalLocal` | Present | normal_local (src/nodes/tsl.rs:2375) | webgpu_materials (graded) |  |
| `normalFlat` | Present | normal_flat (src/nodes/tsl.rs:3177) | indirect: used by src/nodes/tsl.rs |  |
| `normalViewGeometry` | Present | normal_view_geometry (src/nodes/tsl.rs:2465) | indirect: used by src/materials/physical.rs |  |
| `normalWorldGeometry` | Present | normal_world_geometry (src/nodes/tsl.rs:2713) | webgpu_pmrem_cubemap (graded) |  |
| `normalView` | Present | normal_view (src/nodes/tsl.rs:2532) | webgpu_deferred (graded) |  |
| `normalWorld` | Present | normal_world (src/nodes/tsl.rs:2698) | tests/renderer_textures.rs, webgpu_instance_mesh (graded) |  |
| `clearcoatNormalView` | Present | clearcoat_normal_view (src/nodes/tsl.rs:2968) | indirect: used by src/materials/environment.rs |  |
| `transformNormal` | Present | transform_normal (src/nodes/tsl/wrappers.rs:478) | tests/nodes_tsl_batch.rs (transform_normal_matches) | also `NodeRef::transform_normal` |
| `transformNormalToView` | Present | transform_normal_to_view (src/nodes/tsl/wrappers.rs:496) | tests/nodes_tsl_batch.rs (transform_normal_to_view_matches; webgpu_tsl_raging_sea (graded)) | reads `modelNormalViewMatrix` from the context at construction |
| `objectDirection` | Present | object_direction (src/nodes/tsl.rs:4950) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef`; refreshes the world matrix and negates for a camera, as getWorldDirection() |
| `objectWorldMatrix` | Present | object_world_matrix (src/nodes/tsl.rs:3789) | webgpu_skinning_points (graded) |  |
| `objectPosition` | Present | object_position (src/nodes/tsl.rs:4967) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef` |
| `objectScale` | Present | object_scale (src/nodes/tsl.rs:4976) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef` |
| `objectViewPosition` | Present | object_view_position (src/nodes/tsl.rs:4985) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef` |
| `objectRadius` | Present | object_radius (src/nodes/tsl.rs:4996) | tests/nodes_tsl_batch.rs (object_scopes_match) | takes `&ObjectRef`; the drawn object's geometry, the target's matrixWorld, as three |
| `pointUV` | N.A. | — | — | GLSL-only; PointUVNode.js |
| `clipSpace` | Present | clip_space (src/nodes/tsl.rs:3056) | tests/nodes_tsl_batch.rs (clip_space_matches) | fragment stage only; reads the `clipSpace` build-context key (docs/nodes.md §67) |
| `positionGeometry` | Present | position_geometry (src/nodes/tsl.rs:1966) | webgpu_deferred (graded) |  |
| `positionLocal` | Present | position_local (src/nodes/tsl.rs:2366) | tests/nodes_mx_library.rs, webgpu_layers (graded) |  |
| `positionPrevious` | Present | position_previous (src/nodes/tsl.rs:2933) | webgpu_postprocessing_motion_blur (graded); tests/velocity_frames.rs | skinning reassigns it under last frame's bones when the MRT has a velocity output |
| `positionWorld` | Present | position_world (src/nodes/tsl.rs:2396) | webgpu_materials (graded) |  |
| `positionWorldDirection` | Present | position_world_direction (src/nodes/tsl.rs:2407) | webgpu_equirectangular (graded) |  |
| `positionView` | Present | position_view (src/nodes/tsl.rs:2390) | webgpu_deferred (graded) |  |
| `positionViewDirection` | Present | position_view_direction (src/nodes/tsl.rs:3255) | webgpu_deferred (graded); webgpu_postprocessing_pixel (orthographic, ungraded) |  |
| `reference` | Absent | — | — | uniform_object / uniform_settable / user_data cover the use; shadow_normal_bias hit is a false positive |
| `referenceBuffer` | Partial | bone_matrices (src/nodes/skinning.rs:33, internal) | — | internal only; skinning |
| `reflectView` | Present | reflect_view (src/nodes/tsl.rs:3606) | tests/nodes_tsl_batch.rs (reflect_refract_match) |  |
| `refractView` | Present | refract_view (src/nodes/tsl.rs:3617) | tests/nodes_tsl_batch.rs (reflect_refract_match) |  |
| `reflectVector` | Present | reflect_vector (src/nodes/tsl.rs:3632) | webgpu_instance_uniform (graded) |  |
| `refractVector` | Present | refract_vector (src/nodes/tsl.rs:3645) | tests/nodes_tsl_batch.rs (reflect_refract_match) |  |
| `skinning` | Present | skinning (src/nodes/skinning.rs:50) | webgpu_skinning_points (graded) |  |
| `computeSkinning` | Present | compute_skinning (src/nodes/skinning.rs:156) | webgpu_skinning_points (graded) |  |
| `backgroundBlurriness` | Present | background_blurriness (src/nodes/tsl.rs:2274) | webgpu_loader_gltf_anisotropy (graded) |  |
| `backgroundIntensity` | Present | background_intensity (src/nodes/tsl.rs:2284) | indirect: used by src/renderer/programs.rs |  |
| `backgroundRotation` | Present | background_rotation (src/nodes/tsl.rs:2264) | indirect: used by src/renderer/programs.rs |  |
| `tangentGeometry` | Present | tangent_geometry (src/nodes/tsl.rs:3431) | tests/nodes_tsl_batch.rs (bitangent_geometry_matches) |  |
| `tangentLocal` | Present | tangent_local (src/nodes/tsl.rs:3436) | tests/nodes_tsl_batch.rs (bitangent_local_matches) |  |
| `tangentView` | Present | tangent_view (src/nodes/tsl.rs:3419) | indirect: used by src/nodes/tsl.rs |  |
| `tangentWorld` | Present | tangent_world (src/nodes/tsl.rs:3464) | tests/nodes_tsl_batch.rs (tangent_world_matches, bitangent_world_matches) |  |
| `uv` | Present | uv (src/nodes/tsl.rs) | tests/nodes_custom.rs, webgpu_tsl_earth (graded) |  |
| `userData` | Present | user_data (src/nodes/tsl.rs:419) | webgpu_sprites (graded) |  |
| `velocity` | Present | velocity (src/nodes/velocity.rs:64) | webgpu_postprocessing_motion_blur (graded); tests/velocity_frames.rs | issue 163 closed |

### display/postprocessing

62 of 75 applicable present (7 Partial, 6 Absent, 0 N.A.).

Missing (Absent): `getScreenPositionFromClip`, `workingToColorSpace`, `convertColorSpace`, `viewportMipTexture`, `viewportOpaqueMipTexture`, `depth`.

Partial: `colorSpaceToWorking`, `negateOnBackSide`, `viewportTexture`, `viewportDepthTexture`, `linearDepth`, `viewportLinearDepth`, `passTexture`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `outputStruct` | Present | output_struct (src/nodes/tsl.rs:558) | tests/nodes_display_wgsl.rs (`dof_coc_matches_three`) |  |
| `getTextureIndex` | Present | get_texture_index (src/nodes/mrt.rs:209) | tests/nodes_tsl_batch.rs (get_texture_index_finds_attachments) | CPU helper over attachment names; Option for -1 |
| `mrt` | Present | mrt (src/nodes/mrt.rs:79) | tests/renderer_mrt.rs, webgpu_deferred (graded) |  |
| `viewportSafeUV` | Present | viewport_safe_uv (src/nodes/display/viewport_texture.rs:200) | webgpu_backdrop (graded); tests/nodes_water_wgsl.rs (Water2Mesh) |  |
| `reflector` | Present | reflector (src/nodes/reflector_node.rs:233) | webgpu_mirror, webgpu_ocean (graded); tests/nodes_water_wgsl.rs (Water2Mesh) |  |
| `rtt` | Present | rtt (src/nodes/display/rtt.rs:73) | webgpu_postprocessing_anamorphic (graded) |  |
| `convertToTexture` | Present | convert_to_texture (src/nodes/display/rtt.rs:91) | webgpu_postprocessing_ca (graded) | a SampleNode is not passed through; see the `SampleNode` row |
| `getViewPosition` | Present | get_view_position (src/nodes/tsl.rs:900) | indirect: used by src/nodes/display/traa.rs (tests/nodes_display_wgsl.rs traa gates) |  |
| `getScreenPosition` | Present | get_screen_position (src/nodes/tsl.rs:933) | tests/nodes_tsl_batch.rs (screen_position_matches) |  |
| `getScreenPositionFromClip` | Absent | — | — |  |
| `getNormalFromDepth` | Present | get_normal_from_depth (src/nodes/tsl.rs:951) | tests/nodes_tsl_batch.rs (normal_from_depth_matches) | takes the DepthTexture |
| `interleavedGradientNoise` | Present | interleaved_gradient_noise (src/nodes/tsl.rs:4945) | indirect: used by src/nodes/display/radial_blur.rs |  |
| `vogelDiskSample` | Present | vogel_disk_sample (src/nodes/tsl.rs:4966) | indirect: used by src/lights/point_shadow.rs |  |
| `workingToColorSpace` | Absent | — | — | CPU-side ColorManagement only; comment only: src/math/color_management.rs |
| `colorSpaceToWorking` | Partial | srgb_to_working (src/nodes/tsl.rs:4654) | — | sRGB source only; no test calls it |
| `convertColorSpace` | Absent | — | — | CPU-side ColorManagement only |
| `toneMapping` | Present | tone_mapping_node (src/materials/node_material.rs:1058) | tests/nodes_custom.rs, webgpu_custom_fog_background (graded) |  |
| `toneMappingExposure` | Present | tone_mapping_exposure (src/nodes/tsl.rs:1409) | webgpu_clearcoat (graded) |  |
| `renderOutput` | Present | render_output (src/materials/node_material.rs:1040) | tests/nodes_custom.rs, webgpu_mrt (graded) |  |
| `blendBurn` | Present | blend_burn (src/nodes/tsl.rs:5963) | tests/nodes_tsl_batch.rs (blend_modes_match) |  |
| `blendDodge` | Present | blend_dodge (src/nodes/tsl.rs:5988) | tests/nodes_tsl_batch.rs (blend_modes_match) |  |
| `blendScreen` | Present | blend_screen (src/nodes/tsl.rs:6008) | tests/nodes_tsl_batch.rs (blend_modes_match) |  |
| `blendOverlay` | Present | blend_overlay (src/nodes/tsl.rs:4866) | webgpu_backdrop (graded) |  |
| `blendColor` | Present | blend_color (src/nodes/tsl.rs:6029) | tests/nodes_tsl_batch.rs (blend_modes_match) |  |
| `bumpMap` | Present | bump_map_with (src/nodes/tsl.rs:3329) | webgpu_tsl_earth (graded) |  |
| `grayscale` | Present | grayscale (src/nodes/tsl.rs:4851) | webgpu_backdrop, webgpu_tsl_vfx_flames (graded) |  |
| `saturation` | Present | saturation (src/nodes/tsl.rs:4529) | webgpu_postprocessing_difference (graded); tests/nodes_display_wgsl.rs (ssr_denoise_page_grading) | its two `color.rgb` reads share one swizzle, as three's swizzle cache does (docs/nodes.md §89.2) |
| `vibrance` | Present | vibrance (src/nodes/tsl.rs:6058) | tests/nodes_tsl_batch.rs (vibrance_matches) |  |
| `hue` | Present | hue (src/nodes/tsl.rs:4545) | webgpu_postprocessing_bloom_selective (graded) |  |
| `luminance` | Present | luminance (src/nodes/tsl.rs:4523) | tests/nodes_dot_widening.rs, webgpu_postprocessing_difference (graded) |  |
| `cdl` | Present | cdl (src/nodes/tsl.rs:6074) | tests/nodes_tsl_batch.rs (cdl_matches) | every argument explicit; three's defaults are slope/power 1, offset 0, saturation 1, Rec. 709 luminance |
| `posterize` | Present | posterize (src/nodes/tsl.rs:4858) | webgpu_backdrop (graded) |  |
| `frontFacing` | Present | front_facing (src/nodes/tsl.rs:2062) | webgpu_tsl_angular_slicing (graded) |  |
| `faceDirection` | Present | face_direction (src/nodes/tsl.rs:2067) | indirect: used by src/nodes/tsl.rs |  |
| `negateOnBackSide` | Partial | negate_on_back_side (src/nodes/tsl.rs:215, internal) | — | internal only |
| `directionToFaceDirection` | Present | direction_to_face_direction (src/nodes/tsl.rs:231) | tests/nodes_tsl_batch.rs (direction_to_face_direction_matches, direction_to_face_direction_single_sided_matches) | takes the material side, which three reads from the builder (docs/nodes.md §68.3) |
| `normalMap` | Present | normal_map_scaled (src/nodes/tsl.rs:1470) | indirect: used by src/materials/node_material.rs |  |
| `premultiplyAlpha` | Present | premultiply_alpha (src/nodes/tsl.rs:4689) | indirect: used by src/nodes/display/gaussian_blur.rs |  |
| `unpremultiplyAlpha` | Present | unpremultiply_alpha (src/nodes/tsl.rs:4703) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `screenDPR` | Present | screen_dpr (src/nodes/tsl.rs:2315) | examples/dump_wgsl.rs (manual WGSL diff) |  |
| `screenUV` | Present | screen_uv (src/nodes/tsl.rs:2354) | webgpu_layers (graded) |  |
| `screenSize` | Present | screen_size (src/nodes/tsl.rs:2919), the viewport_size uniform | tests/nodes_tsl_batch.rs (viewport_coords_match); tests/nodes_display_wgsl.rs (webgpu_postprocessing_retro m10: bayerDither, scanlines) | the same node as viewportSize; they differ only under a viewport smaller than the target |
| `screenCoordinate` | Present | frag_coord (src/nodes/tsl.rs:2073) | webgpu_tsl_halftone (graded) |  |
| `viewport` | Present | viewport (src/nodes/tsl.rs:2309) | tests/renderer_half_float_target.rs, webgpu_postprocessing_anamorphic (graded) |  |
| `viewportSize` | Present | viewport_size (src/nodes/tsl.rs:2299) | webgpu_tsl_halftone (graded) |  |
| `viewportCoordinate` | Present | viewport_coordinate (src/nodes/tsl.rs:2821) | tests/nodes_tsl_batch.rs (viewport_coords_match) |  |
| `viewportUV` | Present | viewport_uv (src/nodes/tsl.rs:2829) | tests/nodes_tsl_batch.rs (viewport_coords_match) |  |
| `viewportTexture` | Partial | viewport_texture (src/nodes/display/viewport_texture.rs:153) | — | defined; no gate or graded example reads the per-draw copy yet |
| `viewportMipTexture` | Absent | — | — | issue 169 |
| `viewportOpaqueMipTexture` | Absent | — | — | issue 169; transmission uses two internal renderer textures, the opaque frame and a back-side copy, each copied at its first read (docs/nodes.md §96.3); comment only: src/materials/node_material.rs |
| `viewportSharedTexture` | Present | viewport_shared_texture (src/nodes/display/viewport_texture.rs:132) | webgpu_backdrop (graded); tests/nodes_display_wgsl.rs refraction_backdrop_matches_three; tests/nodes_water_wgsl.rs (Water2Mesh) | issue 169 closed |
| `viewportDepthTexture` | Partial | viewport_depth_texture (src/nodes/display/viewport_texture.rs:173) | — | defined; no gate or graded example reads it yet |
| `viewZToOrthographicDepth` | Present | view_z_to_orthographic_depth (src/nodes/tsl.rs:1057) | tests/nodes_tsl_batch.rs (depth_pass_matches) | through PassNode::linear_depth_node |
| `viewZToReversedOrthographicDepth` | Present | view_z_to_reversed_orthographic_depth (src/nodes/tsl.rs:1069) | tests/nodes_tsl_batch.rs (depth_conversions_match) |  |
| `orthographicDepthToViewZ` | Present | orthographic_depth_to_view_z (src/nodes/tsl.rs:1080) | tests/nodes_tsl_batch.rs (depth_conversions_match) |  |
| `viewZToPerspectiveDepth` | Present | view_z_to_perspective_depth (src/nodes/tsl.rs:885) | indirect: used by src/nodes/display/traa.rs (tests/nodes_display_wgsl.rs traa gates) |  |
| `viewZToReversedPerspectiveDepth` | Present | view_z_to_reversed_perspective_depth (src/nodes/tsl.rs:1092) | tests/nodes_tsl_batch.rs (depth_conversions_match) |  |
| `perspectiveDepthToViewZ` | Present | perspective_depth_to_view_z (src/nodes/tsl.rs:845) | indirect: used by src/renderer/pass.rs |  |
| `viewZToLogarithmicDepth` | Present | view_z_to_logarithmic_depth (src/nodes/tsl.rs:1106) | tests/nodes_tsl_batch.rs (logarithmic_depth_matches) |  |
| `logarithmicDepthToViewZ` | Present | logarithmic_depth_to_view_z (src/nodes/tsl.rs:1120) | tests/nodes_tsl_batch.rs (logarithmic_depth_matches) |  |
| `depth` | Absent | — | — | comment only: src/error.rs |
| `linearDepth` | Partial | linear_depth, linear_depth_of (src/nodes/tsl.rs:928,941) | — | defined; no gate or graded example renders it yet |
| `viewportLinearDepth` | Partial | viewport_linear_depth (src/nodes/display/viewport_texture.rs:193) | — | defined; no gate or graded example renders it yet |
| `toonOutlinePass` | Present | toon_outline_pass (src/nodes/display/toon_outline_pass.rs:40) | webgpu_materials_toon (graded) |  |
| `pass` | Present | pass (src/renderer/pass.rs:117) | tests/nodes_custom.rs, webgpu_custom_fog_background (graded) |  |
| `passTexture` | Partial | PassNode::texture_node (src/renderer/pass.rs:355) | webgpu_mrt (graded) | method form; no free passTexture(pass, texture) |
| `depthPass` | Present | depth_pass (src/renderer/pass.rs:133), PassNode::linear_depth_node | tests/nodes_tsl_batch.rs (depth_pass_matches) | no options argument (docs/nodes.md §68.5) |
| `sRGBTransferEOTF` | Present | srgb_transfer_eotf (src/nodes/tsl.rs:4627) | indirect: used by src/nodes/tsl.rs |  |
| `sRGBTransferOETF` | Present | srgb_transfer_oetf (src/nodes/tsl.rs:4578) | indirect: used by src/materials/node_material.rs |  |
| `linearToneMapping` | Present | linear_tone_mapping (src/nodes/tsl.rs:4605) | indirect: used by src/materials/node_material.rs |  |
| `reinhardToneMapping` | Present | reinhard_tone_mapping (src/nodes/tsl.rs:4665) | indirect: used by src/materials/node_material.rs |  |
| `cineonToneMapping` | Present | cineon_tone_mapping (src/nodes/tsl.rs:6165) | tests/nodes_tsl_batch.rs (cineon_tone_mapping_matches) |  |
| `acesFilmicToneMapping` | Present | aces_filmic_tone_mapping (src/nodes/tsl.rs:5001) | indirect: used by src/materials/node_material.rs |  |
| `agxToneMapping` | Present | agx_tone_mapping (src/nodes/tsl.rs:5053) | indirect: used by src/materials/node_material.rs |  |
| `neutralToneMapping` | Present | neutral_tone_mapping (src/nodes/tsl.rs:5160) | indirect: used by src/materials/node_material.rs |  |

### compute/storage

46 of 53 applicable present (7 Partial, 0 Absent, 0 N.A.).

Partial: `globalId`, `localId`, `storageBarrier`, `subgroupElect`, `subgroupBroadcast`, `subgroupShuffle`, `quadBroadcast`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `storageElement` | Present | storage_element (src/nodes/tsl.rs:4851) | tests/nodes_tsl_batch.rs | `StorageArray::element` |
| `computeKernel` | Present | ComputeFlow::workgroup_size (src/nodes/builder.rs:239) | tests/nodes_compute_indirect_wgsl.rs | field on ComputeFlow |
| `compute` | Present | ComputeFlow (src/nodes/builder.rs:239), Renderer::compute (src/renderer/mod.rs:3670) | webgpu_compute_texture (graded) | struct, not .compute(count) |
| `attributeArray` | Present | attribute_array (src/nodes/tsl.rs:4840) | tests/nodes_tsl_batch.rs | `toAttribute()` steps per vertex; its `@location` is first-use order (docs/nodes.md §8, §84.7) |
| `instancedArray` | Present | instanced_array (src/nodes/tsl.rs:3633) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_points (graded) |  |
| `storage` | Present | storage_struct (src/nodes/tsl.rs:3874) | webgpu_struct_drawindirect (graded) |  |
| `storageTexture3D` | Present | storage_texture_3d (src/nodes/tsl.rs:4137) | tests/nodes_tsl_batch.rs | one-argument form, as `storageTexture`; coordinate and value go to `textureStore` |
| `storageTexture` | Present | storage_texture (src/nodes/tsl.rs:3169) | webgpu_compute_texture (graded) |  |
| `textureStore` | Present | texture_store (src/nodes/tsl.rs:3224) | tests/nodes_texture_wgsl.rs, webgpu_compute_texture (graded) |  |
| `numWorkgroups` | Present | num_workgroups (src/nodes/tsl.rs:2057) | indirect: used by src/nodes/builder.rs |  |
| `workgroupId` | Present | workgroup_id (src/nodes/tsl.rs:2042) | tests/nodes_compute_indirect_wgsl.rs |  |
| `globalId` | Partial | global_id (src/nodes/tsl.rs:2052) | — | no test or example calls it |
| `localId` | Partial | local_id (src/nodes/tsl.rs:2047) | — | no test or example calls it |
| `subgroupSize` | Present | subgroup_size (src/nodes/tsl.rs:2439) | tests/nodes_tsl_batch.rs, tests/renderer_compute_subgroups.rs | declared only in a kernel that uses subgroups (docs/nodes.md §8, §84.2) |
| `workgroupBarrier` | Present | workgroup_barrier (src/nodes/tsl.rs:3997) | tests/nodes_compute_indirect_wgsl.rs |  |
| `storageBarrier` | Partial | storage_barrier (src/nodes/tsl.rs:4002) | — | no test or example calls it |
| `textureBarrier` | Present | texture_barrier (src/nodes/tsl.rs:5335) | tests/nodes_tsl_batch.rs |  |
| `workgroupArray` | Present | workgroup_array (src/nodes/tsl.rs:3967) | tests/nodes_compute_indirect_wgsl.rs |  |
| `atomicFunc` | Present | atomic_func (src/nodes/tsl.rs:5242) | tests/nodes_tsl_batch.rs |  |
| `atomicLoad` | Present | atomic_load (src/nodes/tsl.rs:3958) | tests/nodes_compute_indirect_wgsl.rs |  |
| `atomicStore` | Present | atomic_store (src/nodes/tsl.rs:3938) | webgpu_struct_drawindirect (graded) |  |
| `atomicAdd` | Present | atomic_add (src/nodes/tsl.rs:3938) | tests/nodes_compute_indirect_wgsl.rs |  |
| `atomicSub` | Present | atomic_sub (src/nodes/tsl.rs:3938) | indirect: used by src/nodes/tsl.rs |  |
| `atomicMax` | Present | atomic_max (src/nodes/tsl.rs:3938) | tests/renderer_compute_indirect.rs |  |
| `atomicMin` | Present | atomic_min (src/nodes/tsl.rs:3938) | indirect: used by src/nodes/tsl.rs |  |
| `atomicAnd` | Present | atomic_and (src/nodes/tsl.rs:3938) | indirect: used by src/nodes/tsl.rs |  |
| `atomicOr` | Present | atomic_or (src/nodes/tsl.rs:3938) | indirect: used by src/nodes/tsl.rs |  |
| `atomicXor` | Present | atomic_xor (src/nodes/tsl.rs:3938) | indirect: used by src/nodes/tsl.rs |  |
| `subgroupElect` | Partial | subgroup_elect (src/nodes/tsl/gpgpu.rs:34) | tests/nodes_tsl_batch.rs | WGSL matches three's, but naga 30 has no lowering for it (only a keyword, naga-30.0.1/src/keywords/wgsl.rs:430), so it cannot run natively |
| `subgroupBallot` | Present | subgroup_ballot (src/nodes/tsl/gpgpu.rs:40) | tests/nodes_tsl_batch.rs | needs wgpu `SUBGROUP` (requested when the adapter has it; without it the kernel is skipped with three's message, and the web build never has it); docs/nodes.md §84 |
| `subgroupAdd` | Present | subgroup_add (src/nodes/tsl/gpgpu.rs:58) | tests/nodes_tsl_batch.rs, tests/renderer_compute_subgroups.rs | needs wgpu `SUBGROUP` (requested when the adapter has it; without it the kernel is skipped with three's message, and the web build never has it); docs/nodes.md §84 |
| `subgroupInclusiveAdd` | Present | subgroup_inclusive_add (src/nodes/tsl/gpgpu.rs:61) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupExclusiveAdd` | Present | subgroup_exclusive_add (src/nodes/tsl/gpgpu.rs:64) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupMul` | Present | subgroup_mul (src/nodes/tsl/gpgpu.rs:66) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupInclusiveMul` | Present | subgroup_inclusive_mul (src/nodes/tsl/gpgpu.rs:68) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupExclusiveMul` | Present | subgroup_exclusive_mul (src/nodes/tsl/gpgpu.rs:70) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupAnd` | Present | subgroup_and (src/nodes/tsl/gpgpu.rs:72) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupOr` | Present | subgroup_or (src/nodes/tsl/gpgpu.rs:74) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupXor` | Present | subgroup_xor (src/nodes/tsl/gpgpu.rs:76) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupMin` | Present | subgroup_min (src/nodes/tsl/gpgpu.rs:78) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupMax` | Present | subgroup_max (src/nodes/tsl/gpgpu.rs:80) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupAll` | Present | subgroup_all (src/nodes/tsl/gpgpu.rs:82) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupAny` | Present | subgroup_any (src/nodes/tsl/gpgpu.rs:84) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupBroadcastFirst` | Present | subgroup_broadcast_first (src/nodes/tsl/gpgpu.rs:86) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `quadSwapX` | Present | quad_swap_x (src/nodes/tsl/gpgpu.rs:89) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `quadSwapY` | Present | quad_swap_y (src/nodes/tsl/gpgpu.rs:91) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `quadSwapDiagonal` | Present | quad_swap_diagonal (src/nodes/tsl/gpgpu.rs:94) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupBroadcast` | Partial | subgroup_broadcast (src/nodes/tsl/gpgpu.rs:119) | tests/nodes_tsl_batch.rs | WGSL matches three's; naga 30 takes only a `u32` id (naga-30.0.1/src/valid/function.rs:718), so natively any scalar value with a `u32` id runs, at the cost of converting the value to `u32` (the id's type wins `getInputType()`'s tie); a vector value fails, and three's `int` ids do not run |
| `subgroupShuffle` | Partial | subgroup_shuffle (src/nodes/tsl/gpgpu.rs:124) | tests/nodes_tsl_batch.rs | as `subgroupBroadcast`: three's `int` ids fail naga 30's `u32`-only gather index |
| `subgroupShuffleXor` | Present | subgroup_shuffle_xor (src/nodes/tsl/gpgpu.rs:127) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupShuffleUp` | Present | subgroup_shuffle_up (src/nodes/tsl/gpgpu.rs:130) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `subgroupShuffleDown` | Present | subgroup_shuffle_down (src/nodes/tsl/gpgpu.rs:133) | tests/nodes_tsl_batch.rs | as `subgroupAdd` |
| `quadBroadcast` | Partial | quad_broadcast (src/nodes/tsl/gpgpu.rs:143) | tests/nodes_tsl_batch.rs (naga only) | three cannot build it (`setParameterLength( 1 )`, SubgroupFunctionNode.js:591, then `generate()` throws on the missing id), so no fixture; the port takes the id WGSL needs, with `subgroupBroadcast`'s `u32`-only gap |

### materialx

48 of 49 applicable present (0 Partial, 1 Absent, 0 N.A.).

Missing (Absent): `mx_frame`.

Partial: none.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `mx_aastep` | Present | mx_aastep (src/nodes/materialx/mx_nodes.rs:428) | tests/nodes_mx_library.rs |  |
| `mx_ramplr` | Present | mx_ramplr (src/nodes/materialx/mx_nodes.rs:437) | tests/nodes_mx_library.rs |  |
| `mx_ramptb` | Present | mx_ramptb (src/nodes/materialx/mx_nodes.rs:446) | tests/nodes_mx_library.rs |  |
| `mx_ramp4` | Present | mx_ramp4 (src/nodes/materialx/mx_nodes.rs:456) | tests/nodes_mx_library.rs |  |
| `mx_splitlr` | Present | mx_splitlr (src/nodes/materialx/mx_nodes.rs:472) | tests/nodes_mx_library.rs |  |
| `mx_splittb` | Present | mx_splittb (src/nodes/materialx/mx_nodes.rs:482) | tests/nodes_mx_library.rs |  |
| `mx_transform_uv` | Present | mx_transform_uv (src/nodes/materialx/mx_nodes.rs:492) | tests/nodes_mx_library.rs |  |
| `mx_safepower` | Present | mx_safepower (src/nodes/materialx/mx_nodes.rs:579) | tests/nodes_mx_library.rs |  |
| `mx_contrast` | Present | mx_contrast (src/nodes/materialx/mx_nodes.rs:585) | tests/nodes_mx_library.rs |  |
| `mx_noise_float` | Present | mx_noise_float (src/nodes/materialx/mx_nodes.rs:41) | tests/nodes_mx_library.rs, webgpu_tsl_raging_sea (graded) |  |
| `mx_noise_vec3` | Present | mx_noise_vec3 (src/nodes/materialx/mx_nodes.rs:52) | tests/nodes_mx_library.rs |  |
| `mx_noise_vec4` | Present | mx_noise_vec4 (src/nodes/materialx/mx_nodes.rs:64) | tests/nodes_mx_library.rs |  |
| `mx_smoothstep` | Present | mx_smoothstep (src/nodes/materialx/mx_nodes.rs:601) | tests/nodes_mx_library.rs |  |
| `mx_cell_noise_vec3` | Present | mx_cell_noise_vec3 (src/nodes/materialx/mx_nodes.rs:84) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_float_2d` | Present | mx_worley_noise_float_2d (src/nodes/materialx/mx_nodes.rs:227) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_float_3d` | Present | mx_worley_noise_float_3d (src/nodes/materialx/mx_nodes.rs:236) | tests/nodes_mx_library.rs |  |
| `mx_unifiednoise2d` | Present | UnifiedNoise::new_2d (src/nodes/materialx/mx_nodes.rs:341) | tests/nodes_mx_library.rs |  |
| `mx_unifiednoise3d` | Present | UnifiedNoise::new_3d (src/nodes/materialx/mx_nodes.rs:346) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_float` | Present | mx_worley_noise_float (src/nodes/materialx/mx_nodes.rs:218) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_vec2` | Present | mx_worley_noise_vec2 (src/nodes/materialx/mx_nodes.rs:246) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_vec3` | Present | mx_worley_noise_vec3 (src/nodes/materialx/mx_nodes.rs:252) | tests/nodes_mx_library.rs |  |
| `mx_worley_noise_vec3_style` | Present | mx_worley_noise_vec3_style (src/nodes/materialx/mx_nodes.rs:262) | tests/nodes_mx_library.rs |  |
| `mx_cell_noise_float` | Present | mx_cell_noise_float (src/nodes/materialx/mx_nodes.rs:79) | tests/nodes_mx_library.rs |  |
| `mx_fractal_noise_float_2d` | Present | mx_fractal_noise_float_2d (src/nodes/materialx/mx_nodes.rs:115) | tests/nodes_mx_library.rs |  |
| `mx_fractal_noise_float` | Present | mx_fractal_noise_float (src/nodes/materialx/mx_nodes.rs:134) | tests/nodes_mx_library.rs, webgpu_shadowmap (graded) |  |
| `mx_fractal_noise_vec2` | Present | mx_fractal_noise_vec2 (src/nodes/materialx/mx_nodes.rs:153) | tests/nodes_mx_library.rs |  |
| `mx_fractal_noise_vec3` | Present | mx_fractal_noise_vec3 (src/nodes/materialx/mx_nodes.rs:172) | tests/nodes_mx_library.rs, webgpu_shadowmap (graded) |  |
| `mx_fractal_noise_vec4` | Present | mx_fractal_noise_vec4 (src/nodes/materialx/mx_nodes.rs:191) | tests/nodes_mx_library.rs |  |
| `mx_add` | Present | mx_add (src/nodes/materialx/mx_nodes.rs:620) | tests/nodes_mx_library.rs |  |
| `mx_subtract` | Present | mx_subtract (src/nodes/materialx/mx_nodes.rs:625) | tests/nodes_mx_library.rs |  |
| `mx_multiply` | Present | mx_multiply (src/nodes/materialx/mx_nodes.rs:630) | tests/nodes_mx_library.rs |  |
| `mx_divide` | Present | mx_divide (src/nodes/materialx/mx_nodes.rs:635) | tests/nodes_mx_library.rs |  |
| `mx_modulo` | Present | mx_modulo (src/nodes/materialx/mx_nodes.rs:641) | tests/nodes_mx_library.rs |  |
| `mx_power` | Present | mx_power (src/nodes/materialx/mx_nodes.rs:647) | tests/nodes_mx_library.rs |  |
| `mx_atan2` | Present | mx_atan2 (src/nodes/materialx/mx_nodes.rs:652) | tests/nodes_mx_library.rs |  |
| `mx_timer` | Present | mx_timer (src/nodes/materialx/mx_nodes.rs:657) | tests/nodes_mx_library.rs |  |
| `mx_frame` | Absent | — | — |  |
| `mx_invert` | Present | mx_invert (src/nodes/materialx/mx_nodes.rs:662) | tests/nodes_mx_library.rs |  |
| `mx_ifgreater` | Present | mx_ifgreater (src/nodes/materialx/mx_nodes.rs:667) | tests/nodes_mx_library.rs |  |
| `mx_ifgreatereq` | Present | mx_ifgreatereq (src/nodes/materialx/mx_nodes.rs:677) | tests/nodes_mx_library.rs |  |
| `mx_ifequal` | Present | mx_ifequal (src/nodes/materialx/mx_nodes.rs:687) | tests/nodes_mx_library.rs |  |
| `mx_separate` | Present | mx_separate (src/nodes/materialx/mx_nodes.rs:709) | tests/nodes_mx_library.rs |  |
| `mx_place2d` | Present | mx_place2d (src/nodes/materialx/mx_nodes.rs:502) | tests/nodes_mx_library.rs |  |
| `mx_heighttonormal` | Present | mx_heighttonormal (src/nodes/materialx/mx_nodes.rs:551) | tests/nodes_mx_library.rs |  |
| `mx_rotate2d` | Present | mx_rotate2d (src/nodes/materialx/mx_core.rs:12) | tests/nodes_mx_library.rs |  |
| `mx_rotate3d` | Present | mx_rotate3d (src/nodes/materialx/mx_core.rs:24) | tests/nodes_mx_library.rs |  |
| `mx_hsvtorgb` | Present | mx_hsvtorgb (src/nodes/materialx/mx_nodes.rs:389) | tests/nodes_mx_library.rs |  |
| `mx_rgbtohsv` | Present | mx_rgbtohsv (src/nodes/materialx/mx_nodes.rs:394) | tests/nodes_mx_library.rs |  |
| `mx_srgb_texture_to_lin_rec709` | Present | mx_srgb_texture_to_lin_rec709 (src/nodes/materialx/mx_nodes.rs:399) | tests/nodes_mx_library.rs |  |

### utils

47 of 67 applicable present (16 Partial, 4 Absent, 10 N.A.).

Missing (Absent): `builtinGIContext`, `uniformGroup`, `sharedUniformGroup`, `frameGroup`.

Partial: `NodeShaderStage`, `cache`, `overrideNode`, `overrideNodes`, `sample`, `OnObjectUpdate`, `OnMaterialUpdate`, `OnFrameUpdate`, `OnAfterObjectUpdate`, `OnBeforeObjectUpdate`, `OnBeforeMaterialUpdate`, `OnBeforeFrameUpdate`, `OnBeforeRenderPipeline`, `OnAfterRenderPipeline`, `replaceDefaultUV`, `subBuild`.

| three.js name | verdict | three-rs symbol | verified by | note |
|---|---|---|---|---|
| `NodeShaderStage` | Partial | Stage (src/nodes/builder.rs:50, pub(crate)) | — | internal only |
| `NodeUpdateType` | Present | NodeUpdateType (src/nodes/frame.rs:30) | tests/nodes_frame.rs |  |
| `NodeType` | Present | Type enum (src/nodes/node.rs:22) | tests/nodes_custom.rs | closed enum, not strings |
| `NodeAccess` | Present | StorageAccess (src/nodes/node.rs:943) | tests/nodes_compute_indirect_wgsl.rs | renamed |
| `defaultShaderStages` | N.A. | — | — | JS metadata constant (`[ 'fragment', 'vertex' ]`); the port's stages are the closed `Stage` enum |
| `defaultBuildStages` | N.A. | — | — | JS metadata constant; the port's stages are the closed `Stage` enum |
| `shaderStages` | N.A. | — | — | JS metadata constant; the port's stages are the closed `Stage` enum |
| `vectorComponents` | N.A. | — | — | JS metadata constant (`[ 'x', 'y', 'z', 'w' ]`); swizzles are typed methods |
| `attribute` | Present | attribute (src/nodes/tsl.rs:345) | tests/nodes_wgsl_varying.rs, webgpu_struct_drawindirect (graded) |  |
| `bypass` | Present | bypass, NodeRef::bypass (src/nodes/tsl/utils.rs:63,381) | tests/nodes_tsl_batch.rs |  |
| `isolate` | Present | isolate (src/nodes/tsl.rs:158) | tests/nodes_custom.rs |  |
| `cache` | Partial | NodeBuilder::cache (src/nodes/builder.rs:1121) | — | internal only (not public) |
| `context` | Present | context (src/nodes/tsl.rs:145) | tests/nodes_custom.rs, webgpu_custom_fog_background (graded) |  |
| `uniformFlow` | Present | uniform_flow, NodeRef::uniform_flow (src/nodes/tsl/utils.rs:29,386) | tests/nodes_tsl_batch.rs, tests/nodes_mx_library.rs | context key read by `select()`; MaterialX's `mx_select`/`mx_negate_if` use it |
| `setName` | Present | set_name, NodeRef::set_name (src/nodes/tsl/utils.rs:44,395) | tests/nodes_tsl_batch.rs | the free function is the context key read by `uniform()`; the method renames a uniform in place, as `UniformNode.setName()` does; the key is not read by instanced attributes (docs/nodes.md §70.1) |
| `builtinShadowContext` | Present | PassNode::set_context_shadow (src/renderer/pass.rs:342), ShadowMap::Context | tests/nodes_display_wgsl.rs (sss_shadow_context_matches_three), tests/sss_frames.rs; webgpu_postprocessing_sss (graded) | the pass multiplies the shadow node into one light's colour, after its shadow-map factor, wherever that light's shadow map applies; a pass's context, not a general context node |
| `builtinAOContext` | Present | PassNode::set_context_ao (src/renderer/pass.rs), SetupContext::ambient_occlusion | tests/gtao_frames.rs; webgpu_postprocessing_ao (graded) | the pass multiplies the occlusion into every non-transparent material it draws; Basic, Lambert, Phong, Toon, Standard and Physical read it |
| `builtinGIContext` | Absent | — | — | needs a `getGI` hook in the lighting context, next to the AO and shadow ones `PassNode::set_context_ao` and `set_context_shadow` plumb |
| `label` | Present | label, NodeRef::label (src/nodes/tsl/utils.rs:51,402) | tests/nodes_tsl_batch.rs | deprecated (r179) alias of setName, with its two forms; `#[deprecated]` here too |
| `overrideNode` | Partial | override_node (src/nodes/tsl.rs:99) | — | internal only (not public) |
| `overrideNodes` | Partial | OverrideNodes (src/nodes/tsl.rs:67), Material::context_overrides | webgpu_deferred | a struct of the three accessors the ladder overrides, not an arbitrary node map |
| `vertexIndex` | Present | vertex_index (src/nodes/tsl.rs:2026) | indirect: used by src/nodes/morph.rs |  |
| `instanceIndex` | Present | instance_index (src/nodes/tsl.rs:2031) | tests/nodes_compute_indirect_wgsl.rs, webgpu_compute_points (graded) |  |
| `subgroupIndex` | Present | subgroup_index (src/nodes/tsl.rs:2448) | tests/nodes_tsl_batch.rs | compute only (docs/nodes.md §84.2); enables subgroups |
| `invocationSubgroupIndex` | Present | invocation_subgroup_index (src/nodes/tsl.rs:2456) | tests/nodes_tsl_batch.rs | as `subgroupIndex` |
| `invocationLocalIndex` | Present | invocation_local_index (src/nodes/tsl.rs:2036) | tests/nodes_compute_indirect_wgsl.rs |  |
| `drawIndex` | N.A. | — | — | WebGL-only: three's `WGSLNodeBuilder.getDrawIndex()` returns `null` |
| `struct` | Present | struct_type (src/nodes/tsl.rs:3837) | webgpu_struct_drawindirect (graded) |  |
| `uniformGroup` | Absent | — | — | UniformGroup is a closed enum mapped onto fixed bind groups; named user groups need renderer bind-group work |
| `sharedUniformGroup` | Absent | — | — | as `uniformGroup`; only the internal `cameraIndex` shared group exists (UniformGroup::CameraIndex) |
| `frameGroup` | Absent | — | — | as `uniformGroup`: no per-frame bind group; frame values live in the render group |
| `renderGroup` | Present | UniformGroup::Render (src/nodes/node.rs:132) | tests/nodes_tsl_batch.rs, tests/nodes_fog.rs | an enum variant passed to `uniform()`, not a node |
| `objectGroup` | Present | UniformGroup::Object (src/nodes/node.rs:137) | tests/nodes_tsl_batch.rs | an enum variant passed to `uniform()`, not a node |
| `uniform` | Present | uniform_value (src/nodes/tsl.rs:350) | tests/nodes_custom.rs, webgpu_compute_points (graded) |  |
| `varying` | Present | NodeRef::to_varying (src/nodes/tsl.rs) | tests/nodes_wgsl_varying.rs | method form |
| `vertexStage` | Present | vertex_stage, NodeRef::to_vertex_stage (src/nodes/tsl/utils.rs:69,407) | tests/nodes_tsl_batch.rs |  |
| `oscSine` | Present | osc_sine (src/nodes/tsl.rs:4569) | tests/nodes_tsl_batch.rs, webgpu_cubemap_mix (graded) |  |
| `oscSquare` | Present | osc_square (src/nodes/tsl/wrappers.rs:684) | tests/nodes_tsl_batch.rs |  |
| `oscTriangle` | Present | osc_triangle (src/nodes/tsl/wrappers.rs:679) | tests/nodes_tsl_batch.rs |  |
| `oscSawtooth` | Present | osc_sawtooth (src/nodes/tsl/wrappers.rs:689) | tests/nodes_tsl_batch.rs |  |
| `packNormalToRGB` | Present | pack_normal_to_rgb (src/nodes/tsl.rs:4660) | webgpu_mesh_batch (graded) |  |
| `unpackRGBToNormal` | Present | unpack_rgb_to_normal (src/nodes/tsl/utils.rs:94) | tests/nodes_tsl_batch.rs | gated against the `colorToDirection` dump, which calls it |
| `unpackNormal` | Present | unpack_normal (src/nodes/tsl/utils.rs:79) | tests/nodes_tsl_batch.rs |  |
| `directionToColor` | Present | direction_to_color (src/nodes/tsl/utils.rs:88) | tests/nodes_tsl_batch.rs | deprecated r185 alias of packNormalToRGB; `#[deprecated]` here too |
| `colorToDirection` | Present | color_to_direction (src/nodes/tsl/utils.rs:101) | tests/nodes_tsl_batch.rs | deprecated r185 alias of unpackRGBToNormal; `#[deprecated]` here too |
| `remap` | Present | remap (src/nodes/tsl/wrappers.rs:734) | tests/nodes_tsl_batch.rs, webgpu_tsl_earth (graded) |  |
| `remapClamp` | Present | remap_clamp (src/nodes/tsl/wrappers.rs:753) | tests/nodes_tsl_batch.rs, webgpu_tsl_halftone (graded) |  |
| `replaceDefaultUV` | Partial | replace_default_uv (src/nodes/tsl.rs:171) | tests/nodes_display_wgsl.rs (webgpu_postprocessing_retro m08) | takes the uv, not a callback of the texture node; only taps built inside it read it (texture(), RetroPassNode's texture), not a pass( … ) tap already made |
| `rotateUV` | Present | rotate_uv (src/nodes/tsl/wrappers.rs:695) | tests/nodes_tsl_batch.rs |  |
| `spherizeUV` | Present | spherize_uv (src/nodes/tsl/wrappers.rs:712) | tests/nodes_tsl_batch.rs, webgpu_tsl_vfx_flames (graded) |  |
| `billboarding` | Present | billboarding (src/nodes/tsl/wrappers.rs:860) | webgpu_tsl_vfx_flames (graded) |  |
| `rotate` | Present | rotate (src/nodes/tsl.rs:733) | webgpu_layers (graded) |  |
| `time` | Present | time (src/nodes/tsl.rs:2294) | tests/nodes_custom.rs, webgpu_cubemap_mix (graded) |  |
| `deltaTime` | Present | delta_time (src/nodes/tsl/wrappers.rs:791) | tests/nodes_tsl_batch.rs |  |
| `frameId` | Present | frame_id (src/nodes/tsl/wrappers.rs:807) | tests/nodes_frame.rs |  |
| `sample` | Partial | sample, SampleNode (src/nodes/tsl/utils.rs:202,146) | tests/nodes_tsl_batch.rs | `convert_to_texture` does not pass a SampleNode through: it takes a NodeRef and always draws an RTT (docs/nodes.md §70.4); three's unused `uv` argument is dropped |
| `OnObjectUpdate` | Partial | on_object_update (src/nodes/tsl/utils.rs:328) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnMaterialUpdate` | Partial | on_material_update (src/nodes/tsl/utils.rs:334) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnFrameUpdate` | Partial | on_frame_update (src/nodes/tsl/utils.rs:339) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnAfterObjectUpdate` | Partial | on_after_object_update (src/nodes/tsl/utils.rs:345) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnBeforeObjectUpdate` | Partial | on_before_object_update (src/nodes/tsl/utils.rs:351) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnBeforeMaterialUpdate` | Partial | on_before_material_update (src/nodes/tsl/utils.rs:356) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnBeforeFrameUpdate` | Partial | on_before_frame_update (src/nodes/tsl/utils.rs:361) | tests/nodes_frame.rs | callback gets the Renderer, not three's NodeFrame with object and material; attach with `.bypass()` |
| `OnBeforeRenderPipeline` | Partial | RenderPipeline::on_before_render (src/renderer/render_pipeline.rs:89) | tests/renderer_pipeline_hooks.rs | a method on the pipeline, not a node collected from its output graph |
| `OnAfterRenderPipeline` | Partial | RenderPipeline::on_after_render (src/renderer/render_pipeline.rs:96) | tests/renderer_pipeline_hooks.rs | as `OnBeforeRenderPipeline` |
| `expression` | Present | expression (src/nodes/tsl/utils.rs:113), Node::Expression | tests/nodes_tsl_batch.rs |  |
| `debug` | Present | debug, NodeRef::debug (src/nodes/tsl/utils.rs:125,412), DebugCallback | tests/nodes_tsl_batch.rs | no callback logs to stderr in three's format; the callback gets stage, flow and snippet; no `.toStack()`, so a debug fires only if its result is read |
| `subBuild` | Partial | in_sub_build (src/nodes/tsl.rs:168) | — | internal only (not public) |
| `inspect` | N.A. | — | — | DOM inspector; InspectorNode.js |
| `addNodeElement` | N.A. | — | — | removed API: three's export only warns |
| `code` | Present | code (src/nodes/tsl.rs:4430) | tests/nodes_custom.rs, webgpu_materials (graded) |  |
| `js` | N.A. | — | — | JS codegen; CodeNode.js |
| `wgsl` | Present | wgsl (src/nodes/tsl/utils.rs:225) | tests/nodes_tsl_batch.rs | raw code for a wgslFn's includes |
| `glsl` | N.A. | — | — | WebGL-only; CodeNode.js |
| `glslFn` | N.A. | — | — | WebGL-only; FunctionNode.js |
| `wgslFn` | Present | wgsl_fn (src/nodes/code.rs:59) | tests/nodes_wgsl_varying.rs, webgpu_materials (graded) |  |
| `range` | Present | range (src/nodes/tsl.rs:4209) | tests/nodes_range_buffers.rs |  |

## What this matrix says about the next work

Every graded example passes, so graded examples cannot rank the gaps. The ranking below uses need instead: how many of three.js r187's 231 `examples/webgpu_*.html` pages call each absent piece, counted by grep, plus how often it turns up in ordinary scenes.

The first refresh of this matrix closed the previous top five. Velocity and TRAA (`velocity`, `positionPrevious`, `VelocityNode`, `TRAANode`, `MotionBlur`), the screen reads (`viewportSharedTexture`, `viewportTexture`, `viewportDepthTexture`, `viewportLinearDepth`, `linearDepth`, `viewportSafeUV`), `SkyMesh`, `CubeCamera` with a layered `CubeRenderTarget`, and the light probes (`LightProbe`, `LightProbeGenerator`, `LightProbeNode`, `LightProbeHelperGPU`, `getShIrradianceAt`) are Present. So is `transformNormalToView` (6 pages), with the rest of the accessors batch; `webgpu_tsl_raging_sea` now calls it. Of the screen reads only the shared copy has a graded page behind it; `viewportTexture`, `viewportDepthTexture`, `viewportLinearDepth` and `linearDepth` are defined but no gate or graded example renders them yet, so they stay Partial until a depth-reading page is ported.

1. **The screen-space effect nodes**. The default GTAO path and the SSS page have graded tests. The separate SSAO mode, depth of field and SSGI still need independent grades. See [the measured gaps](verification.md#what-the-four-ungraded-scenes-show).
2. **EventDispatcher** (issues 153, 159). 8 pages subscribe to `change` or `finished` events. In ordinary use these are render-on-demand behind OrbitControls and chaining animation clips when one ends, and the first of those does not work in the port today. The scene graph's `added`/`removed`/`childadded`/`childremoved` are a typed `SceneEvent` now (#159), and `AnimationMixer`'s `loop`/`finished` are a `MixerEvent` queue drained with `take_events()` (#326), so chaining clips works; the controls still fire nothing.
3. **The TransformControls pages** (`webgpu_modifier_curve`, `webgpu_shadowmap_progressive`, `webgpu_tsl_compute_attractors_particles`). `FirstPersonControls` (8 pages), `FlyControls` (1) and now `TransformControls` are ported and gated against three's classes (`docs/controls.md`). What is left is wiring the gizmo into the pages: `webgpu_modifier_curve`'s port still leaves it out, and the viewer's controls hook is typed for `OrbitControls`.
4. The display files are all ported now; what remains in that list is Partial only (`CRT.js`, `GodraysNode.js`, `RetroPassNode.js`, `SSSNode.js`), each a documented gap rather than a missing port.

**Runners-up, and why they rank lower:**
- RectAreaLight and LTC (3 pages).
- The TSL long tail: 47 absent `three/tsl` names, most of them unused by any r187 page. They port cheaply in batches against WGSL dump gates.
- One Partial matters more than its page count suggests: `GLTFLoader` has no `KHR_lights_punctual` and no cameras. No r187 page needs them, but arbitrary glTF assets from users will.
