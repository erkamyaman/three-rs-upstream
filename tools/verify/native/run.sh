#!/bin/sh
set -eu
# An unset pin is optional. A configured but empty CI variable must fail
# before generating any evidence, just like any other malformed digest.
set --
if [ "${THREE_EXPECT_CASES+x}" = x ]; then
    case "$THREE_EXPECT_CASES" in
        *[!0123456789abcdef]*) valid=false ;;
        *) valid=true ;;
    esac
    if [ "$valid" != true ] || [ "${#THREE_EXPECT_CASES}" -ne 64 ]; then
        echo "THREE_EXPECT_CASES must contain exactly 64 lowercase hexadecimal digits" >&2
        exit 2
    fi
    set -- --expect-cases "$THREE_EXPECT_CASES"
fi
cd "$(dirname "$0")/../../.."
ra=${RUST_ANYTHING:-rust-anything}
three=${THREE_JS_DIR:-"$HOME/src/vendor/three.js"}
pin=5f610f516730eb11e0166d9fc21dfc34538dcdeb
if [ "$(git -C "$three" rev-parse HEAD)" != "$pin" ] || ! git -C "$three" diff --quiet HEAD -- src package.json build/three.core.js build/three.tsl.js examples/jsm/gpgpu/BitonicSort.js; then
    echo "Expected clean three.js sources at $pin" >&2
    exit 2
fi
"$ra" --version
mkdir -p target
work=$(mktemp -d "$PWD/target/native-XXXXXXXX")
echo "Evidence in $work"
js=$work/original
unit=$work/bridge
mkdir -p "$js"
# The add-on imports three/tsl through the pinned package's own exports.
git -C "$three" archive "$pin" src package.json build/three.core.js build/three.tsl.js \
    examples/jsm/gpgpu/BitonicSort.js | tar -x -C "$js"
mkdir -p "$js/src/probes"
cp tools/verify/native/probes.js "$js/src/probes/"
"$ra" bridge "$js" src/probes/ --kind napi --out "$unit"
node tools/verify/native/inputs.mjs >"$work/inputs.jsonl"
"$ra" record "$unit" --count 400 --inputs "$work/inputs.jsonl" >"$work/record.log"
"$ra" contract "$unit" "$@" --json >"$work/original.json"
digest=$(node tools/verify/native/check.mjs "$work")
cp tools/verify/native/port.rs "$unit/src/port.rs"
printf '\n[dependencies.three-rs]\npath = "../../.."\n' >>"$unit/Cargo.toml"
"$ra" build "$unit"
"$ra" contract "$unit" --check "$digest" "$@" --json >"$work/full-replay.json" || {
    cat "$work/full-replay.json" >&2
    exit 1
}
node tools/verify/native/check.mjs "$work" --replayed
