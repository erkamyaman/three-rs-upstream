// Fail if this adapter loses a function, explicit input or successful return.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import path from 'node:path';

const read = file => readFileSync(path.join(process.argv[2], file), 'utf8');
const rows = file => read(file).trim().split(/\r?\n/).map(line => JSON.parse(line));
const contract = JSON.parse(read('original.json'));
const expected = [
  'clamp', 'euclideanModulo', 'mapLinear', 'inverseLerp', 'lerp', 'damp', 'pingpong',
  'smoothstep', 'smootherstep', 'degToRad', 'radToDeg', 'isPowerOfTwo', 'ceilPowerOfTwo',
  'floorPowerOfTwo', 'sampleCurve',
];
assert.equal(contract.passed, true);
assert.match(contract.sha256, /^[0-9a-f]{64}$/);
assert.deepEqual(contract.functions.sort(), expected.sort());
const cases = rows('bridge/cases.jsonl');
assert.equal(contract.cases, cases.length);
const key = row => JSON.stringify([row.fn, row.args]);
const recorded = new Set();
for (const row of cases) {
  assert.ok(Object.hasOwn(row, 'ok'), 'Unexpected throw in ' + row.fn);
  recorded.add(key(row));
}
for (const row of rows('inputs.jsonl')) {
  assert.ok(recorded.has(key(row)), 'Missing explicit input for ' + row.fn);
}
console.error(cases.length, 'cases across', expected.length, 'functions with', recorded.size, 'distinct inputs');
console.log(contract.sha256);
