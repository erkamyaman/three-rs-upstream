// Inventory at the same upstream revision as the render gates. A graded
// entry means a test exists. A passing run requires the actual test report.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
const revision = '5f610f516730eb11e0166d9fc21dfc34538dcdeb';
const three = process.env.THREE_JS_DIR || path.join(os.homedir(), 'src/vendor/three.js');
const upstream = (...args) => execFileSync('git', ['-C', three, ...args], { encoding: 'utf8' });
const read = file => readFileSync(path.join(root, file), 'utf8');
const names = (text, pattern) => Array.from(text.matchAll(pattern), match => match[1]).sort();
const pages = names(upstream('ls-tree', '--name-only', revision + ':examples'),
  /^(webgpu_[\w-]+)\.html$/gm);
const readme = read('README.md');
const graded = names(readme, /^\| (webgpu_[\w-]+) \|/gm);
const tables = read('docs/parity.md').split('### Pages\n')[1].split('\n## ')[0];
const excluded = names(tables, /^\| `(webgpu_[\w-]+)` \| N\.A\. \|/gm);
const ignored = names(tables, /^\| `(webgpu_[\w-]+)` \| [0-9]+ \|/gm);
const declared = [...graded, ...ignored, ...excluded];
const known = new Set(declared);
assert.equal(known.size, declared.length, 'page listed twice or in overlapping categories');
for (const name of declared) assert.ok(pages.includes(name), 'unknown upstream page: ' + name);
const headline = readme.match(/\*\*Status: (\d+) of (\d+) gradeable .*?\((\d+) N\.A\.\)/);
assert.deepEqual(headline?.slice(1).map(Number),
  [graded.length, pages.length - excluded.length, excluded.length], 'README coverage drift');

const stems = (dir, suffix) => readdirSync(path.join(root, dir))
  .filter(name => name.startsWith('webgpu_') && name.endsWith(suffix))
  .map(name => name.slice(0, -suffix.length)).sort();
const examples = new Set(stems('examples', '.rs'));
assert.deepEqual(graded, stems('docs/gallery', '.jpg'), 'gallery thumbnails differ from graded pages');
for (const name of [...graded, ...ignored]) {
  assert.ok(examples.has(name), 'missing example: ' + name);
}
assert.deepEqual(graded, stems('web/manifests', '.json'), 'web manifests differ from graded pages');
assert.deepEqual(graded, names(read('web/index.html'), /^\s*"(webgpu_[\w-]+)",?\s*$/gm),
  'browser menu differs from graded pages');
// Hyphens in upstream filenames become underscores in the Rust test name.
const tests = readdirSync(path.join(root, 'tests/e2e')).filter(file => file.endsWith('.rs'))
  .map(file => read('tests/e2e/' + file)).join('\n');
const expectedTests = [...graded, ...ignored].map(name => name.replaceAll('-', '_')).sort();
assert.deepEqual(names(tests, /^fn (webgpu_\w+)\(\)/gm), expectedTests,
  'graded and ignored pages must each have an e2e test');
const remaining = pages.filter(name => !known.has(name));
const ungraded = remaining.filter(name => examples.has(name));
const missing = remaining.filter(name => !examples.has(name));
const categories = { graded, ignored, excluded, ungraded, missing };
const counts = Object.fromEntries(Object.entries(categories).map(([k, v]) => [k, v.length]));
console.log(JSON.stringify({ revision, total: pages.length, counts, ...categories }, null, 2));
