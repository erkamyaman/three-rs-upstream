// Offline LOD generation for examples/webgpu_compute_rasterizer_ibl.rs.
// Run THREE_JS_DIR=/path/to/three.js node tools/prepare-rasterizer-ibl.mjs
// with the same checkout as the grader (5f610f5). The generated file stays
// under target/. No downloads, vendor edits, screenshots or shader captures.
import { createHash } from 'node:crypto';
import { readFile, mkdir, writeFile } from 'node:fs/promises';
import { homedir } from 'node:os';
import { resolve } from 'node:path';
import { pathToFileURL, fileURLToPath } from 'node:url';

const base = pathToFileURL(resolve(process.env.THREE_JS_DIR || homedir() + '/src/vendor/three.js') + '/');
const examples = new URL('examples/', base);
const target = new URL('../target/helmet-ibl/meshlets.bin', import.meta.url);
const sha = bytes => createHash('sha256').update(bytes).digest('hex');

async function verified(relative, expected) {
  const bytes = await readFile(new URL(relative, examples));
  if (sha(bytes) !== expected) throw new Error('Unexpected ' + relative + '. Use the pinned three.js checkout.');
  return bytes;
}

const helmet = 'models/gltf/DamagedHelmet/glTF/DamagedHelmet.';
const gltf = JSON.parse(await verified(helmet + 'gltf', 'efe99dfac198094a30c71dc02a4d3421f0eef6bf335aeb695daa4d62134cd93f'));
const bytes = await verified(helmet + 'bin', '61b33ead6aa3de23f39f02aaf0965bc3988575716a768f45b15d5ea3fb783fdf');
const clusterizer = 'jsm/libs/meshopt_clusterizer.module.js';
const simplifier = 'jsm/libs/meshopt_simplifier.module.js';
await verified(clusterizer, '07f08ffbee4400f0fc2cbf5df5870eb75cf7a16b5311427c8026c7be9815994e');
await verified(simplifier, '614402ffac05c8a40711f0d9a5d9a904dadc3ee2e7ed56d4568751dbd7fc8c35');
const { MeshoptClusterizer: cluster } = await import(new URL(clusterizer, examples));
const { MeshoptSimplifier: simplify } = await import(new URL(simplifier, examples));
const THREE = await import(new URL('build/three.module.js', base));
await Promise.all([cluster.ready, simplify.ready]);

// This glTF has one primitive, four tightly packed accessors and a single
// z-up rotation. Apply the same world transform as the original page.
function attribute(index, ArrayType) {
  const view = gltf.bufferViews[index];
  return new ArrayType(bytes.buffer, bytes.byteOffset + view.byteOffset, view.byteLength / ArrayType.BYTES_PER_ELEMENT);
}
const geometry = new THREE.BufferGeometry();
geometry.setAttribute('position', new THREE.BufferAttribute(attribute(1, Float32Array), 3));
geometry.setAttribute('normal', new THREE.BufferAttribute(attribute(2, Float32Array), 3));
geometry.applyMatrix4(new THREE.Matrix4().makeRotationFromQuaternion(
  new THREE.Quaternion().fromArray(gltf.nodes[0].rotation)));
geometry.computeBoundingSphere();
const positions = geometry.attributes.position.array;
const normals = geometry.attributes.normal.array;
const uvs = attribute(3, Float32Array);
const vertices = positions.length / 3;
const attributes = new Float32Array(vertices * 5);
for (let v = 0; v < vertices; v++) {
  attributes.set(normals.subarray(v * 3, v * 3 + 3), v * 5);
  attributes.set(uvs.subarray(v * 2, v * 2 + 2), v * 5 + 3);
}
const targets = [
  [1, 0, 0.25, 0.5, []],
  [0.55, 0.004, 0.2, 0.35, ['RegularizeLight']],
  [0.25, 0.015, 0.12, 0.2, ['RegularizeLight']],
  [0.1, 0.05, 0.08, 0.12, ['RegularizeLight']],
  [0.04, 0.14, 0.04, 0.06, ['Regularize', 'Permissive']],
  [0.015, 0.3, 0.02, 0.03, ['Regularize', 'Permissive']],
];
let indices = new Uint32Array(attribute(0, Uint16Array));
const initial = indices.length;
const scale = simplify.getScale(positions, 3);
let error = 0;
const header = Buffer.alloc(16 + targets.length * 8);
header.write('IBL1');
header.writeUInt32LE(vertices, 4);
header.writeDoubleLE(geometry.boundingSphere.radius * 1.05, 8);
const chunks = [];
for (const [level, [ratio, tolerance, n, uv, flags]] of targets.entries()) {
  if (level > 0) {
    const size = Math.max(3, Math.floor(initial * ratio / 3) * 3);
    const [next, distance] = simplify.simplifyWithAttributes(indices, positions, 3, attributes,
      5, [n, n, n, uv, uv], null, size, tolerance, flags);
    if (next.length >= 3) {
      indices = next;
      error += distance * scale;
    }
  }
  const meshlets = cluster.buildMeshlets(indices, positions, 3, 64, 64, 0.25);
  const bounds = cluster.computeMeshletBounds(meshlets, positions, 3);
  header.writeUInt32LE(meshlets.meshletCount, 16 + level * 8);
  header.writeFloatLE(error, 20 + level * 8);
  for (let i = 0; i < meshlets.meshletCount; i++) {
    const meshlet = cluster.extractMeshlet(meshlets, i);
    const chunk = Buffer.alloc(16 + 64 * 3 * 2);
    const b = bounds[i];
    [b.centerX, b.centerY, b.centerZ, b.radius].forEach((v, k) => chunk.writeFloatLE(v, k * 4));
    // Pad the last chunk with degenerate triangles to keep 64 lanes per group.
    for (let k = 0; k < 64 * 3; k++) {
      chunk.writeUInt16LE(meshlet.vertices[meshlet.triangles[k] ?? 0], 16 + k * 2);
    }
    chunks.push(chunk);
  }
}
if (chunks.length * 64 > 65536) throw new Error('Packed triangle index overflow');
const output = Buffer.concat([header, ...chunks]);
const digest = sha(output);
if (digest !== 'dd41ebe325e12369edba2989d587681149d6a51581bd20249c386eadc0a49bc1') {
  throw new Error('Unexpected meshlet table checksum. No files overwritten.');
}
await mkdir(new URL('.', target), { recursive: true });
await writeFile(target, output);
console.log(chunks.length, 'meshlets, SHA256', digest, fileURLToPath(target));
