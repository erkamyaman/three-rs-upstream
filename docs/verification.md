# Comparing three-rs with Three.js

A passing replay means that the selected Rust functions returned the recorded
JavaScript values on these inputs. It says nothing about the rest of the
1,317-export inventory, the renderer, or future inputs. For images, use the
[official grader](grader.md) and the [Metal comparison](metal.md).

## Count the pages

Run `node tools/verify/pages.mjs` with `THREE_JS_DIR` pointing to the
pinned Git checkout. The JSON lists each upstream WebGPU page once.
It checks the graded list against the web manifests, gallery thumbnails and browser menu,
and the graded and ignored pages against the native test names.

| Category | Pages | Meaning |
| --- | ---: | --- |
| Graded | 155 | In the default image tests. A particular device can still fail. |
| Ignored | 56 | An opt-in reference comparison exists. |
| Excluded | 16 | The page needs a different test, for example XR or a benchmark. |
| Ungraded | 4 | A matching Rust example exists without a reference test. |
| Missing | 0 | No Rust example file of that name. Individual APIs may already work. |

### What the four ungraded scenes show

On the same M4 and Chrome as [the Metal comparison](metal.md), the
following exploratory runs used the pinned JPEG and fresh frames at
time zero. Each count is out of 100,000 scaled pixels, with the original
0.1 pixel threshold. A passing pair has fewer than 100 misses.

| Postprocessing example | Rust vs JPEG | Three vs JPEG | Rust vs Three |
| --- | ---: | ---: | ---: |
| `dof` | 0 | 17,080 | 17,683 |
| `ssgi` | 21,441 | 21,335 | 11 |
| `ssr_denoise` | 2,679 | 2,619 | 303 |
| `traa` | 4,220 | 4,222 | 0 |

The TRAA page matches the local JavaScript at the comparison threshold.
Both implementations still miss the stored JPEG. In `dof`, the
first JS frame uses a 1 × 1 target and the Rust scene updates its input
before choosing a size. A second JS frame at the same clock value passed
both comparisons with zero pixels above tolerance. 13,969 pixels still
differed at zero tolerance. See the [two-frame diagnostic](dumping.md#compare-the-first-two-frames).
A settled frame cannot replace the first frame in a grade.

## Reproduce the comparison

Use the [pinned three.js checkout](../README.md#building), Node 24, Rust 1.97 or
newer with rustfmt and Clippy, and
[Rust Anything](https://github.com/erkamyaman/rust-anything) with the
`contract` command. The check builds a local N-API adapter. It requires
no GPU, npm installation in three.js, subscription or hosted service.

```sh
# Use a trusted local checkout. For the M4 experiment below use revision da293894.
export RUST_ANYTHING_DIR=/absolute/path/to/rust-anything
(cd "$RUST_ANYTHING_DIR" && cargo build --locked)
export RUST_ANYTHING="$RUST_ANYTHING_DIR/target/debug/rust-anything"
export THREE_JS_DIR="$HOME/src/vendor/three.js"
tools/verify/run.sh
```

The script checks three.js commit `5f610f5` and copies five unchanged JS
files into a new directory under `target/verify-*/`. The [adapter](../tools/verify/sample.js)
calls the upstream `BezierInterpolant` with a unit time interval and two
control points. Its constructor takes plain arrays, so the sampler uses JS
Number precision. Fourteen deterministic `MathUtils` exports are checked
directly. The random helpers, UUIDs, quaternion mutation and typed-array
conversions are outside this comparison.

Each run saves three reports in the printed directory.

| File | What to check |
| --- | --- |
| `original.json` | Digest and export list recorded before building the port. The script also checks that every explicit input survived and every call returned. |
| `math-gate.json` | The gate on the four production source files for math, interval search, linear fallback and Bézier interpolation, with a minimal module tree. Includes held-out inputs. |
| `full-replay.json` | The same adapter rebuilt against this workspace's complete `three-rs` crate, replayed against the original digest. |

Running the static gate on the entire dependency also scans the renderer,
examples in nested crates and the Node image grader. It flags size, file
access and subprocesses. The isolated gate and full replay answer different
questions. The full library has no passing static gate here.

## Check state, geometry and texture sizes

Run the second adapter from the same checkout with the environment above.

```sh
tools/verify/native/run.sh
```

This adapter reads the pinned sources from Git. It records calls before
building the native bridge against the full crate. A local Rust Anything
6.1.0 build matched 6,383 calls across 16
probes on the M4, including 1,185 explicit
inputs. The earlier 4,812 calls use a separate recording. Keep both reports
when comparing revisions. A Rust edit during a build can invalidate a
replay. Rebuild the bridge after the edit and retain the original digest.

- The dispatch probe captures the command Three's WebGPU backend sends
  to a recording pass encoder. The 120 explicit cases cover five workgroup
  shapes and two device limits. They include the last invocation in a row
  and the first invocation in the next row. The [cloud test](#compute-generated-clouds)
  separately reads back data from the GPU.
- The varying probe sends all 25 ordered pairs of sampling modes to
  Three's WGSL builder and the Rust node builder. It compares both
  fragment input declarations, including locations and types, after
  removing whitespace. The GPU tests exercise the vertex stage too.
- The bitonic probe records calls to the renderer made by Three's own
  `BitonicSort`. The 120 explicit pairs span 2 to 32,768 keys and 1 to 128
  requested lanes. The trace checks pass order, source buffers, counts and
  final alignment. The GPU tests below check the results. The package
  resolves `three/tsl` through its exports, so V8 observes two build files
  outside the static import walk. The pinned archive includes both.
- The sandbox probe turns an sRGB hex color into the four bytes a data
  texture receives. It checks every component value and four solid colors.
- Random probes feed both sides the same seeded draws. UUID checks compare
  byte order and version bits. They make no claim about entropy.
- The LOD probe compares two consecutive selections, every child's
  visibility and a separate distance lookup. The second selection depends
  on which child was visible in the first frame.
- The crease probe compares ordered Float32 words from both edge and
  wireframe buffers for folds and near-coincident vertices.
- Other probes check typed components, asset URL resolution and the byte
  length of eight texture formats. `cargo test --test extras_texture_utils`
  exercises a wider format and type matrix, including rejected values.

The adapter checks each explicit input by line number, function and
arguments, as well as the full list of functions. A generated call with the
same values cannot fill in for a missing explicit input. After recording,
run `node tools/verify/native/negative-controls.mjs target/native-XXXXXXXX`
with the directory printed by the script. The controls use temporary copies.

When using a Rust Anything build that supports `contract --expect-cases`,
set `THREE_EXPECT_CASES` to the reviewed 64-character lowercase portable
digest. For this recording the value was
`e5fc489818d7f6d5cfc444249a184c038479bce6799bf79ef39213dbb336519d`.
An empty or malformed pin fails before recording. Leave the variable
unset for 6.1.0. In both modes the full digest stays mandatory.

A Rust replay must match every result and keep the original digest. A
passing run does not measure unexecuted paths or prove rendering parity.

## Four WebGPU scenes

Use the same pinned checkout, with its Node dependencies installed.
The native tests call Three's existing comparator on the rendered image.
The browser command builds the web shell and runs the same four examples
through Chrome's software WebGPU adapter.

```sh
cargo test --locked -p three-rs --test e2e -- \
  webgpu_textures_2d_array webgpu_lines_fat_wireframe \
  webgpu_materials_lightmap webgpu_loader_gltf_dispersion --test-threads=1
web/build.sh
node tools/web_gate.mjs webgpu_textures_2d-array webgpu_lines_fat_wireframe \
  webgpu_materials_lightmap webgpu_loader_gltf_dispersion
```

The comparator requires fewer than 100 differing pixels at 400 × 250.
The browser column uses the percentage printed by the web gate, rounded
to two decimals.

| Scene | M4 Metal pixels over tolerance | Chrome 159 SwiftShader |
| --- | ---: | ---: |
| Wide wireframe with inset | 58 | 0.00% |
| Scalar data array, layer 54 at time zero | 0 | 0.00% |
| Phong light map | 0 | 0.00% |
| glTF dispersion | 0 | 0.03% |

The light map test also changes its intensity and requires the pixels to
change. The dispersion test disables the wavelength split on 20 prisms
after timing the normal render. This raised the mismatch count from zero
to 233 on Metal and failed the same reference as expected. The four tests
cover the rendered content. They do not exercise the browser inspector.

## Seven more scenes

Run the same seven names on the desktop and in the browser. Set
`RUST_MIN_STACK=16777216` when generating all viewer assets on macOS.

```sh
set -- webgpu_materials_displacementmap webgpu_parallax_uv \
  webgpu_morphtargets_face webgpu_tonemapping webgpu_volume_cloud \
  webgpu_materials_envmaps_groundprojected webgpu_mrt_mask
cargo test --locked -p three-rs --test e2e -- --exact "$@" --test-threads=1
web/build.sh
node tools/web_gate.mjs "$@"
```

| Scene | M4 Metal pixels over tolerance | Chrome 159 SwiftShader |
| --- | ---: | ---: |
| Displacement | 0 | 0.00% |
| Parallax UV | 4 | 0.00% |
| Facial animation | 1 | 0.00% |
| Tone mapping | 2 | 0.06% |
| Volume cloud | 0 | 0.00% |
| Ground projection | 0 | 0.03% |
| Multiple render target mask | 10 | 0.00% |

A first-frame match can miss a broken slider or a frozen model. The
tests change both parallax controls, cycle all seven tone maps, toggle
ground projection and compare a transparent cloud with a hidden mesh.
Removing displacement raised the mismatch from zero to 1,351. The
displacement example uses the original orthographic pose. Interactive
orbit controls still require a perspective camera.

FaceCap tests sample 52 weights at six times in the Rust and JavaScript
mixers. They also check deformed vertices and restoration after stopping.
Use `cargo test --locked --test gltf_meshopt` to repeat those comparisons.
The rendered scene checks that a later pose moves with the camera fixed.

The mask scene writes a linear offscreen color and a separate attachment
for the glow. Applying the display conversion to both the offscreen pass
and the final composite caused 9,059 differences on M4. The test also
removes both material overrides to verify that each glow disappears.

## Check the pool

The existing `webgpu_water` scene now has a native image test and web
manifest. On the M4, Rust missed 5 pixels and Three missed 6. Their
direct comparison missed zero at the standard threshold. Chrome on
SwiftShader reported 0.01%. Three skips the page during its automated
sweep because of its load time. The [pool notes](webgpu_water-progress.md)
include the earlier Vulkan run.

```sh
cargo test --locked -p three-rs --test e2e -- --exact webgpu_water
node tools/web_gate.mjs webgpu_water
```

The material attaches its mirror target on frame one. The reflected
geometry first draws on frame two, when the target has its world transform.
Frame three must create no new GPU resources. Changing the water tint must
change the rendered pixels without rebuilding the scene.

## Check the GPU blur

```sh
cargo test --locked --test e2e pingpong_blurs_the_previous_frame_and_defers_reseeding
cargo run --locked --example webgpu_compute_texture_pingpong
node tools/metal-parity.mjs webgpu_depth_texture webgpu_compute_texture_pingpong
```

The first command reads a 16 × 16 tile from both half-float textures on
five frames. For each interior texel it recomputes the mean of the center
and four diagonal neighbors, multiplies by 1.05 and checks the stored
result. It checks which texture the material displays and crosses a second
boundary on the reverse pass, when reseeding has to wait one frame.

The last command is an opt-in reference check. Expect exit 1 on the M4
described in [the Metal results](metal.md). Both implementations missed
11,169 pixels against the official JPEG. Neither the limits nor the
reference were changed. The scene stays outside the graded count.

## A green result that missed a bug

In a disposable build we made a wrong shortcut return `t` whenever the two
handles coincide and `0 < t < 1`. It passed all 4,308 initial calls. Only 33
of the 449 curve calls landed inside the segment. None of those 33 exercised
the shortcut.

The script adds 63 interior times for each of eight shapes. At
`t = 0.015625` and handles `[0, 1, 0, 1]`, Three returns
`0.5781250002259539`. The shortcut returns `0.015625`.

| Build tested locally | Mismatches in 4,812 recorded calls |
| --- | ---: |
| Always use linear interpolation | 542 |
| Swap time and value coordinates | 466 |
| Linearize coincident handles | 63 |
| Unchanged production implementation | 0 |

The local run had 4,809 distinct function and argument combinations. Of 953
curve calls, 537 sampled the interior. The math gate additionally compared
383 fresh and 592 perturbed inputs with seed 187. The comparison was exact.
These counts describe this run and can change with the CLI's generator.

## Reproduce the curve benchmark

On one Apple M4, Three.js sampled a curve in **107.64 ns**. Calling the
generated Rust bridge once per curve took **148.26 ns**. Sending 600 curves
in one custom N-API call took **80.28 ns per curve**, or **1.34×** the JS
throughput. These are medians of five trials. [See the setup and raw
trials](https://github.com/erkamyaman/rust-anything/blob/da2938941d623e5f0fda5e2384e9710f583497c4/docs/examples/three-rs/README.md).

The run used [three-rs `6b2b965`](https://github.com/erkamyaman/three-rs/commit/6b2b96501e5bd5c6db78f831cb86102bdad4530c),
three.js `5f610f5`, Node 24.22.3 and Rust
1.100.0. Use the Rust Anything checkout at `da293894` for the commands above
and below. After `tools/verify/run.sh` succeeds, copy its `Evidence in` path
into `VERIFY_DIR`. Only use trusted paths. The benchmark builds and runs
native code from the evidence directory.

```sh
export VERIFY_DIR="$PWD/target/verify-XXXXXXXX"  # replace with the printed path
node tools/verify/curve-bench.mjs --check "$RUST_ANYTHING_DIR" "$VERIFY_DIR"
node tools/verify/curve-bench.mjs "$RUST_ANYTHING_DIR" "$VERIFY_DIR" > "$VERIFY_DIR/timing.json"
```

`--check` compares the driver, lockfile, recording and adapters with the
hashes from the M4 run and reads the three verification reports. The recorder
writes the absolute input path into each explicit case. For this comparison
only, the script replaces that path with `inputs.jsonl` in memory. The
original recording and both contract digests stay untouched. It skips
compilation and timing. A different generator or file formatting can change
these hashes. The full command repeats the checks and builds the prototype
in a temporary directory. Inspect `median_ns_per_curve` and
`relative_speed_vs_js.packed_batch` in the JSON. A ratio above one means
the packed call beat JavaScript on your machine.

The driver keeps all 600 of the 953 curve calls with `0 ≤ t ≤ 1`, including
duplicates and endpoints. It checks all four paths against recorded outputs
with `Object.is` before and after timing. The batch path packs five numbers
per curve into a fresh `Float64Array`, evaluates the curves serially using
the isolated math modules and reads every result. Allocation, packing and
readback count toward the time. This measures one batch size. The renderer
and the full-library replay are separate experiments.

## Play a clip

Run `cargo run --locked --example bezier_clip` to play a one-second hop.
[The example](../examples/bezier_clip.rs) uses `SceneResolver` and
`AnimationMixer` to move a `Group` without opening a window. Halfway through,
the node reaches `(0.778953, 0.750000, 0.000000)`. At one second the loop
starts over. The five printed positions match the JS mixer to six decimals.

`AnimationClip::parse` reads interpolation mode `2303`. In each tangent
array, supply one `[time, value]` pair per key and component, flattened in
key order. The handle times are absolute. The track uses a linear fallback
when a tangent array is missing. A pair of arrays with incorrect lengths or
nonnumeric coordinates is an error.

```rust
use three_rs::animation::AnimationClip;

let clip = AnimationClip::parse(&serde_json::json!({
    "name": "ease", "fps": 30, "tracks": [{
        "name": ".weight", "type": "number", "interpolation": 2303,
        "times": [0, 30], "values": [0, 1],
        "settings": {
            "inTangents": [0, 0, 8, 1],
            "outTangents": [7, 0, 30, 1]
        }
    }]
})).unwrap();
let mut sampler = clip.tracks[0].create_interpolant(None).unwrap();
assert!((sampler.evaluate(0.5)[0] - 0.7789532807934993).abs() < 1e-12);
```

`cargo test -p three-rs --test animation_keyframe_track --test animation_animation_mixer bezier`
covers the clip boundary separately. Parsed Bézier keys and handles round
through `Float32Array` precision before and after conversion from frames.
The mixer test uses three independently timed channels and reverse seeks.

In three.js `5f610f5`, quaternion tracks inherit the component-wise Bézier
factory. Without handles, mode 2303 interpolates each component linearly.
The default quaternion interpolation (2301) still uses SLERP.

**Editing differs intentionally from the pinned JS revision.** This implementation
keeps handles aligned during trim, shift, subclip extraction and conversion
to additive animation for number, vector and color tracks. Quaternion
additive conversion transforms the keys only. Optimization preserves keys
with handles because equal
endpoints can still describe a moving curve. The JS editing methods can leave
old handle positions attached to new keys or discard such curves. The
sampling checks above do not claim equivalence for these editing operations.

## Six graded scenes and two controls

On the M4, the original AO and SSS pages install temporal callbacks inside
the first render. The animation clock has ticked once before that render.
Starting the clock and deferring jitter until the next frame reduced the
reference misses from 152 to 29 for AO and from 246 to 18 for SSS. A second
frame compared to JavaScript also passed for both pages.

The native columns count pixels out of 100,000. The fourth column counts
any RGB change, including changes below the grading threshold. The last
column compares the Wasm build in Chrome 159 on SwiftShader with each JPEG.

| WebGPU example | Rust and JS each vs JPEG | Rust vs JS | Any RGB change | Browser |
| --- | ---: | ---: | ---: | ---: |
| postprocessing_ao | 29 | 0 | 1,429 | 0.04% |
| postprocessing_sss | 18 | 0 | 5 | 0.05% |
| sandbox | 51 | 0 | 43 | 0.00% |
| backdrop_area | 0 | 0 | 7,861 | 0.00% |
| cubemap_adjustments | 32 | 0 | 1,012 | 0.04% |
| compute_geometry | 0 | 0 | 56 | 0.00% |
| lights_pointlights | 208 | 0 | 0 | outside web suite |
| compute_particles | 464 | 0 | 0 | outside web suite |

The last two JPEG tests remain opt-in. The default tests isolate the mesh
deformation from illumination, inspect all 200,000 particle positions after
a bounce and check which particles respond to a pointer hit. The geometry
test checks 9,279 vertex positions against a CPU spring model. The backdrop
and cubemap tests change material controls after taking the reference frame.
The sandbox checks the 1,000 points and four lines separately.

```sh
node tools/metal-parity.mjs webgpu_postprocessing_ao webgpu_postprocessing_sss \
  webgpu_sandbox webgpu_backdrop_area webgpu_cubemap_adjustments webgpu_compute_geometry
cargo test --locked -p three-rs --test e2e -- both_point_lights compute_particles_bounce
# These two comparisons deliberately report reference failures on the M4.
node tools/metal-parity.mjs webgpu_lights_pointlights webgpu_compute_particles
```

## Storage buffer and tornado

```sh
cargo test --locked --test renderer_storage_buffer --test tsl_vfx_tornado
cargo test --locked --test e2e webgpu_tsl_vfx_tornado
cargo test --locked --test e2e webgpu_storage_buffer -- --ignored
```

The last command is an opt-in comparison. On Apple M4 Metal the Rust
storage scene missed 864 of 100,000 pixels in the reference. Three.js
normally advances the scene on a one-second timer. Holding the timer after
step one and capturing both canvases together four times gave 864, 239,
394 and 549 misses. Comparing each of those directly to Rust gave 0, 630,
475 and 315 misses, confined to the last bar of the WebGPU panel.

The upstream inversion shader dispatches 64 lanes for 32 slots. For a
diagnostic run only, using 32 lanes twice gave two identical JS captures
and zero pixels above threshold against Rust. The original JPEG and test
threshold stay unchanged. The Rust implementation uses a storage barrier
in one 32-lane group. It models the WebGL panel with a separate GPU
snapshot under WebGPU. This does not test a WebGL driver. The buffer test
reads back all four element widths on both sides before and after the
one-second boundary and checks the colors at both ends of each band.

The tornado passed on the M4 with 38 pixels above threshold against the
JPEG. The live JS and Rust frames matched at grading resolution even with
zero tolerance. The motion test advances time, freezes the effect and
changes the shape while time is stopped.

## GPU bitonic sort

The left grid sorts 16,384 unsigned keys in 36 steps by doing some work
in shared memory. The right grid does all 105 comparison rounds in global
memory. Watch both with `cargo run --bin viewer -- compute_sort_bitonic`.
The native example exposes the highlight uniform and omits the page's
HTML controls and timing labels.

```sh
cargo test --locked --test renderer_bitonic_sort --test renderer_bitonic_demo
node tools/metal-parity.mjs webgpu_compute_sort_bitonic
```

The tests fingerprint the two independent shuffles, read the keys back
from the GPU and check both first passes, all 16,384 sorted values on
each side, the one-second hold, the reset and the next pass. A separate
test includes duplicate keys and the full unsigned range. The GPU status
buffer is checked between merging steps and after final alignment.

Three's own browser tests skip this page. On an M4 with Chrome 159 the
regular comparison above exited 1. With both timers running, Three missed
378 of the 100,000 reference pixels. Rust rendered its first step and
missed 16,758. The two frames differed at 16,574 pixels. Both loops use
wall-clock timeouts that can advance before the screenshot, even when
the animation clock is pinned.

The same command saves a separate diagnostic in `first-step/`. A copy
of the pinned HTML runs both initial steps and removes just the four
timer reschedules. The capture must contain seven compute dispatches.
The scaled frames matched at zero RGB tolerance in this comparison.
Rendering into a separate target per canvas matters here. Offsetting
the right viewport before drawing moved two columns to adjacent UV cells,
leaving 127 differing pixels. The first-step result stays separate from
the regular capture and cannot change the grade.

The Rust Anything trace checks the order of calls made by the JavaScript
sort to its renderer. Removing the alignment call in a copy of input 929
made both the full contract and the portable case checks reject the copy.
The GPU readbacks above check what the dispatched code actually did.

## Centroid sampling

The scene draws 100 tiles twice, with one sample per pixel on the left
and four on the right. The UVs meet at the edge of four colors in a
16 × 16 texture. Changing where the GPU samples a pixel can change
which color appears along an edge.

```sh
cargo test --locked -p three-rs --test renderer_centroid_sampling
cargo run --locked -p three-rs --example webgpu_centroid_sampling -- target/centroid.png --sampling centroid
node tools/metal-parity.mjs webgpu_centroid_sampling
```

Choose `normal`, `centroid`, `sample`, `flat-first` or `flat-either` on
the command line. The test reads both render targets, checks their
sample counts and composites, and exercises all five modes and resize.
The page's default uses ordinary texture coordinates.

On Apple M4 with Chrome 159 the last command exited 1. At 400 × 250,
Rust missed 450 pixels against the JPEG and Three.js missed 422.
The two fresh frames differed at 325 pixels. At full resolution the
tool also counts every RGB difference before downsampling. All 1,891
changed pixels were in the 24 rows of captions. Rust draws the labels
with strokes, while Chrome uses the system monospace font. All
380,800 pixels below that band matched exactly. The official comparison
includes the labels, so the page stays outside the default grading set.

## Compute-generated clouds

The 200 × 200 × 200 volume in `webgpu_compute_texture_3d` needs 125,000
workgroups of 64. A dispatch that puts them all in X exceeds the limit
on the M4. Three issues a 65,535 × 2 grid and discards the unused tail.
Rust now uses the device limit too. An indirect dispatch still uses the
dimensions in its argument buffer. Kernels with barriers must guard
their own memory accesses because they cannot return early. Direct grids
that exceed the Y limit or could wrap the flattened 32-bit index return
`Error::ComputeDispatch` before the renderer submits any work.

```sh
cargo test --test nodes_compute_wgsl --test renderer_compute_subgroups
cargo test --test e2e -- --exact webgpu_compute_texture_3d cloud_reaches_the_second_row_and_tracks_frame_time
node tools/metal-parity.mjs webgpu_compute_texture_3d
```

The native viewer now initializes each scene on the display instance.
Replacing a renderer after initialization discarded the device that owned
the texture. The first draw then failed with a stale texture view. Run
`cargo test --bin viewer viewer_instance_keeps` to exercise this startup
path on a second instance without opening a window.

The readback test samples 256 voxels at depth 120, beyond the first row.
It checks that the volume varies across the slice, stays fixed at zero
time and changes when the clock advances to 500 ms. The rendered cloud
must change with it. With opacity set to zero, the frame must match the
sky alone. A separate GPU test dispatches 16,777,217 invocations to catch
a count rounded down through a 32-bit float.

On the M4 both frames passed against the stored JPEG, with zero pixels
above threshold. Comparing Rust directly with Three also gave zero above
threshold. At zero tolerance 41,822 of 100,000 scaled pixels differed.

## Check shadows and reflections

At Three.js revision `5f610f5`, an M4 run found 106 pixels above the
threshold for the projector in both Rust and Three.js against the JPEG.
The two fresh renders differed at zero pixels above threshold. At zero
tolerance they differed at 399 pixels. The reference test remains opt-in.
The six default cases below also passed the browser grader on Chrome 159
with SwiftShader.

```sh
cargo test --locked --test renderer_shadow_contact --test renderer_shadowmap_csm
cargo test --locked --test e2e -- --test-threads=1 projection_changes_direct reflection_mip_chain reflection_depth_mask reflection_tree_instances
node tools/metal-parity.mjs webgpu_lights_projector webgpu_lights_spotlight
node tools/web_gate.mjs webgpu_shadow_contact webgpu_shadowmap_csm webgpu_lights_spotlight webgpu_reflection webgpu_reflection_blurred webgpu_reflection_roughness
```

Removing a light projection should change the lit region. For restoration
the tests compare to another scene at the same frame with the projection
enabled throughout. A frozen clock alone left 64 differing bytes on the
projector and 69 on the spotlight when comparing different frame numbers.

The contact test checks height in the alpha mask and toggles the receiver
independently. The cascade test reads all four depth maps. For the forest
reflection, omitting the procedural vertex positions in the shadow pass
caused 2,534 pixels to miss the JPEG. With those positions carried through
to the shadow material the count dropped to zero. The other reflection
checks exercise blur, texture levels and resizing.

## Depth and lighting controls

Run `cargo test --test renderer_viewport_depth --test renderer_shadowmap_array`
to exercise sample-zero depth reads on multisampled buffers and independent
depth layers. A missing multisample copy previously left smoke invisible.
The soft-particle test disables the fade and compares restoration with an
untouched scene at the same frame. The fog test also checks all 884,736
bytes of the noise volume against an independently generated JS checksum.

On the M4 the area light and box-projected reflection pages also miss
their JPEGs in Three.js. Run
`node tools/metal-parity.mjs webgpu_lights_rectarealight webgpu_materials_envmaps_bpcem`
to compare fresh frames. Run `cargo test --test e2e -- rect_area_light_rotation box_projected_probe_switches`
to check the effect of turning off emission, rotating the light and
switching projection without recapturing the environment.

## Replay cascade split distances

Run `bash tools/verify/cascades.sh` with the same environment as the math
replay. It snapshots the committed Rust HEAD and the pinned upstream CSM
implementation. Its evidence directory includes the revision, both contracts
and the inputs. The adapter compares the normalized distances rounded to
nine decimal places. It requires all 144 combinations of three split modes,
six depth ranges and eight cascade counts in the recording before replay.
Rust Anything adds generated inputs, which can include invalid parameters.
This checks the split calculation separately from shadow rendering.

### Splat picking, sculpting and moving light

Run `cargo test --test renderer_gaussian_splat --test renderer_sculpt --test renderer_shadowmap_progressive --test renderer_postprocessing_ssgi_ballpool` with the pinned three.js checkout.

* The splat demo loads Renaud's [Lion](https://superspl.at/scene/56155c3f) (CC BY 4.0) from that checkout. Click to pick an ellipsoid, drag to orbit. Its point centers determine framing. The wider covariance bounds determine the sort range. The grader includes the instanced draw in the frame counters. The alternate SPLAT and SPZ v4 sources and inspector are outside this port.
* In the sculpt demo, drag across the sphere to sculpt or start outside it to orbit. Keys 1 through 9 select Clay, Brush, Inflate, Smooth, Flatten, Pinch, Crease, Drag and Scale. Use brackets for size, N for negative and W for wireframe. The test checks vertex positions for fixed topology and reads the GLB export back. Adaptive strokes batch disjoint edges and can produce a different mesh order than the JS octree.
* In the native viewer, drag the light and receiver handles in the progressive light map. In the ball pool, move the light with the pointer and hold the left button to interact. The reference checks stay opt-in for both. A first-frame match cannot establish that an accumulation history or collision solver works.
* The image-based lighting rasterizer uses the damaged helmet. Run `node tools/prepare-rasterizer-ibl.mjs` before starting the native example, then `cargo test --test renderer_rasterizer_ibl ibl_visibility -- --ignored`. The check reads back both raster queues and the depth hierarchy. The native viewer accepts first-person controls. Output modes, grids and error cutoffs are available from the Rust example.

### Material inputs, HTML interaction and voxel lighting

Use the same pinned three.js checkout as the image tests. The following commands exercise the native ports with their additional inputs.

```sh
python3 tools/prepare-materialx.py
cargo test --test renderer_loader_materialx -- --ignored
cargo test --test renderer_transmission_order
cargo test --test renderer_html_texture -- --ignored
cargo test --test renderer_vxgi
node tools/prepare-sponza.mjs
cargo test --test renderer_vxgi_sponza -- --ignored
```

**MaterialX.** Preparation resolves 37 sample documents and obtains the pinned remote images. The Python and Node helpers check the input digests and generate the graph data and tangents in `target/materialx`. The renderer reads this subset offline. Other documents and the full MaterialX specification remain outside the example. Press 1, 2 or 3 to see both meshes, calibration alone or the material preview alone. Reversing the order of two separate glass objects used to change 6,828 channel values even though the first image was within the 100-pixel allowance. The order test compares both renders directly.

**HTML texture.** Install the three.js checkout's npm dependencies and set `CHROME` if Puppeteer cannot find its executable. This example starts an isolated headless browser with offline page loading. It lays out only the form in the upstream example. Rust uses the resulting pixels as the material map on a rounded box. Click the button or type in the field. The native viewer sends pointer positions and typed text to the local helper. The original page shows an unpainted panel at the grading instant. The port waits for the first paint, so the full-frame test remains opt-in. Later paints arrive asynchronously and can lag the mesh.

**VXGI.** Use keys 1 through 4 for combined, direct, indirect and occlusion views. Press 5 to toggle directional radiance. The volume supports one shadowed point or directional light at a resolution of up to 128. The Sponza scene uses the same external model as the light probe example. Several triangles may write the same voxel and the last write depends on GPU scheduling. On one M4, repeating the original changed 194 of 100,000 samples at the grading threshold. Separate tests check the triangle collector, light motion and regional changes. The image limit stays fixed.
