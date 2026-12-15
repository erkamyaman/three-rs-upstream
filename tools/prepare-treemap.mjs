// Optional data for the d3_treemap_labels example and tests. No gallery clone needed.
// FileAttachment("flare.json") from https://observablehq.com/@d3/treemap/2
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const source = 'https://static.observableusercontent.com/files/320319adbe9bc55f48decd5ac50240eb20a281129a3bf74dddec2e06cc751f75332ed152518f30160e9764e5aaf3343df10987252d7a41c1e912681dd7d1530d';
const hash = 'bd7fac7da13d2c56f074abfd34abcdabdeffec92865434573740c053c2a55afc';
const gallery = new URL('../target/d3-gallery/', import.meta.url);
const file = new URL('notebooks/hierarchies/treemap.v2/files/flare.json', gallery);
const check = bytes => {
  if (createHash('sha256').update(bytes).digest('hex') !== hash) {
    throw new Error('Unexpected flare.json checksum. No files overwritten.');
  }
};

try {
  check(await readFile(file));
} catch (error) {
  if (error.code !== 'ENOENT') throw error;
  const response = await fetch(source, { signal: AbortSignal.timeout(30000) });
  if (!response.ok) throw new Error('Downloading flare.json returned ' + response.status);
  const bytes = new Uint8Array(await response.arrayBuffer());
  check(bytes);
  await mkdir(new URL('.', file), { recursive: true });
  await writeFile(file, bytes, { flag: 'wx' });
}
console.log('Verified flare.json under', fileURLToPath(gallery));
