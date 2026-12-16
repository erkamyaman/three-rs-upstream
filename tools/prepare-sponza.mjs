// Optional external assets for webgpu_lightprobes_sponza and webgpu_vxgi_sponza.
// The pinned model index offers a single Sponza variant (glTF).
// https://github.com/KhronosGroup/glTF-Sample-Assets/tree/6927e3f720516e33929f0361d564a2c075f4b3d2/Models/Sponza
import { createHash } from 'node:crypto';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const revision = '6927e3f720516e33929f0361d564a2c075f4b3d2';
const base = 'https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/' + revision + '/Models/Sponza/glTF/';
const dir = new URL('../target/sponza/glTF/', import.meta.url);
const hashes = JSON.parse(await readFile(new URL('sponza.sha256.json', import.meta.url), 'utf8'));
await mkdir(dir, { recursive: true });

async function prepare(name) {
  if (!Object.hasOwn(hashes, name) || !/^[\w-]+\.(?:gltf|bin|png|jpg)$/.test(name)) {
    throw new Error('Unpinned Sponza dependency ' + name);
  }
  const file = new URL(name, dir);
  let bytes;
  let missing = false;
  try {
    bytes = await readFile(file);
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
    missing = true;
    const response = await fetch(base + name, { signal: AbortSignal.timeout(60000) });
    if (!response.ok) throw new Error(name + ' returned HTTP ' + response.status);
    bytes = new Uint8Array(await response.arrayBuffer());
  }
  if (createHash('sha256').update(bytes).digest('hex') !== hashes[name]) {
    throw new Error('Sponza checksum mismatch for ' + name + '. No existing file overwritten.');
  }
  if (missing) await writeFile(file, bytes, { flag: 'wx' });
  return bytes;
}

const model = JSON.parse(new TextDecoder().decode(await prepare('Sponza.gltf')));
const files = [...new Set([...model.buffers, ...model.images].map(entry => entry.uri))];
for (let i = 0; i < files.length; i += 4) {
  await Promise.all(files.slice(i, i + 4).map(prepare));
}
console.log('Verified', files.length + 1, 'Sponza files in', fileURLToPath(dir));
