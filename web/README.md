# The graded examples, in a browser

This crate is the third driver of the ported examples. `tests/e2e/main.rs`
renders one graded frame and hands it to three.js' comparator;
`src/bin/viewer.rs` runs them in a window; this runs them on a `<canvas>`, on
the browser's own WebGPU, from the same `init()`. The examples are included as
modules, not reimplemented — see `src/shell.rs` for the flow.

The page shows the graded frame first, at the example's own 800x500 with both
clocks pinned to 0, exactly as the ladder renders it. Then it goes live: the
canvas is sized to the window the way the three.js pages size theirs, and
`requestAnimationFrame` calls the example's own `animate()` once a frame. The
status line carries the frame rate.

In examples with `OrbitControls`, drag to orbit, right-drag or use the arrow
keys to pan, and scroll to dolly. The canvas' pointer, wheel and key
events are translated into the value types `three_rs::addons::controls`
defines and handed to the example's own controls, which is the same adapter
the viewer writes over winit.

Part of [issue #128](https://github.com/oneilltomhq/three-rs/issues/128).

**Live:** <https://oneilltomhq.github.io/three-rs/>, deployed from `main` by
`.github/workflows/pages.yml` (which runs `web/build.sh` and publishes
`web/dist/`). The README gallery's thumbnails link there, one
`?example=<name>` page each. Every path the shell loads is relative, so it
works under the `/three-rs/` sub-path as it does at a server's root; keep it
that way.

## Build

    web/build.sh

The build writes the Wasm module, JS glue, `index.html` and `gallery/` to
`web/dist/` (git-ignored). Install the two prerequisites first.

    # the wasm target — with rustup:
    rustup target add wasm32-unknown-unknown
    # on Fedora without rustup:
    sudo dnf install -y rust-std-static-wasm32-unknown-unknown

    # the wasm-bindgen CLI, at the exact version Cargo.lock pins for the crate
    # (they are one program in two halves; build.sh checks and tells you the
    # command if they disagree)
    cargo install wasm-bindgen-cli --version <version> --locked

`web/build.sh --debug` builds an unoptimised `.wasm` — far larger, and worth it
when a panic trace matters.

## Serve

WebGPU needs a secure context, so `file://` will not do; `localhost` counts as
secure, so a plain static server is enough:

    python3 -m http.server --directory web/dist 8000

Then <http://localhost:8000/> for the index, or
<http://localhost:8000/?example=webgpu_loader_gltf> for one example; add
`&hold` to stay on the graded frame (see "Grading in the browser").

The build includes every gallery thumbnail in `web/dist/gallery/`. The index
and fallback for browsers without WebGPU use these local frames. Live scenes
download their assets on demand.

## Grading in the browser

`tools/web_gate.mjs` opens the gallery in headless Chrome and decodes every
local thumbnail. It then disables WebGPU on one page to check that the browser
displays a still and reports the missing adapter without issuing a grade.

The two near-blank first frames have extra checks. The particle cloud must
light pixels. The indirect draw must start clear and fill over a tenth of the
next frame from the GPU-generated arguments. Only frame one goes to the JPEG
comparator. A page error or a console error also fails the render check.

For the render tests, every graded
example (one per committed manifest) is opened as
`?example=<name>&hold`, which stops the page on the graded frame — no resize,
no animation loop, no listeners — reads the renderer's 800x500 canvas texture
back and publishes it as `window.__three_rs_graded`, then sets
`<body data-graded>` (or `<body data-error>` on any failure, a panic
included). The gate writes those pixels to `target/web-gate/<name>/actual.png`
and runs `src/testing/compare.mjs` on them, the very script
`tests/e2e/main.rs` runs natively: three.js' own `test/e2e/image.js`,
unmodified, against `examples/screenshots/<name>.jpg`, at Three's threshold.

    web/build.sh
    node tools/web_gate.mjs                      # every graded example
    node tools/web_gate.mjs webgpu_rtt webgpu_mrt  # some of them

It needs the three.js checkout at `5f610f5` at `$THREE_JS_DIR` (default
`~/src/vendor/three.js`) with `npm ci` done: puppeteer-core, pngjs, `image.js`
and the screenshots come from there, and so does Chrome (the one puppeteer
downloads; `--chrome PATH` or `$CHROME` picks another). The assets the page
would fetch from GitHub are answered from that checkout instead, so the gate
needs no network. It prints a table (name, different pixels, verdict, ms),
writes `target/web-gate/summary.json`, and exits non-zero if an example fails
that `tools/web_gate.skip` does not list. CI runs it as the `web-gate` job, the
one pixel gate CI can run without a GPU.

The adapter is software on purpose: Dawn on SwiftShader's Vulkan, which Chrome
ships, selected with `--enable-unsafe-webgpu --enable-features=Vulkan
--use-angle=swiftshader --use-vulkan=swiftshader --ignore-gpu-blocklist` in
new headless (`--headless=new`, puppeteer's default). On a desk with a GPU
those flags still hand the page the `google`/`swiftshader` fallback adapter
rather than the hardware, so the desk and CI grade the same renderer;
`--hardware` swaps in `test/e2e/puppeteer.js`' own flags to grade the desk's
GPU instead.

The browser and native runs share Three's reference images. In a local run
with Chrome 159 on SwiftShader, all 120 scenes passed without skips or
console errors. The largest difference was 76 of 100,000 pixels on
`webgpu_loader_gltf_anisotropy`. A match requires fewer than 100. Device
results vary, as shown in the [Metal comparison](../docs/metal.md).

## Where the assets come from

Nothing of three.js' is committed here, the same promise `examples/gallery.rs`
keeps for the gallery thumbnails. Each example's assets are listed in
`web/manifests/<example>.json` as paths relative to a three.js checkout, and
the page fetches them at run time from the pinned `5f610f5` commit on
`raw.githubusercontent.com`.

Those manifests are generated, never hand-written:

    cargo run --release --example web_manifests            # rewrite them
    cargo run --release --example web_manifests -- --check # fail if stale

The generator switches on the I/O seam's recorder (`three_rs::io`), runs each
graded example's `init()` natively, and writes down exactly what the loaders
asked for. It needs a GPU and a three.js checkout, as the gallery generator
does. The gate CI can run is the `#[test]`s in `examples/web_manifests.rs`,
which need neither and check that the committed set of manifests is exactly the
README's set of graded examples.

## Adding an example

1. add it to the README's graded table and generate its gallery thumbnail;
2. add it to `GRADED` in `examples/web_manifests.rs` and re-run the generator;
3. add a row to the `examples!` table in `web/src/shell.rs` and a name to the
   `EXAMPLES` array in `web/index.html`. A page whose `init()` is `async` —
   it awaits a readback, as `webgpu_lightprobe_cubecamera` does — ends its
   row in `await`, and the shell awaits it before the graded frame; the
   viewer's table in `src/bin/viewer_app.rs` takes the same mark and blocks.

Steps 2 and 3 are hand-maintained lists because a `#[path]` attribute takes a
string literal and cannot be generated from one; the `#[test]`s in step 2 fail
until step 1 and step 2 agree.
