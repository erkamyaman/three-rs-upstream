# Checking a Metal frame against three.js

If a Rust example misses Three's reference image on Apple Silicon, first render
the original JavaScript page on the same Mac. The port and the original may
agree with each other while both miss the stored JPEG.

## Reproduce the comparison

Use the [build instructions](../README.md#building) with a clean three.js
checkout at `5f610f5`, its npm dependencies and a WebGPU-capable Chrome.
From the root of three-rs, run one passing control and the three examples
that missed on the M4.

```sh
export THREE_JS_DIR="$HOME/src/vendor/three.js"
# Optional if npm ci downloaded Chrome
export CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
node tools/metal-parity.mjs webgpu_depth_texture
node tools/metal-parity.mjs
```

The last command exits **1** for the results below. Each official reference
failure stays a failure. Exit 0 means both renders passed against the reference
and each other. Exit 2 indicates an incomplete run, such as a missing test,
stale PNG, wrong image size, browser error or unverified GPU.

The script writes `target/metal-parity-*/report.json` only after every
example finishes. If a browser error stops the run, the script exits 2
without a report and the example folders may be incomplete. The report lists
the three.js commit, browser and both adapters. Completed folders include `rust.log`,
`rust.png`, Chrome's `actual_full.png` and the [GPU dump](dumping.md).
Each scene also has an `evidence.json` with its name and SHA-256 hashes of
those four files. Hashes let a reader check whether frames or logs changed
after capture. They do not authenticate the build or the machine.

Use the three.js page name, including any hyphens. The diagnostic runs the
corresponding Rust test even if the default e2e suite ignores it.
Run one diagnostic at a time since the tests also write `target/e2e/`.

## Results on Apple M4

The Rust harness reported Apple M4 with Metal. Chrome 159.0.8154.59 reported
`apple`, `metal-3` and a hardware adapter for the device the page requested.
Three's [grader](grader.md) scales each 800 × 500 frame to 400 × 250 before
comparison. Each number below counts differing RGB pixels out of 100,000.

| Example | Rust vs JPEG | JS vs JPEG | Rust vs JS | Rust vs JS at any RGB difference |
| --- | ---: | ---: | ---: | ---: |
| `webgpu_depth_texture` | 0 | 0 | 0 | 0 |
| `webgpu_layers` | 190 | 190 | 0 | 2 |
| `webgpu_lines_fat_raycasting` | 240 | 240 | 0 | 32 |
| `webgpu_materials_texture_manualmipmap` | 116 | 116 | 0 | 15,375 |

The first three columns use Three's `Image.compare` with its 0.1 pixel
threshold. Fewer than 100 differing pixels pass. The last column uses zero
tolerance to expose small differences hidden by the threshold. All three
reference misses also occur in the original JavaScript. The direct comparison
finds zero pixels over the threshold in those frames. This check covers one
deterministic frame per page. It cannot establish parity for animation,
interaction or other devices.

## Four more scenes

The following run used the same M4, Chrome 159 and pinned Three.js sources.
The depth scene is a passing control. Reproduce it with the environment
from the first section.

```sh
node tools/metal-parity.mjs webgpu_depth_texture webgpu_lines_fat_wireframe \
  webgpu_textures_2d-array webgpu_loader_gltf_dispersion webgpu_materials_lightmap
```

| Example | Rust vs JPEG | JS vs JPEG | Rust vs JS | Rust vs JS at any RGB difference |
| --- | ---: | ---: | ---: | ---: |
| `webgpu_depth_texture` | 0 | 0 | 0 | 0 |
| `webgpu_lines_fat_wireframe` | 58 | 58 | 0 | 6 |
| `webgpu_textures_2d-array` | 0 | 0 | 0 | 0 |
| `webgpu_loader_gltf_dispersion` | 0 | 0 | 0 | 190 |
| `webgpu_materials_lightmap` | 0 | 0 | 0 | 1,507 |

The wireframe's 58 misses occur at the same locations in both renders.
All four scenes pass at the original threshold. Only the texture array
and depth control also agree on every scaled RGB pixel.

## Animation, materials and storage feedback

Run these with the same pinned checkout and device. The last scene has
an opt-in screenshot test, so the combined command exits 1 on this M4.

```sh
node tools/metal-parity.mjs webgpu_depth_texture \
  webgpu_materials_displacementmap webgpu_parallax_uv webgpu_morphtargets_face \
  webgpu_tonemapping webgpu_volume_cloud webgpu_materials_envmaps_groundprojected \
  webgpu_mrt_mask webgpu_compute_texture_pingpong
```

| Example | Rust vs JPEG | JS vs JPEG | Rust vs JS | Rust vs JS at any RGB difference |
| --- | ---: | ---: | ---: | ---: |
| `webgpu_depth_texture` | 0 | 0 | 0 | 0 |
| `webgpu_materials_displacementmap` | 0 | 0 | 0 | 2,272 |
| `webgpu_parallax_uv` | 4 | 3 | 1 | 40,158 |
| `webgpu_morphtargets_face` | 1 | 1 | 0 | 8,675 |
| `webgpu_tonemapping` | 2 | 2 | 0 | 256 |
| `webgpu_volume_cloud` | 0 | 0 | 0 | 44,883 |
| `webgpu_materials_envmaps_groundprojected` | 0 | 3 | 3 | 18,417 |
| `webgpu_mrt_mask` | 10 | 10 | 0 | 121 |
| `webgpu_compute_texture_pingpong` | 11,169 | 11,169 | 0 | 0 |

The direct comparison allows fewer than 100 differing pixels. The last
column also counts differences below that tolerance, after scaling to
400 × 250. Only the control and ping-pong frame were identical at that
resolution in this run. See the [five-frame readback](verification.md#check-the-gpu-blur)
for a check that does not depend on the noise hash matching across GPUs.
