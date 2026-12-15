#!/bin/bash
# Record the pinned JS implementation before compiling the Rust adapter.
set -euo pipefail
cd "$(dirname "$0")/../.."
ra=${RUST_ANYTHING:-rust-anything}
three=${THREE_JS_DIR:-"$HOME/src/vendor/three.js"}
pin=5f610f516730eb11e0166d9fc21dfc34538dcdeb
"$ra" --version
mkdir -p target
w=$(mktemp -d "$PWD/target/cascades.XXXXXXXX")
echo "Evidence in $w"
unit="$w/bridge"
js="$w/original"
mkdir -p "$js/src/probes" "$w/rust"
# Use a single immutable revision even if the checkout changes during the build.
git rev-parse HEAD | tee "$w/commit"
git archive "$(cat "$w/commit")" | tar -x -C "$w/rust"
git -C "$three" archive "$pin" package.json build examples/jsm/csm | tar -x -C "$js"
cat >"$js/src/probes/cascade.js" <<'JS'
import { CSMShadowNode } from '../../examples/jsm/csm/CSMShadowNode.js';
/**
 * @param {number} mode
 * @param {number} near
 * @param {number} far
 * @param {number} count
 * @returns {string}
 */
export function cascadeSplits(mode, near, far, count) {
  const camera = { near, far };
  if (!(near > 0 && far > near && count >= 1 && count <= 16 && Number.isInteger(count))) return 'invalid';
  const ctx = {
    camera, cascades: count, maxFar: far, breaks: [],
    mode: ['uniform', 'logarithmic', 'practical'][mode]
  };
  if (!ctx.mode) return 'invalid';
  CSMShadowNode.prototype._getBreaks.call(ctx);
  return ctx.breaks.map(x => Math.round(x * 1e9)).join(',');
}
JS

"$ra" bridge "$js" src/probes/ --kind napi --out "$unit" >"$w/bridge.log"
node --input-type=module - >"$w/cases.jsonl" <<'JS'
for(const mode of [0,1,2])
 for(const [near,far] of [[.1,1000],[1,5000],[1,1.01],[.25,30],[.001,4096],[10,500]])
  for(const count of [1,2,3,4,5,7,8,16]) console.log(JSON.stringify({fn:'cascadeSplits',args:[mode,near,far,count]}))
JS
"$ra" record "$unit" --count 1 --inputs "$w/cases.jsonl" >"$w/record.log"
"$ra" contract "$unit" --json >"$w/original.json"

digest=$(node - "$w" <<'JS'
const fs = require('node:fs');
const assert = require('node:assert/strict');
const read = file => fs.readFileSync(process.argv[2] + '/' + file, 'utf8');
const lines = file => read(file).trim().split('\n').map(line => JSON.parse(line));
const original = JSON.parse(read('original.json'));
assert.equal(original.side, 'original');
assert.equal(original.passed, true);
const actual = lines('bridge/cases.jsonl');
assert.equal(actual.length, original.cases);
const key = row => JSON.stringify([row.fn, row.args]);
const expected = new Set(lines('cases.jsonl').map(key));
assert.equal(expected.size, 144);
for (const row of actual) {
  if (expected.delete(key(row))) {
    assert.equal(typeof row.ok, 'string');
    assert.match(row.ok, /^\d+(,\d+)*$/);
    assert.equal(row.ok.split(',').length, row.args[3]);
  }
}
assert.equal(expected.size, 0, 'Rust Anything skipped explicit splits');
console.log(original.sha256);
JS
)
cat > "$unit/src/port.rs" <<'RS'
use three_rs::addons::csm::{breaks, SplitMode};
pub fn cascade_splits(mode: f64, near: f64, far: f64, count: f64) -> Result<String, String> {
    if !(near > 0.0 && far > near && (1.0..=16.0).contains(&count) && count.fract() == 0.0) {
        return Ok("invalid".into());
    }
    let mode = match mode {
        0.0 => SplitMode::Uniform,
        1.0 => SplitMode::Logarithmic,
        2.0 => SplitMode::Practical,
        _ => return Ok("invalid".into()),
    };
    Ok(breaks(mode, near, far, count as usize)
        .into_iter().map(|x| ((x * 1e9).round() as u64).to_string()).collect::<Vec<_>>().join(","))
}
RS

printf '\n[dependencies.three-rs]\npath = "../rust"\n' >> "$unit/Cargo.toml"
"$ra" build "$unit"
"$ra" contract "$unit" --check "$digest" --json > "$w/replay.json"
node - "$w" <<'JS'
const assert = require('node:assert/strict');
const original = require(process.argv[2] + '/original.json');
const replay = require(process.argv[2] + '/replay.json');
assert.equal(replay.side, 'rust');
assert.equal(replay.passed, true);
assert.equal(replay.cases, original.cases);
assert.equal(replay.matched, original.cases);
assert.equal(replay.sha256, original.sha256);
console.log(replay.matched + ' matching cases, including 144 explicit split inputs.');
JS
