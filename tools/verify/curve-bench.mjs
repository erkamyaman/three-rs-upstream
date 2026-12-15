// Reuse a completed verification run. Never guess which checkout or recording to run.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
const check = args[0] === '--check';
if (check) args.shift();
if (args.length !== 2 || args.some(arg => !arg || arg.startsWith('-'))) {
  console.error('Usage: node tools/verify/curve-bench.mjs [--check] RUST_ANYTHING_DIR VERIFY_DIR');
  process.exit(2);
}
const bench = path.resolve(args[0], 'docs/examples/three-rs');
const run = path.resolve(args[1]);

// The published M4 comparison used this driver and lockfile from rust-anything
// da293894. The driver otherwise generates a fresh lockfile when one is missing.
function verify(file, expected, bytes = readFileSync(file)) {
  const digest = createHash('sha256').update(bytes).digest('hex');
  if (digest !== expected) {
    throw new Error(`${file} differs from the M4 experiment. See docs/verification.md for the pinned inputs.`);
  }
}

const driver = path.join(bench, 'batch.mjs');
verify(driver, '38fdf4d6a4201fd91fb93a972680288dabb3cd7b4ce2ea7ff88f8495ee4ac8a0');
verify(path.join(bench, 'batch.Cargo.lock'), '3ce32cd83c5871272765851c16c68d3e91781b220cf276384ce68dac7b155cec');
// The recorder includes the absolute path to this run's temporary input
// file. Normalize only that field for the historical comparison. Keep the
// original bytes for the CLI's own checks and retain every numeric bit.
const recording = path.join(run, 'bridge/cases.jsonl');
const fileField = '"file":' + JSON.stringify(path.join(run, 'inputs.jsonl'));
const portable = readFileSync(recording, 'utf8').replaceAll(fileField, '"file":"inputs.jsonl"');
verify(recording, 'fd45d63fab2785c0a49b4f191641f79a12aeb24cbb53a5e925cd51d9d15589e7', portable);
verify(path.join(run, 'original/src/math/sample.js'), '542f9af729657bacf21b4ccddcf694c8c90c32b7efd4871f5d2069c71e31331d');
verify(path.join(run, 'bridge/src/port.rs'), 'f94c0ba59b97ae06406302ec90d5bc3bb7c4958a942d3dd2e513613872e30247');

const report = name => JSON.parse(readFileSync(path.join(run, name), 'utf8'));
const original = report('original.json');
const gate = report('math-gate.json');
const full = report('full-replay.json');
if (original.passed !== true || gate.passed !== true || full.passed !== true ||
    original.side !== 'original' || full.side !== 'rust' ||
    typeof original.sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(original.sha256) ||
    original.sha256 !== full.sha256 || gate.behavior?.total !== original.cases ||
    gate.behavior?.matched !== original.cases ||
    original.cases !== 4812 || full.cases !== original.cases || full.matched !== full.cases) {
  throw new Error('Expected a passing math gate and matching 4,812-call replay from tools/verify/run.sh.');
}
console.error('M4 driver, lockfile, recording and adapters match. Verification reports passed.');
if (!check) {
  execFileSync(process.execPath, ['--expose-gc', driver, run], { stdio: 'inherit' });
}
