// Ensure every adapter, explicit input and answer survived the recording.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const read = name => readFileSync(path.join(process.argv[2], name), 'utf8');
const lines = name => read(name).trim().split(/\r?\n/).map(line => JSON.parse(line));
const original = JSON.parse(read('original.json'));
const expected = ['seeded', 'uuid', 'randomFloat', 'randomInteger', 'randomSpread',
  'normalized', 'denormalized', 'lodSweep', 'textureBytes', 'crease', 'urlBase', 'resolvePath'].sort();
const cases = lines('bridge/cases.jsonl');
const inputs = lines('inputs.jsonl');
const key = row => JSON.stringify([row.fn, row.args]);
assert.equal(original.passed, true);
assert.deepEqual(original.missing, []);
assert.equal(original.bridge, 'napi-rs');
assert.equal(original.side, 'original');
assert.match(original.sha256, /^[0-9a-f]{64}$/);
assert.deepEqual(original.functions.sort(), expected);
assert.equal(original.cases, cases.length);
assert.deepEqual([...new Set(cases.map(row => row.fn))].sort(), expected);
assert.ok(cases.every(row => Object.hasOwn(row, 'ok')));
const recorded = new Set(cases.map(key));
for (const row of inputs) assert.ok(recorded.has(key(row)), key(row));
if (process.argv[3] === '--replayed') {
  const replay = JSON.parse(read('full-replay.json'));
  assert.equal(replay.side, 'rust');
  assert.equal(replay.passed, true);
  assert.deepEqual(replay.missing, []);
  assert.deepEqual(replay.functions.sort(), expected);
  assert.equal(replay.bridge, original.bridge);
  assert.equal(replay.cases, cases.length);
  assert.equal(replay.matched, cases.length);
  assert.equal(replay.sha256, original.sha256);
  console.log(`${replay.matched} calls matched across ${expected.length} probes, including ${inputs.length} explicit cases`);
} else {
  console.log(original.sha256);
}
