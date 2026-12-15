# three-rs

[![CI](https://github.com/oneilltomhq/three-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/oneilltomhq/three-rs/actions/workflows/ci.yml)

A port of [three.js](https://github.com/mrdoob/three.js) core and its
`WebGPURenderer` to Rust on [wgpu](https://github.com/gfx-rs/wgpu), graded by
Three's own end-to-end pixel comparison: each ported example renders headless
and is diffed against the reference screenshot Three ships for that example,
using Three's unmodified `test/e2e/image.js` comparator.

Two things distinguish it from other three.js-shaped Rust crates (including
the similarly named `threers`): the shaders are not hand-written but generated
from Three's node graph (TSL) by a port of Three's `NodeBuilder`, the way
`WebGPURenderer` does it, so Three's own WGSL dumps are the reference; and
correctness is judged by Three's own examples and reference screenshots, not
by scenes written for the port.

## Render a frame

From the repository root, use Rust 1.90 or later and a Metal device on macOS
or a Vulkan device on Linux. The first scene needs no downloaded assets.

```sh
cargo run --locked --bin viewer -- shadowmap --time 0 --screenshot frame.png
cargo run --locked --bin viewer -- shadowmap
cargo run --locked --bin viewer -- --list
```

The first command saves an 800 × 500 PNG. The second opens a window.
Press `[` and `]` to switch between examples with locally available assets.
Press Esc to quit. Run the viewer with
`--help` for camera controls, output sizes and time series.
[Set up three.js](#building) for examples that use its textures or models.

Without a GPU, run `cargo run --locked --example bezier_clip`. The
[example](examples/bezier_clip.rs) animates a scene node from a JSON clip
and prints its position at five points in the loop.

[Compare Rust behavior with Three.js](docs/verification.md) ·
[Compare Metal with the original JS](docs/metal.md) ·
[Read the coverage table](docs/parity.md)

## Coverage

**Status: 155 of 215 gradeable three.js WebGPU pages graded (16 N.A.).**

Three ships 231 WebGPU pages at the pinned revision. The [inventory](docs/parity.md)
identifies the 16 that need a live session, a benchmark or another test
outside the image grader. Another 52 ports have ignored reference tests.
Among the other 8 pages, four have Rust examples without a screenshot
test and 4 lack a matching example file. The [page inventory](docs/verification.md#count-the-pages)
lists all five categories. The
[GPU blur test](docs/verification.md#check-the-gpu-blur) exercises five
frames independently of the ignored screenshot.

Linux Vulkan is the reference backend. On Apple M4 Metal, three scenes exceed
the 100-pixel limit by 16 to 140 pixels. In the [same-device comparison](docs/metal.md),
the original JavaScript missed the same counts and all three Rust versus JS
comparisons had zero pixels above the threshold. The official failures
remain visible.

The [export inventory](docs/parity.md) records the original audit and
the [changes since that snapshot](docs/parity.md#changes-since-the-snapshot).
The API is still evolving.

## What is ported

One paragraph per area, describing what the code holds today and the larger
gaps. [`docs/parity.md`](docs/parity.md) is the row-level truth: every
three.js export, its verdict and the test or graded example that checks it.

**Math and core.** The math library whole: vectors, `Matrix2`/`3`/`4`,
`Quaternion`, `Euler`, `Color` with `ColorManagement`, `Box2`/`Box3`,
`Sphere`, `Plane`, `Ray`, `Line3`, `Triangle`, `Frustum`, `Spherical`,
`Cylindrical`, `SphericalHarmonics3` and the interpolants, including
`BezierInterpolant`. `MathUtils` includes seeded random streams, UUIDs,
typed-array conversion and proper Euler rotations. The `Object3D` scene
graph has layers, typed scene
events and render hooks; `BufferGeometry` with groups, draw ranges, morph
and instanced attributes; typed `BufferAttribute`s (every array type three
uses, `normalized`) and interleaved buffers; `Raycaster`, `Clock` and `Timer`. All
the cameras (perspective, orthographic, array, cube, stereo), `Scene`, `Fog`
and `FogExp2`. The objects: `Mesh`, `Sprite`, `Points`, `Line`,
`LineSegments`, `InstancedMesh`, `BatchedMesh`, `SkinnedMesh` with
`Skeleton` and `Bone`, `Group`, `ClippingGroup` and `Lod` with zoom and
hysteresis. `FrustumArray` handles multi-camera culling. The core
helpers (axes, arrow, grid, polar grid, box, `Box3`, plane, camera,
skeleton, and the directional, hemisphere, point and spot light helpers).

**Geometries.** The core shapes include edges, wireframes, box, plane,
sphere, circle, ring, cylinder, cone,
torus, torus knot, capsule, lathe, the polyhedra, shape, extrude and tube,
plus the `BoxLineGeometry`, `TeapotGeometry` and `RoundedBoxGeometry` addons, bit-exact
against samples generated from three. The curve family (`Curve`,
`CurvePath`, lines, Béziers, ellipses and arcs, splines,
`CatmullRomCurve3`), `Path` / `Shape` / `ShapePath` and `ShapeUtils` with
Earcut, with their QUnit ports and a 1e-6 oracle against three's own
output.

**Node system (TSL).** A `NodeBuilder` that generates both WGSL stages and
the bind group layouts from a node graph, following three's `nodes/` and
`renderers/webgpu/nodes/`, and most of the `three/tsl` exports, with the
generated WGSL gated against three's own dumps; deliberate divergences are
listed in [`docs/nodes.md`](docs/nodes.md). It covers the material and
lighting flow, morphing, skinning and batching, MRT, velocity, clipping,
PMREM, the reflector, screen reads, compute (storage buffers and textures,
atomics, barriers, workgroup memory, subgroups, indirect dispatch), the
MaterialX noise library, `wgslFn` / `code` and user-defined nodes through
`Node::Custom`. The post-processing nodes of `examples/jsm/tsl/display`
(bloom, GTAO, SSAO, SSR, SSGI, SSS, TRAA, TAAU, FSR1, SMAA, FXAA, depth of
field, outline, OIT, the stereo passes, the denoisers and the rest) live in
`nodes::display`. Missing: `reference()` / `materialReference()` by name,
custom tone mapping, and JSON node loading.

**Materials.** Basic, Lambert, Phong, Standard, Physical (clearcoat, sheen,
anisotropy, transmission, volume, dispersion, iridescence, specular and ior,
diffuse roughness), Toon, Normal, Points, Sprite, `LineBasic` and the fat
`Line2NodeMaterial` (no dashes), as node materials with their node slots.
Bump and normal maps, environment maps, blending modes and `BlendMode`,
alpha test and alpha hash, wireframe, stencil state, backdrop nodes, fog
and tone mapping. Absent: `ShadowMaterial` (the shadow pass uses an
internal override material, not it), depth, distance, matcap, dashed-line
and SSS materials, and displacement maps. Phong shading reads both light
and specular maps. The renderer reports unsupported material fields
(`docs/api.md` §7).

**Lights and shadows.** Ambient, hemisphere, point, spot (no projected
`map`), directional and `LightProbe` (nine spherical-harmonic
coefficients, irradiance only), and a user `LightingModel`. Planar and cube
shadow maps with three's filters: basic, PCF on the Vogel disk (PCFSoft
resolves to it, as in three's WebGPU renderer) and VSM, plus shadow
opacity, skinned casters and custom `shadowNode` / `filterNode`.
`RectAreaLight`, `IESSpotLight` and `ProjectorLight` are absent.

**Renderer.** One `Renderer` on wgpu: Vulkan natively (Metal on Apple
targets), the browser's WebGPU in the web shell. Render lists, instancing, morph targets, skinning
and batching, render targets (MSAA, MRT, mip levels, red formats),
`RenderPipeline`, `DirectRenderPipeline`, `PassNode` post-processing and
`QuadMesh`, `PmremGenerator`, `CubeCamera` / `CubeRenderTarget`, mipmaps,
line topology, viewport / scissor / `clearDepth` / `autoClear`, occlusion
queries, `copyTextureToTexture` and pixel and storage-buffer readback.
Compute with indirect dispatch and indirect draws, storage textures
(2D and 3D) and storage buffers. The texture family: `Texture`,
`DataTexture`, `Data3DTexture`, `CubeTexture`, `DepthTexture` and
red-channel data arrays, and compressed 2D and array textures uploaded from KTX2 (compressed cube and 3D
textures parse but do not upload). Velocity as an MRT output, with three's
previous-frame matrices, under temporal anti-aliasing and motion blur;
weighted blended order-independent transparency on per-attachment blend
modes; a `PassNode` that draws at a fraction of the canvas and swaps each
draw's material (`retroPass`); clipping planes through `ClippingGroup`
(union and intersection, hardware `clip_distances` where the device has
them, alpha-to-coverage edges) and per-material stencil state. Not ported:
`BundleGroup`, `compileAsync`, `copyFramebufferToTexture`, storage array
textures, and cache eviction.

**Addons.** `src/addons/` holds the `three/addons/…` tier that the graded
examples import: `controls` (`OrbitControls`, `FirstPersonControls`,
`FlyControls`, `TransformControls`, each graded against the JS class
itself), `lines` (fat lines: `LineSegmentsGeometry`, `LineGeometry`,
`LineSegments2`, `Line2`, `WireframeGeometry2`, `Wireframe`), `text_geometry`, `curve_modifier_gpu` (`Flow`),
`lights` (`LightProbeGenerator`), `helpers` (`LightProbeHelper`), `objects`
(`SkyMesh`, `WaterMesh`, `Water2Mesh`), `camera_utils`, `improved_noise`,
`simplex_noise`, `raymarching` (`RaymarchingBox`), `textures`
(`FlakesTexture`) and `geometry_utils` (`hilbert3D` only). `RoomEnvironment`
is in `environments`, `SortUtils`' radix sort in `utils`, and the
`tsl/display` effect nodes in `nodes::display` (above). They live in the
root crate for the harness reason given under [Addons](#addons).

**Loaders.** glTF/GLB: every accessor type, skins, animations,
`KHR_mesh_quantization`, `KHR_draco_mesh_compression`,
`EXT_meshopt_compression`, `KHR_texture_basisu`, `KHR_texture_transform`,
`EXT_texture_webp`, and the `KHR_materials_*` extensions (specular, ior,
clearcoat, sheen, transmission, volume, anisotropy, iridescence, diffuse
roughness, emissive strength, unlit); not cameras, `KHR_lights_punctual`,
cubic-spline animation (linearised) or AVIF. Textures from PNG, JPEG, GIF
and WebP (an AVIF image is refused with an error), cube textures, KTX2,
`HdrLoader`, `HdrCubeTextureLoader`, `UltraHdrLoader`,
`BufferGeometryLoader`, `ObjLoader` (faces, no MTL), the LUT loaders
(`.cube`, `.3dl`, image), `AnimationLoader`, `StlLoader`, `PlyLoader` and
typeface.json fonts (`FontLoader`). The synchronous `FileLoader` supports
local or preloaded files, `Cache` and `LoadingManager` callbacks.
`ObjectLoader` reads a single static mesh with buffer geometry, Phong
materials and local 2D textures. `MaterialLoader` currently accepts Phong
materials only.

**Animation.** Keyframe tracks of every value type, clips, `PropertyMixer`,
`PropertyBinding` (position, quaternion, scale and morph influences),
`AnimationAction`, `AnimationMixer` (its `loop` / `finished` events are a
`MixerEvent` queue drained with `take_events()`), `AnimationObjectGroup` and
`AnimationUtils`. Bézier number, vector, color and quaternion tracks use independent
time and value handles for each component. The [clip example](docs/verification.md#play-a-clip)
shows the JSON layout and explains how editing differs from three.js.

**Workspace crate.** `sdf-text`: signed-distance-field text rendering with
a `BatchedText` object (ttf-parser outlines, analytic rasteriser), and the
SDF text examples with their gates. Its `d3_treemap_labels` example lays
its treemap out with [d3-hierarchy](https://github.com/oneilltomhq/d3-hierarchy),
a port of d3-hierarchy 3.1.2 that began in this repository.

## Examples graded green

<!-- gallery:start -->
| | | | |
| --- | --- | --- | --- |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_depth_texture.jpg" alt="webgpu_depth_texture" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_depth_texture) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_instance_mesh.jpg" alt="webgpu_instance_mesh" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_instance_mesh) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_basic.jpg" alt="webgpu_materials_basic" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_basic) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_rtt.jpg" alt="webgpu_rtt" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_rtt) |
| [`webgpu_depth_texture`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_depth_texture.rs) | [`webgpu_instance_mesh`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_instance_mesh.rs) | [`webgpu_materials_basic`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_basic.rs) | [`webgpu_rtt`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_rtt.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lights_phong.jpg" alt="webgpu_lights_phong" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lights_phong) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_morphtargets.jpg" alt="webgpu_morphtargets" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_morphtargets) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_shadowmap.jpg" alt="webgpu_shadowmap" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_shadowmap) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lights_physical.jpg" alt="webgpu_lights_physical" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lights_physical) |
| [`webgpu_lights_phong`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lights_phong.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung5-progress.md) | [`webgpu_morphtargets`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_morphtargets.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung6-progress.md) | [`webgpu_shadowmap`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_shadowmap.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung7-progress.md) | [`webgpu_lights_physical`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lights_physical.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung8-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_masking.jpg" alt="webgpu_postprocessing_masking" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_masking) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_galaxy.jpg" alt="webgpu_tsl_galaxy" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_galaxy) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_skinning.jpg" alt="webgpu_skinning" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_skinning) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_mesh_batch.jpg" alt="webgpu_mesh_batch" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_mesh_batch) |
| [`webgpu_postprocessing_masking`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_masking.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung9-progress.md) | [`webgpu_tsl_galaxy`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_galaxy.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung13-progress.md) | [`webgpu_skinning`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_skinning.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung10-progress.md) | [`webgpu_mesh_batch`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_mesh_batch.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung11-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_radial_blur.jpg" alt="webgpu_postprocessing_radial_blur" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_radial_blur) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials.jpg" alt="webgpu_materials" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_ssaa.jpg" alt="webgpu_postprocessing_ssaa" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_ssaa) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_pmrem_cubemap.jpg" alt="webgpu_pmrem_cubemap" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_pmrem_cubemap) |
| [`webgpu_postprocessing_radial_blur`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_radial_blur.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_radial_blur-progress.md) | [`webgpu_materials`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_materials-progress.md) | [`webgpu_postprocessing_ssaa`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_ssaa.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_ssaa-progress.md) | [`webgpu_pmrem_cubemap`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_pmrem_cubemap.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_pmrem_cubemap-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_bloom_selective.jpg" alt="webgpu_postprocessing_bloom_selective" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_bloom_selective) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_compute_points.jpg" alt="webgpu_compute_points" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_compute_points) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lines_fat.jpg" alt="webgpu_lines_fat" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lines_fat) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lines_fat_raycasting.jpg" alt="webgpu_lines_fat_raycasting" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lines_fat_raycasting) |
| [`webgpu_postprocessing_bloom_selective`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_bloom_selective.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_bloom_selective-progress.md) | [`webgpu_compute_points`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_compute_points.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/rung12-progress.md) | [`webgpu_lines_fat`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lines_fat.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_lines_fat-progress.md) | [`webgpu_lines_fat_raycasting`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lines_fat_raycasting.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_lines_fat_raycasting-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_pmrem_test.jpg" alt="webgpu_pmrem_test" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_pmrem_test) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_difference.jpg" alt="webgpu_postprocessing_difference" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_difference) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_direct.jpg" alt="webgpu_postprocessing_direct" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_direct) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_furnace_test.jpg" alt="webgpu_furnace_test" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_furnace_test) |
| [`webgpu_pmrem_test`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_pmrem_test.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_pmrem_test-progress.md) | [`webgpu_postprocessing_difference`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_difference.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_difference-progress.md) | [`webgpu_postprocessing_direct`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_direct.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_direct-progress.md) | [`webgpu_furnace_test`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_furnace_test.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_furnace_test-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_anamorphic.jpg" alt="webgpu_postprocessing_anamorphic" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_anamorphic) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_pmrem_scene.jpg" alt="webgpu_pmrem_scene" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_pmrem_scene) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_bloom.jpg" alt="webgpu_postprocessing_bloom" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_bloom) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_envmaps.jpg" alt="webgpu_materials_envmaps" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_envmaps) |
| [`webgpu_postprocessing_anamorphic`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_anamorphic.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_anamorphic-progress.md) | [`webgpu_pmrem_scene`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_pmrem_scene.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_pmrem_scene-progress.md) | [`webgpu_postprocessing_bloom`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_bloom.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_bloom-progress.md) | [`webgpu_materials_envmaps`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_envmaps.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_materials_envmaps-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_cubemap_mipmaps.jpg" alt="webgpu_materials_cubemap_mipmaps" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_cubemap_mipmaps) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_bloom_emissive.jpg" alt="webgpu_postprocessing_bloom_emissive" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_bloom_emissive) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_instance_uniform.jpg" alt="webgpu_instance_uniform" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_instance_uniform) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_interoperability.jpg" alt="webgpu_tsl_interoperability" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_interoperability) |
| [`webgpu_materials_cubemap_mipmaps`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_cubemap_mipmaps.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_materials_envmaps-progress.md) | [`webgpu_postprocessing_bloom_emissive`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_bloom_emissive.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_bloom_emissive-progress.md) | [`webgpu_instance_uniform`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_instance_uniform.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_instance_uniform-progress.md) | [`webgpu_tsl_interoperability`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_interoperability.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_tsl_interoperability-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_pmrem_equirectangular.jpg" alt="webgpu_pmrem_equirectangular" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_pmrem_equirectangular) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_ca.jpg" alt="webgpu_postprocessing_ca" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_ca) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_loader_gltf.jpg" alt="webgpu_loader_gltf" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_loader_gltf) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_mrt.jpg" alt="webgpu_mrt" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_mrt) |
| [`webgpu_pmrem_equirectangular`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_pmrem_equirectangular.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_pmrem_equirectangular-progress.md) | [`webgpu_postprocessing_ca`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_ca.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_ca-progress.md) | [`webgpu_loader_gltf`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_loader_gltf.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_loader_gltf-progress.md) | [`webgpu_mrt`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_mrt.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_loader_gltf-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_custom_fog_background.jpg" alt="webgpu_custom_fog_background" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_custom_fog_background) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_loader_gltf_sheen.jpg" alt="webgpu_loader_gltf_sheen" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_loader_gltf_sheen) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_deferred.jpg" alt="webgpu_deferred" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_deferred) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_loader_gltf_anisotropy.jpg" alt="webgpu_loader_gltf_anisotropy" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_loader_gltf_anisotropy) |
| [`webgpu_custom_fog_background`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_custom_fog_background.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_custom_fog_background-progress.md) | [`webgpu_loader_gltf_sheen`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_loader_gltf_sheen.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_loader_gltf_sheen-progress.md) | [`webgpu_deferred`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_deferred.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_deferred-progress.md) | [`webgpu_loader_gltf_anisotropy`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_loader_gltf_anisotropy.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_loader_gltf_anisotropy-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_loader_gltf_transmission.jpg" alt="webgpu_loader_gltf_transmission" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_loader_gltf_transmission) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_texture_manualmipmap.jpg" alt="webgpu_materials_texture_manualmipmap" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_texture_manualmipmap) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_vfx_flames.jpg" alt="webgpu_tsl_vfx_flames" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_vfx_flames) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_procedural_texture.jpg" alt="webgpu_procedural_texture" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_procedural_texture) |
| [`webgpu_loader_gltf_transmission`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_loader_gltf_transmission.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_loader_gltf_transmission-progress.md) | [`webgpu_materials_texture_manualmipmap`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_texture_manualmipmap.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_materials_texture_manualmipmap-progress.md) | [`webgpu_tsl_vfx_flames`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_vfx_flames.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_tsl_vfx_flames-progress.md) | [`webgpu_procedural_texture`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_procedural_texture.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_procedural_texture-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_sobel.jpg" alt="webgpu_postprocessing_sobel" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_sobel) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_transition.jpg" alt="webgpu_postprocessing_transition" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_transition) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_raging_sea.jpg" alt="webgpu_tsl_raging_sea" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_raging_sea) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_angular_slicing.jpg" alt="webgpu_tsl_angular_slicing" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_angular_slicing) |
| [`webgpu_postprocessing_sobel`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_sobel.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_sobel-progress.md) | [`webgpu_postprocessing_transition`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_transition.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_transition-progress.md) | [`webgpu_tsl_raging_sea`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_raging_sea.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_tsl_raging_sea-progress.md) | [`webgpu_tsl_angular_slicing`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_angular_slicing.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_tsl_angular_slicing-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_textures_2d-array_compressed.jpg" alt="webgpu_textures_2d-array_compressed" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_textures_2d-array_compressed) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_compute_texture.jpg" alt="webgpu_compute_texture" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_compute_texture) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_volume_perlin.jpg" alt="webgpu_volume_perlin" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_volume_perlin) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_shadowmap_vsm.jpg" alt="webgpu_shadowmap_vsm" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_shadowmap_vsm) |
| [`webgpu_textures_2d-array_compressed`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_textures_2d-array_compressed.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_textures_2d-array_compressed-progress.md) | [`webgpu_compute_texture`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_compute_texture.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_compute_texture-progress.md) | [`webgpu_volume_perlin`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_volume_perlin.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_volume_perlin-progress.md) | [`webgpu_shadowmap_vsm`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_shadowmap_vsm.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_shadowmap_vsm-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_shadowmap_pointlight.jpg" alt="webgpu_shadowmap_pointlight" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_shadowmap_pointlight) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_struct_drawindirect.jpg" alt="webgpu_struct_drawindirect" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_struct_drawindirect) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_particles.jpg" alt="webgpu_particles" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_particles) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_clearcoat.jpg" alt="webgpu_clearcoat" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_clearcoat) |
| [`webgpu_shadowmap_pointlight`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_shadowmap_pointlight.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_shadowmap_pointlight-progress.md) | [`webgpu_struct_drawindirect`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_struct_drawindirect.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_struct_drawindirect-progress.md) | [`webgpu_particles`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_particles.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_particles-progress.md) | [`webgpu_clearcoat`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_clearcoat.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_clearcoat-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_modifier_curve.jpg" alt="webgpu_modifier_curve" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_modifier_curve) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_camera_array.jpg" alt="webgpu_camera_array" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_camera_array) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_sprites.jpg" alt="webgpu_sprites" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_sprites) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_instance_sprites.jpg" alt="webgpu_instance_sprites" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_instance_sprites) |
| [`webgpu_modifier_curve`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_modifier_curve.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_modifier_curve-progress.md) | [`webgpu_camera_array`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_camera_array.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_camera_array-progress.md) | [`webgpu_sprites`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_sprites.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_sprites-progress.md) | [`webgpu_instance_sprites`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_instance_sprites.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_instance_sprites-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_toon.jpg" alt="webgpu_materials_toon" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_toon) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_occlusion.jpg" alt="webgpu_occlusion" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_occlusion) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_fog_height.jpg" alt="webgpu_fog_height" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_fog_height) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_shadowmap_opacity.jpg" alt="webgpu_shadowmap_opacity" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_shadowmap_opacity) |
| [`webgpu_materials_toon`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_toon.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_materials_toon-progress.md) | [`webgpu_occlusion`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_occlusion.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_occlusion-progress.md) | [`webgpu_fog_height`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_fog_height.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_fog_height-progress.md) | [`webgpu_shadowmap_opacity`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_shadowmap_opacity.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_shadowmap_opacity-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_multiple_rendertargets.jpg" alt="webgpu_multiple_rendertargets" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_multiple_rendertargets) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_multiple_rendertargets_readback.jpg" alt="webgpu_multiple_rendertargets_readback" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_multiple_rendertargets_readback) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_texturegrad.jpg" alt="webgpu_texturegrad" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_texturegrad) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_texturegather.jpg" alt="webgpu_texturegather" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_texturegather) |
| [`webgpu_multiple_rendertargets`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_multiple_rendertargets.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_multiple_rendertargets-progress.md) | [`webgpu_multiple_rendertargets_readback`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_multiple_rendertargets_readback.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_multiple_rendertargets_readback-progress.md) | [`webgpu_texturegrad`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_texturegrad.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_texturegrad-progress.md) | [`webgpu_texturegather`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_texturegather.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_texturegather-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_fxaa.jpg" alt="webgpu_postprocessing_fxaa" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_fxaa) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lights_selective.jpg" alt="webgpu_lights_selective" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lights_selective) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_loader_gltf_compressed.jpg" alt="webgpu_loader_gltf_compressed" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_loader_gltf_compressed) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_equirectangular.jpg" alt="webgpu_equirectangular" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_equirectangular) |
| [`webgpu_postprocessing_fxaa`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_fxaa.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_fxaa-progress.md) | [`webgpu_lights_selective`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lights_selective.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_lights_selective-progress.md) | [`webgpu_loader_gltf_compressed`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_loader_gltf_compressed.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_loader_gltf_compressed-progress.md) | [`webgpu_equirectangular`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_equirectangular.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_equirectangular-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_skinning_points.jpg" alt="webgpu_skinning_points" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_skinning_points) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_instance_points.jpg" alt="webgpu_instance_points" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_instance_points) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_textures_partialupdate.jpg" alt="webgpu_textures_partialupdate" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_textures_partialupdate) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_layers.jpg" alt="webgpu_layers" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_layers) |
| [`webgpu_skinning_points`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_skinning_points.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_skinning_points-progress.md) | [`webgpu_instance_points`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_instance_points.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_instance_points-progress.md) | [`webgpu_textures_partialupdate`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_textures_partialupdate.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_textures_partialupdate-progress.md) | [`webgpu_layers`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_layers.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_layers-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_loader_gltf_diffuse_roughness.jpg" alt="webgpu_loader_gltf_diffuse_roughness" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_loader_gltf_diffuse_roughness) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_cubemap_mix.jpg" alt="webgpu_cubemap_mix" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_cubemap_mix) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_mirror.jpg" alt="webgpu_mirror" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_mirror) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_halftone.jpg" alt="webgpu_tsl_halftone" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_halftone) |
| [`webgpu_loader_gltf_diffuse_roughness`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_loader_gltf_diffuse_roughness.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_loader_gltf_diffuse_roughness-progress.md) | [`webgpu_cubemap_mix`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_cubemap_mix.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_cubemap_mix-progress.md) | [`webgpu_mirror`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_mirror.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_mirror-progress.md) | [`webgpu_tsl_halftone`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_halftone.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_tsl_halftone-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_earth.jpg" alt="webgpu_tsl_earth" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_earth) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lightprobe.jpg" alt="webgpu_lightprobe" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lightprobe) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lightprobe_cubecamera.jpg" alt="webgpu_lightprobe_cubecamera" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lightprobe_cubecamera) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_sky.jpg" alt="webgpu_sky" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_sky) |
| [`webgpu_tsl_earth`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_earth.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_tsl_earth-progress.md) | [`webgpu_lightprobe`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lightprobe.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_lightprobe-progress.md) | [`webgpu_lightprobe_cubecamera`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lightprobe_cubecamera.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_lightprobe_cubecamera-progress.md) | [`webgpu_sky`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_sky.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_sky-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_backdrop.jpg" alt="webgpu_backdrop" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_backdrop) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_motion_blur.jpg" alt="webgpu_postprocessing_motion_blur" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_motion_blur) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_display_stereo.jpg" alt="webgpu_display_stereo" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_display_stereo) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_ocean.jpg" alt="webgpu_ocean" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_ocean) |
| [`webgpu_backdrop`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_backdrop.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_backdrop-progress.md) | [`webgpu_postprocessing_motion_blur`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_motion_blur.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_motion_blur-progress.md) | [`webgpu_display_stereo`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_display_stereo.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_display_stereo-progress.md) | [`webgpu_ocean`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_ocean.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_ocean-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_godrays.jpg" alt="webgpu_postprocessing_godrays" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_godrays) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_lensflare.jpg" alt="webgpu_postprocessing_lensflare" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_lensflare) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_dof_basic.jpg" alt="webgpu_postprocessing_dof_basic" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_dof_basic) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_ssr.jpg" alt="webgpu_postprocessing_ssr" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_ssr) |
| [`webgpu_postprocessing_godrays`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_godrays.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_godrays-progress.md) | [`webgpu_postprocessing_lensflare`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_lensflare.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_lensflare-progress.md) | [`webgpu_postprocessing_dof_basic`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_dof_basic.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_dof_basic-progress.md) | [`webgpu_postprocessing_ssr`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_ssr.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_ssr-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_3dlut.jpg" alt="webgpu_postprocessing_3dlut" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_3dlut) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_outline.jpg" alt="webgpu_postprocessing_outline" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_outline) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_oit.jpg" alt="webgpu_oit" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_oit) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_clipping.jpg" alt="webgpu_clipping" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_clipping) |
| [`webgpu_postprocessing_3dlut`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_3dlut.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_3dlut-progress.md) | [`webgpu_postprocessing_outline`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_outline.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_outline-progress.md) | [`webgpu_oit`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_oit.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_oit-progress.md) | [`webgpu_clipping`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_clipping.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_clipping_stencil.jpg" alt="webgpu_clipping_stencil" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_clipping_stencil) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_loader_gltf_iridescence.jpg" alt="webgpu_loader_gltf_iridescence" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_loader_gltf_iridescence) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_transmission.jpg" alt="webgpu_materials_transmission" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_transmission) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_portal.jpg" alt="webgpu_portal" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_portal) |
| [`webgpu_clipping_stencil`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_clipping_stencil.rs) | [`webgpu_loader_gltf_iridescence`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_loader_gltf_iridescence.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_loader_gltf_iridescence-progress.md) | [`webgpu_materials_transmission`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_transmission.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_materials_transmission-progress.md) | [`webgpu_portal`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_portal.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_portal-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lines_fat_wireframe.jpg" alt="webgpu_lines_fat_wireframe" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lines_fat_wireframe) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_textures_2d-array.jpg" alt="webgpu_textures_2d-array" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_textures_2d-array) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_loader_gltf_dispersion.jpg" alt="webgpu_loader_gltf_dispersion" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_loader_gltf_dispersion) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_lightmap.jpg" alt="webgpu_materials_lightmap" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_lightmap) |
| [`webgpu_lines_fat_wireframe`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lines_fat_wireframe.rs) | [`webgpu_textures_2d-array`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_textures_2d-array.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_textures_2d-array_compressed-progress.md) | [`webgpu_loader_gltf_dispersion`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_loader_gltf_dispersion.rs) | [`webgpu_materials_lightmap`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_lightmap.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_displacementmap.jpg" alt="webgpu_materials_displacementmap" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_displacementmap) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_parallax_uv.jpg" alt="webgpu_parallax_uv" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_parallax_uv) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_morphtargets_face.jpg" alt="webgpu_morphtargets_face" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_morphtargets_face) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tonemapping.jpg" alt="webgpu_tonemapping" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tonemapping) |
| [`webgpu_materials_displacementmap`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_displacementmap.rs) | [`webgpu_parallax_uv`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_parallax_uv.rs) | [`webgpu_morphtargets_face`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_morphtargets_face.rs) | [`webgpu_tonemapping`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tonemapping.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_volume_cloud.jpg" alt="webgpu_volume_cloud" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_volume_cloud) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_envmaps_groundprojected.jpg" alt="webgpu_materials_envmaps_groundprojected" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_envmaps_groundprojected) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_mrt_mask.jpg" alt="webgpu_mrt_mask" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_mrt_mask) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_water.jpg" alt="webgpu_water" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_water) |
| [`webgpu_volume_cloud`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_volume_cloud.rs) | [`webgpu_materials_envmaps_groundprojected`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_envmaps_groundprojected.rs) | [`webgpu_mrt_mask`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_mrt_mask.rs) | [`webgpu_water`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_water.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_water-progress.md) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_ao.jpg" alt="webgpu_postprocessing_ao" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_ao) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_sss.jpg" alt="webgpu_postprocessing_sss" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_sss) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_sandbox.jpg" alt="webgpu_sandbox" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_sandbox) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_backdrop_area.jpg" alt="webgpu_backdrop_area" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_backdrop_area) |
| [`webgpu_postprocessing_ao`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_ao.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_ao-progress.md) | [`webgpu_postprocessing_sss`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_sss.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_sss-progress.md) | [`webgpu_sandbox`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_sandbox.rs) | [`webgpu_backdrop_area`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_backdrop_area.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_cubemap_adjustments.jpg" alt="webgpu_cubemap_adjustments" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_cubemap_adjustments) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_compute_geometry.jpg" alt="webgpu_compute_geometry" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_compute_geometry) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_vfx_tornado.jpg" alt="webgpu_tsl_vfx_tornado" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_vfx_tornado) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_compute_texture_3d.jpg" alt="webgpu_compute_texture_3d" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_compute_texture_3d) |
| [`webgpu_cubemap_adjustments`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_cubemap_adjustments.rs) | [`webgpu_compute_geometry`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_compute_geometry.rs) | [`webgpu_tsl_vfx_tornado`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_vfx_tornado.rs) | [`webgpu_compute_texture_3d`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_compute_texture_3d.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_shadow_contact.jpg" alt="webgpu_shadow_contact" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_shadow_contact) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lights_spotlight.jpg" alt="webgpu_lights_spotlight" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lights_spotlight) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_reflection_roughness.jpg" alt="webgpu_reflection_roughness" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_reflection_roughness) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_reflection_blurred.jpg" alt="webgpu_reflection_blurred" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_reflection_blurred) |
| [`webgpu_shadow_contact`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_shadow_contact.rs) | [`webgpu_lights_spotlight`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lights_spotlight.rs) | [`webgpu_reflection_roughness`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_reflection_roughness.rs) | [`webgpu_reflection_blurred`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_reflection_blurred.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_shadowmap_csm.jpg" alt="webgpu_shadowmap_csm" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_shadowmap_csm) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_reflection.jpg" alt="webgpu_reflection" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_reflection) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_shadowmap_array.jpg" alt="webgpu_shadowmap_array" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_shadowmap_array) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_backdrop_water.jpg" alt="webgpu_backdrop_water" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_backdrop_water) |
| [`webgpu_shadowmap_csm`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_shadowmap_csm.rs) | [`webgpu_reflection`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_reflection.rs) | [`webgpu_shadowmap_array`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_shadowmap_array.rs) | [`webgpu_backdrop_water`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_backdrop_water.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_particles_soft.jpg" alt="webgpu_particles_soft" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_particles_soft) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_postprocessing_fog.jpg" alt="webgpu_postprocessing_fog" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_postprocessing_fog) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_compute_particles_snow.jpg" alt="webgpu_compute_particles_snow" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_compute_particles_snow) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_compute_particles_rain.jpg" alt="webgpu_compute_particles_rain" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_compute_particles_rain) |
| [`webgpu_particles_soft`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_particles_soft.rs) | [`webgpu_postprocessing_fog`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_fog.rs) | [`webgpu_compute_particles_snow`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_compute_particles_snow.rs) | [`webgpu_compute_particles_rain`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_compute_particles_rain.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lights_dynamic.jpg" alt="webgpu_lights_dynamic" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lights_dynamic) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lights_ies_spotlight.jpg" alt="webgpu_lights_ies_spotlight" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lights_ies_spotlight) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lights_sunlight.jpg" alt="webgpu_lights_sunlight" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lights_sunlight) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_procedural_terrain.jpg" alt="webgpu_tsl_procedural_terrain" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_procedural_terrain) |
| [`webgpu_lights_dynamic`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lights_dynamic.rs) | [`webgpu_lights_ies_spotlight`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lights_ies_spotlight.rs) | [`webgpu_lights_sunlight`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lights_sunlight.rs) | [`webgpu_tsl_procedural_terrain`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_procedural_terrain.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lightprobes.jpg" alt="webgpu_lightprobes" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lightprobes) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lightprobes_complex.jpg" alt="webgpu_lightprobes_complex" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lightprobes_complex) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_compute_water.jpg" alt="webgpu_compute_water" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_compute_water) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_tsl_wood.jpg" alt="webgpu_tsl_wood" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_tsl_wood) |
| [`webgpu_lightprobes`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lightprobes.rs) | [`webgpu_lightprobes_complex`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lightprobes_complex.rs) | [`webgpu_compute_water`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_compute_water.rs) | [`webgpu_tsl_wood`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_tsl_wood.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_custom_fog_scattering.jpg" alt="webgpu_custom_fog_scattering" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_custom_fog_scattering) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_cubemap_dynamic.jpg" alt="webgpu_cubemap_dynamic" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_cubemap_dynamic) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_skinning_instancing.jpg" alt="webgpu_skinning_instancing" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_skinning_instancing) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_generator_building.jpg" alt="webgpu_generator_building" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_generator_building) |
| [`webgpu_custom_fog_scattering`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_custom_fog_scattering.rs) | [`webgpu_cubemap_dynamic`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_cubemap_dynamic.rs) | [`webgpu_skinning_instancing`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_skinning_instancing.rs) | [`webgpu_generator_building`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_generator_building.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_animation_retargeting.jpg" alt="webgpu_animation_retargeting" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_animation_retargeting) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_caustics.jpg" alt="webgpu_caustics" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_caustics) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_volume_caustics.jpg" alt="webgpu_volume_caustics" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_volume_caustics) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_animation_retargeting_readyplayer.jpg" alt="webgpu_animation_retargeting_readyplayer" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_animation_retargeting_readyplayer) |
| [`webgpu_animation_retargeting`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_animation_retargeting.rs) | [`webgpu_caustics`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_caustics.rs) | [`webgpu_volume_caustics`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_volume_caustics.rs) | [`webgpu_animation_retargeting_readyplayer`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_animation_retargeting_readyplayer.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_geometry_loft.jpg" alt="webgpu_geometry_loft" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_geometry_loft) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lensflares.jpg" alt="webgpu_lensflares" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lensflares) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_lights_clustered.jpg" alt="webgpu_lights_clustered" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_lights_clustered) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_retroreflection.jpg" alt="webgpu_materials_retroreflection" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_retroreflection) |
| [`webgpu_geometry_loft`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_geometry_loft.rs) | [`webgpu_lensflares`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lensflares.rs) | [`webgpu_lights_clustered`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_lights_clustered.rs) | [`webgpu_materials_retroreflection`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_retroreflection.rs) |
| [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_materials_sss.jpg" alt="webgpu_materials_sss" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_materials_sss) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_gaussian_splat.jpg" alt="webgpu_gaussian_splat" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_gaussian_splat) | [<img src="https://raw.githubusercontent.com/oneilltomhq/three-rs/main/docs/gallery/webgpu_sculpt.jpg" alt="webgpu_sculpt" width="200">](https://oneilltomhq.github.io/three-rs/?example=webgpu_sculpt) |  |
| [`webgpu_materials_sss`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_materials_sss.rs) | [`webgpu_gaussian_splat`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_gaussian_splat.rs) | [`webgpu_sculpt`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_sculpt.rs) |  |

<sub>Our own rendered frames, one per graded example. Each thumbnail opens the example running in your browser on WebGPU ([all of them](https://oneilltomhq.github.io/three-rs/)); the caption links the ported source. See [`docs/gallery.md`](https://github.com/oneilltomhq/three-rs/blob/main/docs/gallery.md).</sub>
<!-- gallery:end -->

Every one of these also runs in a browser, on the browser's own WebGPU, from
the same `init()`: the graded frame first, then the page's own animation loop,
with drag to orbit, wheel to dolly and right-drag to pan. See
[`web/README.md`](https://github.com/oneilltomhq/three-rs/blob/main/web/README.md)
for how to build and serve the shell, and [issue #128](https://github.com/oneilltomhq/three-rs/issues/128)
for where that is going. The table's `browser` column is CI's `web-gate` job:
the same example in headless Chrome on software WebGPU, graded against the
same screenshots at the same threshold (see
[Grading in the browser](https://github.com/oneilltomhq/three-rs/blob/main/web/README.md#grading-in-the-browser)).

The last 49 rows were measured on Apple M4 Metal in a development
build. Their frame times are local observations and use a different GPU
and build profile from the earlier rows. The
[verification notes](docs/verification.md#four-webgpu-scenes) describe
the controls for the new material and animation tests.

| Three example | different pixels (of 100000) | steady frame (ms) | draw calls | triangles | browser |
|---|---|---|---|---|---|
| webgpu_depth_texture | 0 | 11.0 | 43 | 671746 | yes |
| webgpu_instance_mesh | 60 (Three itself scores 60 against the same JPEG) | 9.3 | 2 | 967001 | yes |
| webgpu_materials_basic | 0 | 16.1 | 118 | 113345 | yes |
| webgpu_rtt | 1 | 2.3 | 3 | 14 | yes |
| webgpu_lights_phong | 31 | 4.3 | 5 | 62001 | yes |
| webgpu_morphtargets | 0 | 2.8 | 2 | 12289 | yes |
| webgpu_shadowmap | 7 | 7.7 | 19 | 39399 | yes |
| webgpu_lights_physical | 4 | 4.2 | 11 | 4267 | yes |
| webgpu_postprocessing_masking | 18 | 1.0 | 3 | 1037 | yes |
| webgpu_tsl_galaxy | 40 | 5.3 | 2 | 40001 | yes |
| webgpu_skinning | 6 | 3.0 | 3 | 30091 | yes |
| webgpu_mesh_batch | 0 | 2.5 | 454 | 44341 | yes |
| webgpu_postprocessing_radial_blur | 7 | 3.9 | 2 | 401 | yes |
| webgpu_materials | 44 | 7.3 | 19 | 350065 | yes |
| webgpu_postprocessing_ssaa | 0 | 11.9 | 17 | 2119689 | yes |
| webgpu_pmrem_cubemap | 31 | 8.2 | 32 | 243905 | yes |
| webgpu_postprocessing_bloom_selective | 1 | 16.5 | 63 | 256013 | yes |
| webgpu_compute_points | 4 (see below) | 10.7 | 2 | 1 + 300000 points | yes |
| webgpu_lines_fat | 0 | 3.8 | 6 | 11191 | yes |
| webgpu_lines_fat_raycasting | 57 | 1.7 | 2 | 901 | yes |
| webgpu_pmrem_test | 0 | 6.1 | 35 | 67457 | yes |
| webgpu_postprocessing_difference | 13 | 1.5 | 2 | 13 | yes |
| webgpu_postprocessing_direct | 21 | 4.9 | 93 | 4192 | yes |
| webgpu_furnace_test | 0 | 7.1 | 122 | 116161 | yes |
| webgpu_postprocessing_anamorphic | 2 | 8.1 | 16 | 398798 | yes |
| webgpu_pmrem_scene | 0 | 3.8 | 9 | 58433 | yes |
| webgpu_postprocessing_bloom | 0 | 8.6 | 19 | 52085 | yes |
| webgpu_materials_envmaps | 0 | 2.1 | 3 | 7105 | yes |
| webgpu_materials_cubemap_mipmaps | 1 | 2.6 | 3 | 65025 | yes |
| webgpu_postprocessing_bloom_emissive | 0 | 5.1 | 15 | 17449 | yes |
| webgpu_instance_uniform | 13 | 6.0 | 14 | 247105 | yes |
| webgpu_tsl_interoperability | 0 | 2.2 | 2 | 4 | yes |
| webgpu_pmrem_equirectangular | 0 | 5.9 | 32 | 243905 | yes |
| webgpu_postprocessing_ca | 0 | 3.4 | 23 | 5658 (+ 42 lines) | yes |
| webgpu_loader_gltf | 22 | 1.9 | 3 | 17437 | yes |
| webgpu_mrt | 10 | 2.8 | 3 | 17437 | yes |
| webgpu_custom_fog_background | 7 | 2.0 | 2 | 15453 | yes |
| webgpu_loader_gltf_sheen | 28 | 3.1 | 6 | 41921 | yes |
| webgpu_deferred | 0 | 2.8 | 25 | 26378 | yes |
| webgpu_loader_gltf_anisotropy | 94 | 3.2 | 5 | 12188 | yes |
| webgpu_loader_gltf_transmission | 6 | 2.9 | 6 | 26433 | yes |
| webgpu_materials_texture_manualmipmap | 81 | 2.5 | 11 | 19 | yes |
| webgpu_tsl_vfx_flames | 31 | 5.4 | 5 | 9 | yes |
| webgpu_procedural_texture | 0 | 3.2 | 5 | 6 | yes |
| webgpu_postprocessing_sobel | 0 | 2.8 | 3 | 91218 | yes |
| webgpu_postprocessing_transition | 0 | 1.4 | 2 | 40001 | yes |
| webgpu_tsl_raging_sea | 12 | 10.5 | 2 | 131073 | yes |
| webgpu_tsl_angular_slicing | 4 | 3.3 | 9 | 45397 | yes |
| webgpu_textures_2d-array_compressed | 0 | 6.1 | 1 | 2 | yes |
| webgpu_compute_texture | 0 | 1.2 | 2 | 3 | yes |
| webgpu_volume_perlin | 23 | 5.2 | 2 | 13 | yes |
| webgpu_shadowmap_vsm | 0 | 4.5 | 22 | 10419 | yes |
| webgpu_shadowmap_pointlight | 63 (Three itself scores 63 against the same JPEG) | 5.0 | 20 | 7421 | yes |
| webgpu_struct_drawindirect | 0 (see below) | 1.3 | 2 | 100001 (drawn indirect) | yes |
| webgpu_particles | 0 (see below) | 5.8 | 4 | 6001 (+ 82 lines; the fire's 2000 drawn indirect) | yes |
| webgpu_clearcoat | 4 | 2.7 | 6 | 17857 | yes |
| webgpu_modifier_curve | 3 (Three itself scores 3 against the same JPEG) | 1.3 | 7 | 34753 (+ 50 lines) | yes |
| webgpu_camera_array | 20 | 4.0 | 73 | 4808 | yes |
| webgpu_sprites | 0 | 13.8 | 201 | 401 | yes |
| webgpu_instance_sprites | 32 | 1.0 | 2 | 20001 | yes |
| webgpu_materials_toon | 0 | 58.9 | 438 | 421985 | yes |
| webgpu_occlusion | 0 | 1.9 | 3 | 963 | yes |
| webgpu_fog_height | 0 | 2.8 | 3 | 3185 | yes |
| webgpu_shadowmap_opacity | 9 | 6.0 | 6 | 408644 | yes |
| webgpu_multiple_rendertargets | 22 | 2.2 | 2 | 8193 | yes |
| webgpu_multiple_rendertargets_readback | 22 | 2.4 | 3 | 8194 | yes |
| webgpu_texturegrad | 0 | 2.2 | 4 | 6 | yes |
| webgpu_texturegather | 16 | 1.8 | 4 | 6 | yes |
| webgpu_postprocessing_fxaa | 56 (Three itself scores 56 against the same JPEG) | 4.0 | 3 | 402 | yes |
| webgpu_lights_selective | 9 (Three itself scores 9 against the same JPEG) | 4.6 | 5 | 62001 | yes |
| webgpu_loader_gltf_compressed | 4 | 6.1 | 3 | 332259 | yes |
| webgpu_equirectangular | 0 | 3.6 | 2 | 1985 | yes |
| webgpu_skinning_points | 44 | 7.5 | 2 | 32681 (16340 point quads) | yes |
| webgpu_instance_points | 16 | 21.5 | 6 | 3011 (256 point quads, drawn twice) | yes |
| webgpu_textures_partialupdate | 0 | 9.3 | 2 | 3 | yes |
| webgpu_layers | 76 (Three itself scores 76 against the same JPEG) | 3.5 | 5 | 16985 | yes |
| webgpu_loader_gltf_diffuse_roughness | 0 | 8.6 | 26 | 75713 | yes |
| webgpu_cubemap_mix | 1 | 6.4 | 3 | 17437 | yes |
| webgpu_mirror | 22 | 6.4 | 40 | 6269 | yes |
| webgpu_tsl_halftone | 93 (Three itself scores 93 against the same JPEG) | 3.1 | 4 | 44363 | yes |
| webgpu_tsl_earth | 0 | 2.6 | 3 | 16129 | yes |
| webgpu_lightprobe | 2 | 1.3 | 4 | 6913 | yes |
| webgpu_lightprobe_cubecamera | 0 | 1.6 | 3 | 2945 | yes |
| webgpu_sky | 0 | 5.8 | 3 | 3981 | yes |
| webgpu_backdrop | 23 (Three itself scores 23 against the same JPEG) | 6.1 | 11 | 37771 | yes |
| webgpu_postprocessing_motion_blur | 5 | 6.2 | 9 | 100553 | yes |
| webgpu_display_stereo | 0 | 4.6 | 5 | 963969 | yes |
| webgpu_ocean | 0 | 4.5 | 19 | 75 | yes |
| webgpu_postprocessing_godrays | 3 | 12.1 | 54 | 9234 | yes |
| webgpu_postprocessing_lensflare | 0 | 3.3 | 29 | 55534 | yes |
| webgpu_postprocessing_dof_basic | 5 | 7.1 | 42 | 33694 | yes |
| webgpu_postprocessing_ssr | 4 | 10.2 | 17 | 22888 | yes |
| webgpu_postprocessing_3dlut | 0 | 1.9 | 4 | 5705 | yes |
| webgpu_postprocessing_outline | 15 (Three itself scores 15 against the same JPEG) | 4.1 | 46 | 96243 | yes |
| webgpu_oit | 0 | 2.2 | 12 | 12045 | yes |
| webgpu_clipping | 17 | 4.5 | 5 | 11403 | yes |
| webgpu_clipping_stencil | 0 | 6.0 | 9 | 132007 | yes |
| webgpu_loader_gltf_iridescence | 0 | 5.2 | 5 | 20851 | yes |
| webgpu_materials_transmission | 16 | 6.3 | 4 | 9921 | yes |
| webgpu_portal | 77 | 24.9 | 9 | 53085 (and 147336 wireframe lines) | yes |
| webgpu_lines_fat_wireframe | 58 | 3.3 | 6 | 3427 | yes |
| webgpu_textures_2d-array | 0 | 4.9 | 2 | 3 | yes |
| webgpu_loader_gltf_dispersion | 0 | 5.6 | 29 | 53812 | yes |
| webgpu_materials_lightmap | 0 | 1.8 | 5 | 923 | yes |
| webgpu_materials_displacementmap | 0 | 2.2 | 2 | 8885 | yes |
| webgpu_parallax_uv | 4 | 2.5 | 3 | 2049 | yes |
| webgpu_morphtargets_face | 1 | 1.9 | 5 | 8043 | yes |
| webgpu_tonemapping | 2 | 5.8 | 7 | 297585 | yes |
| webgpu_volume_cloud | 0 | 2.9 | 3 | 973 | yes |
| webgpu_materials_envmaps_groundprojected | 0 | 13.2 | 54 | 364571 | yes |
| webgpu_mrt_mask | 10 | 8.4 | 9 | 33933 | yes |
| webgpu_water | 5 | 7.5 | 29 | 48560 | yes |
| webgpu_postprocessing_ao | 29 | 14.3 | 95 | 381491 | yes |
| webgpu_postprocessing_sss | 18 | 4.4 | 9 | 1281415 | yes |
| webgpu_sandbox | 51 | 1.3 | 7 | 8081 + 1000 points + 4 lines | yes |
| webgpu_backdrop_area | 0 | 3.2 | 6 | 30127 | yes |
| webgpu_cubemap_adjustments | 32 | 1.7 | 5 | 25373 | yes |
| webgpu_compute_geometry | 0 | 1.4 | 3 | 19669 | yes |
| webgpu_tsl_vfx_tornado | 38 | 3.4 | 18 | 3215 | yes |
| webgpu_compute_texture_3d | 0 | 3.5 | 3 | 973 | yes |
| webgpu_shadow_contact | 3 | 2.1 | 6 | 12325 | yes |
| webgpu_lights_spotlight | 1 | 1.4 | 4 | 200003 | yes |
| webgpu_reflection_roughness | 0 | 2.7 | 6 | 4005 | yes |
| webgpu_reflection_blurred | 84 | 4.2 | 8 | 60197 | yes |
| webgpu_shadowmap_csm | 0 | 23.8 | 82 | 1089 | yes |
| webgpu_reflection | 0 | 2.4 | 10 | 500783 | yes |
| webgpu_shadowmap_array | 0 | 7.7 | 90 | 85345 | yes |
| webgpu_backdrop_water | 10 | 7.3 | 43 | 69539 | yes |
| webgpu_particles_soft | 0 | 3.0 | 4 | 100103 | yes |
| webgpu_postprocessing_fog | 0 | 1.9 | 5 | 200004 | yes |
| webgpu_compute_particles_snow | 6 | 6.5 | 4 | 20595 | yes |
| webgpu_compute_particles_rain | 8 | 3.7 | 6 | 200982 | yes |
| webgpu_lights_dynamic | 0 | 10.9 | 71 | 1917411 | yes |
| webgpu_lights_ies_spotlight | 0 | 2.3 | 6 | 51 | yes |
| webgpu_lights_sunlight | 0 | 2.4 | 5 | 2175 | yes |
| webgpu_tsl_procedural_terrain | 0 | 5.8 | 5 | 1001987 | yes |
| webgpu_lightprobes | 0 | 3.0 | 13 | 4029 | yes |
| webgpu_lightprobes_complex | 0 | 10.4 | 102 | 15287 | yes |
| webgpu_compute_water | 0 | 8.7 | 6 | 487797 | yes |
| webgpu_tsl_wood | 45 | 14.4 | 58 | 273377 | yes |
| webgpu_custom_fog_scattering | 0 | 3.3 | 16 | 938263 | yes |
| webgpu_cubemap_dynamic | 0 | 27.5 | 5 | 7713 | yes |
| webgpu_skinning_instancing | 29 | 4.5 | 5 | 843185 | yes |
| webgpu_generator_building | 2 | 1.8 | 5 | 65099 | yes |
| webgpu_animation_retargeting | 12 | 2.5 | 10 | 82945 | yes |
| webgpu_caustics | 0 | 4.4 | 5 | 12639 | yes |
| webgpu_volume_caustics | 14 | 8.4 | 19 | 16875 | yes |
| webgpu_animation_retargeting_readyplayer | 5 | 4.8 | 23 | 130593 | yes |
| webgpu_geometry_loft | 0 | 11.9 | 106 | 449749 | yes |
| webgpu_lensflares | 15 | 11.3 | 126 | 1501 | yes |
| webgpu_lights_clustered | 76 | 4.5 | 8 | 856836 | yes |
| webgpu_materials_retroreflection | 0 | 7.3 | 55 | 11667 | yes |
| webgpu_materials_sss | 31 | 1.4 | 4 | 30563 | yes |
| webgpu_gaussian_splat | 0 | 6.9 | 3 | 390200 | yes |
| webgpu_sculpt | 0 | 0.8 | 2 | 52021 | yes |

`webgpu_compute_points` is graded like the rest and its 4 pixels mean less
than the rest: its frame is black apart from a 2x2 block at the centre, so
Three's comparator would pass it at 0.0% even if the compute passes never ran.
That rung is gated on the WGSL its kernels compile to and on reading the
storage buffers back — `docs/rung12-progress.md` says why and what the tests
assert.

`webgpu_struct_drawindirect` and `webgpu_particles` are the same kind of
green. three's page draws before it dispatches the kernels that fill the
indirect buffer, so the graded frame of the first is the clear colour; at the
grader's pinned time every sprite of the second has zero opacity, so its frame
is the grid. Both are gated on their shaders against three's own dump
(`tests/nodes_compute_indirect_wgsl.rs`) and on what the GPU draws a frame or
a moment later (`tests/renderer_compute_indirect.rs`); the notes say what each
asserts. The triangle counts are the CPU-side counts `renderer.info()` records
for an indirect draw, as three's does, not what the GPU was told to draw.

The native viewer also includes pages outside the browser suite. Four
examples have no reference test yet. Others have opt-in comparisons where
the original JavaScript also misses the stored image. The [full list of
52 opt-in tests](docs/parity.md#pages) records each discrepancy. The
[device comparison](docs/verification.md#six-graded-scenes-and-two-controls)
shows how a visually identical result can miss the JPEG.

| example | why it has no grade |
|---|---|
| [`webgpu_lights_pointlights`](examples/webgpu_lights_pointlights.rs) | Rust and Three miss the same 208 pixels on M4. A separate test measures how each light deforms the mesh. |
| [`webgpu_centroid_sampling`](examples/webgpu_centroid_sampling.rs) | Both [rendered grids](docs/verification.md#centroid-sampling) match Three.js on M4. The text above them differs. |
| [`webgpu_compute_sort_bitonic`](examples/webgpu_compute_sort_bitonic.rs) | Both GPU sorts finish and restart. [The first steps match](docs/verification.md#gpu-bitonic-sort), but the timers can advance before the screenshot. |
| [`webgpu_compute_particles`](examples/webgpu_compute_particles.rs) | Both miss the same 464 pixels on M4. GPU buffer tests check gravity, bounce and pointer hits. |
| [`webgpu_postprocessing_traa`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_traa.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_traa-progress.md) | in three's e2e exception list (`test/e2e/puppeteer.js`, "Black screen"). It is gated instead on its resolve shader against three's dump and on `tests/traa_frames.rs` |
| [`webgpu_postprocessing_ssgi`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_ssgi.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_ssgi-progress.md) | in three's e2e exception list (`test/e2e/puppeteer.js`, "Black screen"). It is gated instead on its SSGI, composite and TRAA shaders against three's dump and on `tests/ssgi_frames.rs` |
| [`webgpu_postprocessing_dof`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_dof.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_dof-progress.md) | in three's e2e exception list (`test/e2e/puppeteer.js`, "Black screen"). It is gated instead on each of `DepthOfFieldNode`'s seven distinct quad shaders against three's dump (`dof_*` in `tests/nodes_display_wgsl.rs`) |
| [`webgpu_postprocessing_retro`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_retro.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_retro-progress.md) | three.js scores 1.5% against its own reference here, over the 0.1% limit, and the port scores the same 1503 pixels. It is gated instead on its two post-processing shaders against three's dump and on `tests/retro_frames.rs` |
| [`webgpu_postprocessing_ssr_denoise`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_postprocessing_ssr_denoise.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_ssr_denoise-progress.md) | in three's e2e exception list (`test/e2e/puppeteer.js`, "Need more time to render"). It is gated instead on its scene material, SSR, denoise, grading and sharpen shaders against three's dump and on `tests/ssr_denoise_frames.rs` |
| [`webgpu_upscaling_taau`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_upscaling_taau.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_upscaling_taau-progress.md) | three.js scores 0.5% against its own reference here (540 pixels), over the 0.1% limit, and the port scores 539. It is gated instead on its seed and resolve shaders against three's dump and on `tests/taau_frames.rs` |
| [`webgpu_upscaling_fsr1`](https://github.com/oneilltomhq/three-rs/blob/main/examples/webgpu_upscaling_fsr1.rs) · [notes](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_upscaling_fsr1-progress.md) | three.js scores 0.7% against its own reference here, over the 0.1% limit, and the port scores 698 pixels to three's 703. It is gated instead on its EASU and RCAS shaders against three's dump and on `tests/fsr1_frames.rs` |

Measured on Intel Iris Xe, Mesa 25.3.6, Fedora 43, against three.js 5f610f5
(past r186, for the cube PMREM of 2f80402; the pin becomes the r187 tag once
upstream tags it).
Other GPUs and drivers will land somewhere else on the pass threshold; the
threshold is Three's own (0.1% of pixels).

The steady frame is the whole cost of a frame once the first has built and
uploaded everything — the example's `animate()` through to the GPU finishing
it, at 800x500, mean of 30 frames after a 10-frame warm-up in a release build
(`viewer <example> --headless --frames 40`, below). The same machine caveat
applies. The e2e grader renders three more frames after the graded one and
fails a rung whose steady frame is over a ceiling set well above these
(`STEADY_FRAME_CEILING` in `tests/e2e/main.rs`), so a per-frame cost the single
graded frame cannot see fails the ladder.

The last two columns are `renderer.info()` for the whole graded frame — draw
calls and the triangles they drew, instancing multiplied in (`webgpu_rtt`'s 14
is a cube and two full-screen quads; `webgpu_instance_mesh`'s million is one
instanced draw). Unlike the time, these are exact: the same grader asserts
that frames two and three of every rung compile, build and upload *nothing*,
as an equality, which is what catches a regression that re-uploads a live
geometry every frame while staying well under a time ceiling. `Info` has the
rest of the counts (pipelines, geometries, attribute buffers, textures, and
the resident totals).

## Building

(For how to contribute, what is in scope, and the gates a change has to pass,
see `CONTRIBUTING.md`.)

Requires a Rust toolchain (1.90 or newer) and a Vulkan driver, or Metal on
macOS. `wgpu` comes
from crates.io, pinned to `30.0.1` in `Cargo.toml`; nothing else is unusual.

### wgpu versions

wgpu types are part of the public API (a caller-owned `Device` and `Queue`,
external textures), so an application that uses wgpu directly must use the
same wgpu major version as three-rs, or it builds two copies that cannot
exchange values. Each three-rs minor release tracks one wgpu major: 0.1, 0.2 and
0.3 are on wgpu 30. Moving to a new wgpu major is a breaking change, so it
comes in the next minor release (0.3 to 0.4), never in a patch release.

```sh
cargo build --release
cargo test -p sdf-text --lib                # sdf-text unit tests; no GPU
cargo test -p three-rs --lib                # three-rs unit tests; no GPU
```

The rest of `cargo test --workspace` needs a GPU (the renderer tests and the
SDF text gates) and, for the e2e grader, the three.js checkout described
next. The e2e tests serialise themselves on the one GPU; no `--test-threads`
flag is needed for them, but `sdf-text`'s three GPU gates still want
`-- --test-threads=1`.

### The viewer

```sh
cargo run --release --bin viewer -- --list
cargo run --release --bin viewer -- webgpu_lights_physical
cargo run --release --bin viewer -- 8                        # the same, by key
cargo run --release --bin viewer -- shadowmap --headless --frames 40
```

Opens the named example in a window (winit, tested on Wayland). Every graded
example is there, along with `webgpu_compute_particles`,
`webgpu_lights_pointlights`, `webgpu_postprocessing_traa`,
`webgpu_postprocessing_ssgi`,
`webgpu_postprocessing_dof`, `webgpu_postprocessing_ssr_denoise`,
`webgpu_postprocessing_smaa`, `webgpu_postprocessing_pixel`,
`webgpu_postprocessing_retro`, `webgpu_upscaling_taau` and
`webgpu_upscaling_fsr1`. The last five are ported but their e2e tests are `#[ignore]`d, because three itself fails
their references on this machine; their
[smaa](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_smaa-progress.md),
[pixel](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_pixel-progress.md),
[retro](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_postprocessing_retro-progress.md)
[taau](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_upscaling_taau-progress.md)
and [fsr1](https://github.com/oneilltomhq/three-rs/blob/main/docs/webgpu_upscaling_fsr1-progress.md)
notes have the numbers. Each one animates, orbits, dollies and pans through
its *own* `animate()`, `resize()` and `OrbitControls` — the viewer drives the
example, it does not restate it. `--list` prints the examples with their keys,
and a key stands in for the name on the command line; in the window, `[` and
`]` step to the previous and next example, because most of them do not fit in
the 36 single keys a keyboard has. The window prints one line a second with
the frame rate and the steady-state render time (mean and max over the last
60 frames, after a 10-frame warm-up):

```text
webgpu_lights_phong — 1000x625 — 59.9 fps — render mean 1.61 ms max 1.79 ms (last 60 frames, after 10 warm-up)
```

`--headless --frames N` renders N frames with no window and reports the same
numbers for the whole frame, CPU and GPU, which is how the table above was
measured; add `--screenshot out.png` to keep the last frame. It also writes
`target/e2e/<example>/strip.png`: three more frames tiled left to right at
1:1, each with its draw calls and its build counts in the gutter under it, so
the count ladder sits beside the time one. The e2e harness writes the same
strip per rung (`steady-strip.png`) and one for the geometry-mutation case.

The viewer embeds an asset list for all 200 viewer scenes so it can report a missing
file before opening the GPU. After changing a scene, refresh the browser
manifests first for graded examples. The following command reuses those
manifests and traces the remaining examples on the GPU.

```sh
cargo test --locked --bin viewer generate_viewer_assets -- --ignored --test-threads=1
cp target/viewer_assets.json src/bin/viewer_assets.json
cargo test --locked --bin viewer --test viewer_cli
```

### Addons

three.js keeps its controls, loaders and helpers out of core, in
`examples/jsm/` — exported as `three/addons/*`, importing from `three` like any
user, and without core's stability promise. `addons/` is the same tier here:
workspace crates that depend on `three-rs` and are not ports of anything in
three.js' `src/`.

`three_rs::addons::controls::OrbitControls` is the exception to that rule, and
it is in the root crate rather than a workspace one: most of the graded pages
create an `OrbitControls`, and an example pulled in by `#[path]` cannot reach a
crate that depends on `three-rs`. It is a port of
`examples/jsm/controls/OrbitControls.js` — the same state, the same defaults,
the same `update()` — but input-agnostic: it takes `pointer_down`,
`pointer_move`, `pointer_up`, `wheel` and `key` as plain values, so the same
controls serve a winit window, a DOM canvas and a test. It is graded the way
everything else here is, against the original: `tools/orbit_controls_reference.mjs`
runs the JS class under node over twelve scripted scenarios and prints the
camera it ends with, and `tests/addons_orbit_controls.rs` replays the same
scenarios and asserts every number to 1e-9. `FirstPersonControls`,
`FlyControls` and `TransformControls` (the translate/rotate/scale gizmo) sit
beside it in the same module and are graded the same way;
`docs/controls.md` describes all four.

`addons/controls/` is a different addon: `three-rs-controls`, a `MapControls` in the spirit of
three.js' addon of that name, over a `Ground` — a sphere whose north pole is the
world origin, so `R = 1e7` is a plane and a small R a planet, with no separate
case. The orbit target is a point *on* the ground, the camera never rolls —
`up` is the ground normal — and every field is damped with `smooth_damp`, a port
of camera-controls' `smoothDamp`.

`cargo run --release -p three-rs-controls --bin heli` is the demo, with its key
map on screen: **left-drag** grabs the ground,
**right-drag** (or **ctrl**-drag) orbits, the **wheel** zooms to the pointer,
the **arrows** pan, **[** **]** curl the ground and **P** flattens it, **Home**
resets, **Tab** is the overview (click a pane to drop onto it), **Esc** quits.

```sh
cargo run --release -p three-rs-controls --bin heli -- \
    --headless addons/controls/shots/heli-sphere-high.png \
    --radius 300 --pose 0,0,800,0,20 [--overview] [--size 1600x1000] [--no-legend]
```

### Running the examples and the e2e grader

Examples with external assets load their textures and models from Three's own `examples/`
directory, and the grader reads Three's reference screenshots and runs its
comparator under node. So they need a three.js checkout:

```sh
git clone https://github.com/mrdoob/three.js ~/src/vendor/three.js
git -C ~/src/vendor/three.js checkout 5f610f5   # the r187 tag, once upstream tags it
(cd ~/src/vendor/three.js && npm ci)
export THREE_JS_DIR=~/src/vendor/three.js     # this is the default location
cargo test --test e2e -- --nocapture
```

Each e2e test writes `actual.png`, the reference, and a diff strip under
`target/e2e/<example>/`. The grader is unmodified; `rung0/grader-flags.patch`
is only needed to run Three's *own* Chrome-based e2e suite on Linux with a
real Vulkan adapter, which is how the reference numbers were calibrated
(`rung0/RUNG0.md`). `docs/grader.md` says what the grader reproduces and
what a pass means.

The `sdf-text` treemap tests also need `flare.json`. To fetch just that
[public dataset](https://observablehq.com/@d3/treemap/2) and check its SHA-256
without cloning d3-gallery, run these commands from the repository root.

```sh
node tools/prepare-treemap.mjs
export D3_GALLERY_DIR="$PWD/target/d3-gallery"
cargo test --locked -p sdf-text --test d3_treemap_labels -- --test-threads=1
```

You can also point the tests at existing checkouts.

| env var | default | needed by |
|---|---|---|
| `D3_GALLERY_DIR` | `~/src/vendor/d3-gallery` | `sdf-text`'s `d3_treemap_labels` example (its `flare.json`) |
| `D3_THREE_DIR` | `~/src/projects/d3-three/main` | the image comparison in `sdf-text`'s `tests/d3_treemap_labels.rs` (its `examples/screenshots/d3_treemap.jpg`) |

Tests that need a checkout that is missing fail on the open with the path
they looked for. The one exception is `D3_THREE_DIR`: d3-three is not public
yet, so without it that test prints the path it looked for and skips only the
image comparison.

## Layout

```
src/            the three-rs crate, mirroring three.js's src/ tree
  math core cameras geometries lights loaders materials objects textures animation
  nodes/        TSL nodes and the WGSL NodeBuilder
  renderer/     the wgpu backend: pipelines, bindings, passes, shadows, present
  bin/viewer.rs
examples/       one file per ported Three example, also compiled into tests/e2e
tests/          Three's QUnit tests ported per module, plus the e2e harness
sdf-text/       workspace crate: SDF text and BatchedText, with its examples and gates
addons/         workspace crates in the role of three.js' examples/jsm: not ports
  controls/     three-rs-controls — the map camera, its ground, and the heli demo
docs/           design notes per subsystem and per-example progress logs
rung0/          how the grader was calibrated
tools/          dump-webgpu.mjs, the rung dump hook (see docs/dumping.md)
```

`ARCHITECTURE.md` is the map: one frame through the code, and which note
explains each part. Of the notes, `docs/nodes.md` and `docs/scene-graph.md`
are the two to read first: how the node system maps onto Three's, and how the
`Rc<RefCell<Object3D>>` scene graph replaces Three's prototype tree.
`docs/dumping.md` says how a rung captures the WGSL and GPU descriptors it
ports against.

## How it was built

Example by example. Each "rung" takes one Three example, dumps the WGSL Three
generates for it (`tools/dump-webgpu.mjs`; see `docs/dumping.md`), ports whatever the example needs until the generated WGSL
matches and the grader passes, then merges. The port was directed and largely
written by Claude agents with the pixel diff as the ground truth; the
per-rung progress notes in `docs/` record what each rung found, including the
places where Three's own output was reproduced bug-for-bug and the places
where it deliberately was not.

## License

MIT, in `LICENSE`. The portions translated from three.js are under three.js'
own MIT licence, in `LICENSE-three.js`.
