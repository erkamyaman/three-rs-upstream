// Ensure every adapter, explicit input and answer survived the recording.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const read = name => readFileSync(path.join(process.argv[2], name), 'utf8');
const lines = name => read(name).trim().split(/\r?\n/).map(line => JSON.parse(line));
const original = JSON.parse(read('original.json'));
const expected = ['seeded', 'uuid', 'randomFloat', 'randomInteger', 'randomSpread',
  'normalized', 'denormalized', 'lodSweep', 'textureBytes', 'crease', 'sandboxRgba', 'bitonicTrace',
  'varyingPair', 'computeDispatch', 'urlBase', 'resolvePath'].sort();
const cases = lines('bridge/cases.jsonl');
const inputs = lines('inputs.jsonl');
assert.equal(inputs.length, 1185, 'unexpected number of explicit inputs');
const dispatches = inputs.filter(row => row.fn === 'computeDispatch');
assert.equal(dispatches.length, 120);
for (const [shape, lanes] of [64, 64, 64, 105, 256].entries()) {
  for (const limit of [65535, 131072]) {
    const row = lanes * limit;
    const counts = dispatches.filter(({ args }) => args[1] === shape && args[2] === limit)
      .map(({ args }) => args[0]);
    assert.deepEqual(counts, [0, 1, lanes - 1, lanes, lanes + 1, row - 1, row, row + 1,
      2 * row, 2 * row + 1, 8000000, 16777217], 'missing dispatch boundary');
  }
}
const modes = inputs.filter(row => row.fn === 'varyingPair').map(row => row.args);
assert.deepEqual(modes, Array.from({ length: 25 }, (_, i) => [Math.floor(i / 5), i % 5]),
  'missing interpolation mode pair');
const sorts = inputs.filter(row => row.fn === 'bitonicTrace').map(row => row.args);
assert.deepEqual(sorts, Array.from({ length: 120 }, (_, i) => [Math.floor(i / 8), i % 8]),
  'missing bitonic count or workgroup size');
assert.equal(original.passed, true);
assert.deepEqual(original.missing, []);
assert.equal(original.bridge, 'napi-rs');
assert.equal(original.side, 'original');
assert.match(original.sha256, /^[0-9a-f]{64}$/);
if (Object.hasOwn(process.env, 'THREE_EXPECT_CASES')) {
  assert.match(process.env.THREE_EXPECT_CASES, /^[0-9a-f]{64}$/);
  assert.equal(original.portable_cases_sha256, process.env.THREE_EXPECT_CASES,
    'original receipt does not match THREE_EXPECT_CASES');
}
assert.deepEqual(original.functions.sort(), expected);
assert.equal(original.cases, cases.length);
assert.deepEqual([...new Set(cases.map(row => row.fn))].sort(), expected);
assert.ok(cases.every(row => Object.hasOwn(row, 'ok')));
// Generated probes can duplicate explicit calls. Only an input's own
// provenance proves that its particular line survived recording.
const pending = new Map(inputs.map((input, index) => [index + 1, input]));
for (const { fn, args, from, ok } of cases) {
  if (from?.source !== 'inputs') continue;
  assert.equal(path.win32.basename(from.file), 'inputs.jsonl', 'wrong explicit input file');
  const input = pending.get(from.line);
  assert.ok(input, `unknown or duplicate explicit input line ${from.line}`);
  assert.deepEqual({ fn, args }, input, `wrong call at explicit input line ${from.line}`);
  // The same volume fits in one row on a device with a higher limit.
  if (fn === 'computeDispatch' && args[0] === 8000000 && args[1] === 0) {
    assert.equal(ok, args[2] === 65535 ? '65535,2,1' : '125000,1,1', 'wrong 200³ dispatch');
  }
  pending.delete(from.line);
}
assert.equal(pending.size, 0, `missing explicit input lines: ${[...pending.keys()].join(', ')}`);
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
  if (Object.hasOwn(original, 'portable_cases_sha256')) {
    assert.equal(replay.portable_cases_sha256, original.portable_cases_sha256,
      'portable cases changed during replay');
  }
  console.log(`${replay.matched} calls matched across ${expected.length} probes, including ${inputs.length} explicit cases`);
} else {
  console.log(original.sha256);
}
