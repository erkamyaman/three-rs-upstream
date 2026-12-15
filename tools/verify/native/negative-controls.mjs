// After run.sh succeeds: node tools/verify/native/negative-controls.mjs target/native-XXXXXXXX
// Exercise the real checker on copies. Neither the source recording nor its
// receipts are opened for writing, and no Rust build is needed.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const source = process.argv[2];
assert.ok(source, 'provide the evidence directory printed by native/run.sh');
const tool = name => fileURLToPath(new URL(name, import.meta.url));
const work = mkdtempSync(path.join(tmpdir(), 'three-native-'));
const env = { ...process.env, THREE_JS_DIR: work, RUST_ANYTHING: path.join(work, 'unused') };
delete env.THREE_EXPECT_CASES;
const check = (vars = env) => spawnSync(process.execPath,
  [tool('check.mjs'), work, '--replayed'], { env: vars, encoding: 'utf8' });
try {
  mkdirSync(path.join(work, 'bridge'));
  for (const file of ['inputs.jsonl', 'original.json', 'full-replay.json', 'bridge/cases.jsonl']) {
    copyFileSync(path.join(source, file), path.join(work, file));
  }
  const baseline = check();
  assert.equal(baseline.status, 0, baseline.stderr);

  const file = path.join(work, 'bridge/cases.jsonl');
  const lines = readFileSync(file, 'utf8').trimEnd().split('\n');
  const rows = lines.map(line => JSON.parse(line));
  const key = row => JSON.stringify([row.fn, row.args]);
  const generated = new Set(rows.filter(r => !r.from).map(key));
  const i = rows.findIndex(r => r.from?.source === 'inputs' && generated.has(key(r)));
  assert.ok(i >= 0, 'this test needs an explicit call also found in the generated cases');
  const row = rows[i];
  const first = rows.find(r => r.from?.source === 'inputs' && r !== row);
  function reject(changed, reason) {
    const copy = lines.slice();
    copy[i] = JSON.stringify(changed);
    writeFileSync(file, copy.join('\n') + '\n');
    const result = check();
    assert.equal(result.status, 1, result.stderr);
    assert.match(result.stderr, reason);
  }
  reject({ ...row, from: undefined }, /missing explicit input lines/);
  reject({ ...row, from: { ...row.from, file: 'other.jsonl' } }, /wrong explicit input file/);
  reject({ ...row, args: [] }, /wrong call at explicit input line/);
  reject(first, /duplicate explicit input line/);
  copyFileSync(path.join(source, 'bridge/cases.jsonl'), file);

  // A duplicate size can replace another case without changing the total.
  // Check the input grid independently of the recorded line numbers.
  const inputFile = path.join(work, 'inputs.jsonl');
  const inputs = readFileSync(inputFile, 'utf8').trimEnd().split('\n');
  const pair = inputs.findIndex(line => JSON.parse(line).fn === 'bitonicTrace');
  assert.ok(pair >= 0);
  inputs[pair] = inputs[pair + 1];
  writeFileSync(inputFile, inputs.join('\n') + '\n');
  const grid = check();
  assert.equal(grid.status, 1, grid.stderr);
  assert.match(grid.stderr, /missing bitonic count or workgroup size/);
  copyFileSync(path.join(source, 'inputs.jsonl'), inputFile);

  const variants = readFileSync(inputFile, 'utf8').trimEnd().split('\n');
  const mode = variants.findIndex(line => JSON.parse(line).fn === 'varyingPair');
  assert.ok(mode >= 0);
  variants[mode] = variants[mode + 1];
  writeFileSync(inputFile, variants.join('\n') + '\n');
  const sampling = check();
  assert.equal(sampling.status, 1, sampling.stderr);
  assert.match(sampling.stderr, /missing interpolation mode pair/);
  copyFileSync(path.join(source, 'inputs.jsonl'), inputFile);

  // A one-row dispatch at the default limit would exceed WebGPU's X bound.
  const volume = rows.findIndex(r => r.from?.source === 'inputs' && r.fn === 'computeDispatch'
    && r.args[0] === 8000000 && r.args[1] === 0 && r.args[2] === 65535);
  assert.ok(volume >= 0);
  const invalid = lines.slice();
  invalid[volume] = JSON.stringify({ ...rows[volume], ok: '125000,1,1' });
  writeFileSync(file, invalid.join('\n') + '\n');
  const limit = check();
  assert.equal(limit.status, 1, limit.stderr);
  assert.match(limit.stderr, /wrong 200³ dispatch/);
  copyFileSync(path.join(source, 'bridge/cases.jsonl'), file);

  // Even an older receipt without a portable digest must fail a requested pin.
  const mismatch = check({ ...env, THREE_EXPECT_CASES: '0'.repeat(64) });
  assert.equal(mismatch.status, 1);
  assert.match(mismatch.stderr, /original receipt does not match THREE_EXPECT_CASES/);
  for (const pin of ['', 'f'.repeat(63), 'g'.repeat(64)]) {
    const result = spawnSync('sh', [tool('run.sh')], {
      env: { ...env, THREE_EXPECT_CASES: pin }, encoding: 'utf8',
    });
    assert.equal(result.status, 2);
    assert.match(result.stderr, /THREE_EXPECT_CASES must contain/);
  }
  console.log('Native controls passed. Missing, duplicate and altered inputs and invalid pins failed.');
} finally {
  rmSync(work, { recursive: true, force: true });
}
