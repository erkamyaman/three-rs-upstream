#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
ra=${RUST_ANYTHING:-rust-anything}
three=${THREE_JS_DIR:-"$HOME/src/vendor/three.js"}
pin=5f610f516730eb11e0166d9fc21dfc34538dcdeb
test "$(git -C "$three" rev-parse HEAD)" = "$pin" && git -C "$three" diff --quiet HEAD -- src || {
    echo "Expected clean three.js sources at $pin" >&2
    exit 2
}
"$ra" --version
mkdir -p target
work=$(mktemp -d "$PWD/target/native-XXXXXXXX")
echo "Evidence in $work"
js=$work/original
unit=$work/bridge
mkdir -p "$js"
git -C "$three" archive "$pin" src | tar -x -C "$js"
printf '%s\n' '{"type":"module"}' >"$js/package.json"
mkdir -p "$js/src/probes"
cp tools/verify/native/probes.js "$js/src/probes/"
"$ra" bridge "$js" src/probes/ --kind napi --out "$unit"
node tools/verify/native/inputs.mjs >"$work/inputs.jsonl"
"$ra" record "$unit" --count 400 --inputs "$work/inputs.jsonl" >"$work/record.log"
# Optional independent pin for drivers that support portable case hashes.
# A requested pin must be enforced even if the installed CLI is too old.
if [ -n "${THREE_EXPECT_CASES:-}" ]; then
    "$ra" contract "$unit" --expect-cases "$THREE_EXPECT_CASES" --json >"$work/original.json"
else
    "$ra" contract "$unit" --json >"$work/original.json"
fi
digest=$(node tools/verify/native/check.mjs "$work")
cp tools/verify/native/port.rs "$unit/src/port.rs"
printf '\n[dependencies.three-rs]\npath = "../../.."\n' >>"$unit/Cargo.toml"
"$ra" build "$unit"
"$ra" contract "$unit" --check "$digest" --json >"$work/full-replay.json" || {
    cat "$work/full-replay.json" >&2
    exit 1
}
node tools/verify/native/check.mjs "$work" --replayed
