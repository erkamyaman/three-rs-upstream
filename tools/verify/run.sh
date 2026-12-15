#!/bin/sh
# Record upstream first, then check only the math modules and the full library.
set -eu
cd "$(dirname "$0")/../.."
three=${THREE_JS_DIR:-"$HOME/src/vendor/three.js"}
ra=${RUST_ANYTHING:-rust-anything}
pin=5f610f516730eb11e0166d9fc21dfc34538dcdeb
if [ "$(git -C "$three" rev-parse HEAD)" != "$pin" ] || ! git -C "$three" diff --quiet HEAD -- src; then
    echo "Set THREE_JS_DIR to a clean three.js checkout at $pin" >&2
    exit 2
fi
"$ra" --version
if ! "$ra" contract --help >/dev/null 2>&1; then
    echo "This check needs rust-anything with contract support. Set RUST_ANYTHING to a recent binary." >&2
    exit 2
fi
mkdir -p target
work=$(mktemp -d "$PWD/target/verify-XXXXXXXX")
echo "Evidence in $work"
js=$work/original
unit=$work/bridge
mkdir -p "$js/src/math" "$js/src/interpolants"
printf '%s\n' '{"type":"module"}' > "$js/package.json"
cp "$three/src/utils.js" "$three/src/constants.js" "$js/src/"
cp "$three/src/math/MathUtils.js" tools/verify/sample.js "$js/src/math/"
cp "$three/src/math/Interpolant.js" "$js/src/"
cp "$three/src/math/interpolants/BezierInterpolant.js" "$js/src/interpolants/"
"$ra" bridge "$js" src/math/ --kind napi --out "$unit" \
    --keep randInt --keep randFloat --keep randFloatSpread --keep seededRandom

# Uniform interior samples prevent out-of-domain inputs from dominating the
# curve tests. Include backtracking and overshooting control points.
cp tools/verify/inputs.jsonl "$work/inputs.jsonl"
node >> "$work/inputs.jsonl" <<'JS'
const curves = [
  [0, 0, 1, 1], [.25, .1, .25, 1], [.42, 0, 1, 1], [0, 0, .58, 1],
  [.42, 0, .58, 1], [1, 2, 0, -1], [.15, -1, .9, 1.5], [0, 1, 0, 1],
];
for (const handles of curves) {
  for (let i = 1; i < 64; ++i) {
    console.log(JSON.stringify({fn: 'sampleCurve', args: [i / 64, ...handles]}));
  }
}
JS
"$ra" record "$unit" --count 400 --inputs "$work/inputs.jsonl" > "$work/record.log" || {
    cat "$work/record.log" >&2
    exit 1
}
"$ra" contract "$unit" --json > "$work/original.json"
# Refuse a green run if a scanner change silently loses an export or probe.
digest=$(node tools/verify/check.mjs "$work")

# The full crate also contains a Node-based image grader. The static gate
# scans every path dependency. Give it a self-contained crate containing the
# exact production math files, with no image tests, binaries or GPU code.
math=$work/math-only
mkdir -p "$math/src/math"
cp src/math/math_utils/scalar.rs "$math/src/math/math_utils.rs"
cp src/math/interpolant.rs src/math/interpolants/linear.rs \
    src/math/interpolants/bezier.rs "$math/src/math/"
cat > "$math/Cargo.toml" <<'TOML'
[package]
name = "three-rs"
version = "0.0.0"
edition = "2021"
[workspace]
TOML
cat > "$math/src/lib.rs" <<'RS'
pub mod math {
    pub mod math_utils;
    pub mod interpolant;
    pub mod linear;
    pub use linear::LinearInterpolation;
    pub mod bezier;
    pub use bezier::{bezier_interpolant, BezierHandles};
}
RS
cp tools/verify/port.rs "$unit/src/port.rs"
cp "$unit/Cargo.toml" "$work/base.toml"
printf '\n[dependencies.three-rs]\npath = "../math-only"\n' >> "$unit/Cargo.toml"
cargo fmt --manifest-path "$unit/Cargo.toml"
"$ra" gate "$unit" --held-out-seed 187 --json > "$work/math-gate.json" || {
    cat "$work/math-gate.json" >&2
    exit 1
}
echo "Math module gate passed. Replaying against the complete three-rs crate."

# Keep the same recording and adapter. The new dependency path is the real
# workspace root. Rebuild before checking the digest from the original side.
cp "$work/base.toml" "$unit/Cargo.toml"
printf '\n[dependencies.three-rs]\npath = "../../.."\n' >> "$unit/Cargo.toml"
"$ra" build "$unit"
"$ra" contract "$unit" --check "$digest" --json > "$work/full-replay.json" || {
    cat "$work/full-replay.json" >&2
    exit 1
}
cat "$work/full-replay.json"
