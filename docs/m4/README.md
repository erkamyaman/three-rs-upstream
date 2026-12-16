# Three-rs on an Apple M4

[Tom O’Neill and contributors](https://github.com/oneilltomhq/three-rs) built the Rust port of [three.js](https://github.com/mrdoob/three.js). This independent run uses the branch for [#382](https://github.com/oneilltomhq/three-rs/pull/382). The lighting change does not participate in these tests. The 100k scene adapts the existing webgpu_mesh_batch example. The solver and input generator are benchmark code.

[Measured results](RESULTS.md) · [Raw timings](stress/results) · [Replay report](stress/validation/rust/app-cases/replay-report.md)

## What was measured

MacBook Pro, M4, 16 GiB, macOS 27.3. Rust 1.100.0 release, Node 24.15.0, Chrome 159.0.8154.60. One laptop under normal desktop conditions. No fixed frequency or thermal controls. All comparisons run sequentially. Reversing order checks for bias but cannot remove every source of variance.

1. The WebGPU batch scene updates all 100,000 matrices before per-object culling and sorting. Only visible instances need drawing. Native wgpu/Metal offscreen vs headless Chrome WebGPU/Metal at 800 × 500 DPR 1. No GUI in the timed loop. Animation through queue completion with a wait per frame. The browser and native presentation paths differ. No displayed FPS or GPU-only claim. Eight fresh sessions, 64 warm-up steps per side, four 32-frame pairs per session in ABBA or BAAB first-run order. Drop eight switch frames from every block. 768 retained samples per renderer. Independently captured steps 0, 31, 63, 71, 95, 127, 159 and 191 pass three.js Image.compare at threshold 0.1, fewer than 100 flagged pixels on 400 × 250 over black. The image check writes to stress/black. No assertion of exact pixel equality.
2. CPU scene graph. Move a root with 100 groups of 500 leaves. Force world matrix updates, traverse all nodes, test leaf bounding spheres against a perspective frustum, and accumulate a visibility hash and count. The checks match for every step. No rendering.
3. CPU cloth. Same custom Verlet solver on each library’s Vector3. 128 × 128 particles, pinned upper row, horizontal and vertical constraints, gravity, wind, moving sphere, six passes. The first pilot diverged at step 64 with independently computed trigonometric inputs. Both sides now round the two driving inputs to Float32 before integration. We compare a 32-bit hash of all Float32 XYZ words after every step, outside timing. The separate 192-step replay also passed. This measures the solver and vector operations, not a packaged physics engine.
4. OBJ. Generated 12,952,682-byte terrain with 90,000 quads expanded to 180,000 triangles. Also tested the pinned three.js Cerberus OBJ. Parse timing excludes file reads. One warm-up, three retained parses per process. An additional eight paired sessions discard eight warm-ups and retain eight terrain parses per side. Load timing includes reading the terrain file from a warm filesystem cache plus parsing. Compare Float32 position, normal and UV hashes and scalar counts. This tests the shared subset. Rust’s loader omits some JS material and format handling. No texture loading or GPU upload.
5. Startup measures spawning through /usr/bin/time -l to the first ready line after building the graph and traversing it once, or reading and parsing terrain once. Peak RSS is whole-process maximum resident bytes divided by 2^20, including validation before exit. Includes runtime, library import, allocator and process overhead. Excludes browser and GPU startup. The graph uses a new process for each cold launch with warm file cache.

Each main CPU task uses 12 fresh native/Node pairs with six starts each way. Graph and cloth discard 20 of 100 steps. Hash agreement is a regression check and can miss differences. Summary times are pooled medians and p95. Paired reductions use one median per side for each pair, then the geometric mean of Rust/JS ratios. Negative in summary.json means less time or memory in Rust. The two order columns use separate subsets. Approximate 95% ranges resample sessions 5,000 times with seed 382. The p95 for a 12-sample startup test is its maximum. The small samples and different runtimes limit generalization.

## Reproduce

From the docs/m4 directory of this checkout, run the commands below. Install Rust, Node 24, Python 3, Chrome and ffmpeg with libx264. The GPU script checks Apple Metal. Keep the laptop on power. Run with a fresh checkout because the scripts write results. The provided examples contain the scale change. No change to the library is needed.

~~~sh
set -e
KIT="$PWD"
cd "$(mktemp -d)"
git clone https://github.com/mrdoob/three.js.git
export THREE_JS_DIR="$PWD/three.js"
(cd three.js && git checkout 5f610f516730eb11e0166d9fc21dfc34538dcdeb && PUPPETEER_SKIP_DOWNLOAD=true npm ci)
git clone https://github.com/oneilltomhq/three-rs.git
cd three-rs
git fetch origin refs/pull/382/head
git checkout faa2628616a318ed9c735e18a3594a542dcdf745
cp "$KIT"/examples/*.rs examples/
cp -R "$KIT/stress" .
cargo build --release --locked --example stress_cpu --example stress_gpu
cd stress
mkdir -p results black media
npm ci
node run.mjs check mesh_batch
node verify.mjs
node run.mjs time mesh_batch
python3 terrain.py
python3 pairs.py 12
bash warm.sh
python3 report.py
bash capture.sh
node render.mjs
bash videos.sh
~~~

RESULTS.md is a static snapshot. report.py prints Rust median/p95, JS median/p95, paired percentage, range, Rust-first percentage, JS-first percentage and Rust wins. The JS and Rust runners use the same seeded example inputs. Media generation happens after all timing runs.

## Independent replay

[Erkam Yaman](https://github.com/erkamyaman) used [Rust Anything](https://github.com/erkamyaman/rust-anything) 6.1.0 to check four CPU cases. In stress/validation the Python adapter runs the actual Node or native executable and emits only deterministic output fingerprints. The first two cases contain 100 step records each. Both OBJ cases include the attribute-word count and hash. Four cases passed, zero skipped. The seven unexercised adapter obligations include the THREE_JS_DIR environment variable and six Python names. This is a limited replay. The GPU image check and performance measurements run separately.

After the build above, from stress/ run

~~~sh
cd validation
npx -y rust-anything@6.1.0 app replay . --build 'python3 check.py rs'
~~~

To refresh the JS baseline in a disposable copy, run

~~~sh
npx -y rust-anything@6.1.0 app record . --no-traps --inputs cases.jsonl -- python3 check.py js
~~~

## Regenerate the four README clips

From the temporary three-rs checkout after the capture step, run the following commands. The GIFs sample native frames at 10 fps and are separate from the timing data.

~~~sh
mkdir -p stress/hero
cargo run --release --locked --example showcase
(cd stress && bash lite.sh)
~~~
