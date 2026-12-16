// Called by prepare-materialx.py on the verified ShaderBall + MikkTSpace.
// Expand indices exactly as BufferGeometryUtils.computeMikkTSpaceTangents
// does before computing the tangent and reversing its glTF handedness.
import { readFile, writeFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

const [, , examples, target] = process.argv;
const mikk = await import(pathToFileURL(examples + '/jsm/libs/mikktspace.module.js'));
await mikk.ready;
const glb = await readFile(examples + '/models/gltf/ShaderBall.glb');
const end = 20 + glb.readUInt32LE(12);
const doc = JSON.parse(glb.subarray(20, end).toString());
const start = end + 8;
const chunks = [];
for (const { primitives: [mesh] } of doc.meshes) {
  const ids = doc.accessors[mesh.indices];
  const offset = start + doc.bufferViews[ids.bufferView].byteOffset + ids.byteOffset;
  const indices = new Uint16Array(glb.buffer, glb.byteOffset + offset, ids.count);
  function expand(name, channels, unsigned) {
    const attr = doc.accessors[mesh.attributes[name]];
    const view = doc.bufferViews[attr.bufferView];
    const data = new Float32Array(ids.count * channels);
    for (let i = 0; i < indices.length; i++) {
      const base = start + view.byteOffset + attr.byteOffset + indices[i] * view.byteStride;
      for (let k = 0; k < channels; k++) {
        const pos = base + k * 2;
        data[i * channels + k] = unsigned ? glb.readUInt16LE(pos) / 65535 : Math.max(glb.readInt16LE(pos) / 32767, -1);
      }
    }
    return data;
  }
  const tangents = mikk.generateTangents(expand('POSITION', 3), expand('NORMAL', 3), expand('TEXCOORD_0', 2, true));
  for (let i = 3; i < tangents.length; i += 4) tangents[i] *= -1;
  chunks.push(Buffer.from(tangents.buffer, tangents.byteOffset, tangents.byteLength));
}
await writeFile(target, Buffer.concat(chunks));
