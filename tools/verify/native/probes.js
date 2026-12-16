// Adapt mutable or typed Three.js inputs to a deterministic call boundary.
import * as math from '../math/MathUtils.js';
import { LoaderUtils } from '../loaders/LoaderUtils.js';

const arrays = [Float32Array, Uint32Array, Uint16Array, Uint8Array,
  Uint8ClampedArray, Int32Array, Int16Array, Int8Array].map(Type => new Type(0));

function draw(seed, fn) {
  const save = Math.random;
  try {
    let initial = true;
    Math.random = () => {
      const next = math.seededRandom(initial ? seed >>> 0 : undefined);
      initial = false;
      return next;
    };
    return fn();
  } finally {
    Math.random = save;
  }
}

/**
 * @param {number} seed
 * @returns {number}
 */
export function seeded(seed) {
  return math.seededRandom(seed >>> 0);
}

/**
 * @param {number} seed
 * @param {number} low
 * @param {number} high
 * @returns {number}
 */
export function randomInteger(seed, low, high) {
  return draw(seed, () => math.randInt(low, high));
}

/**
 * @param {number} seed
 * @param {number} low
 * @param {number} high
 * @returns {number}
 */
export function randomFloat(seed, low, high) {
  return draw(seed, () => math.randFloat(low, high));
}

/**
 * @param {number} seed
 * @param {number} range
 * @returns {number}
 */
export function randomSpread(seed, range) {
  return draw(seed, () => math.randFloatSpread(range));
}

/**
 * @param {number} seed
 * @returns {string}
 */
export function uuid(seed) {
  return draw(seed, () => math.generateUUID());
}

/**
 * @param {number} kind
 * @param {number} value
 * @returns {number}
 */
export function normalized(kind, value) {
  return math.normalize(value, arrays[kind & 7]);
}

/**
 * @param {number} kind
 * @param {number} value
 * @returns {number}
 */
export function denormalized(kind, value) {
  return math.denormalize(value, arrays[kind & 7]);
}

/**
 * @param {string} url
 * @returns {string}
 */
export function urlBase(url) {
  return LoaderUtils.extractUrlBase(url);
}

/**
 * @param {string} url
 * @param {string} base
 * @returns {string}
 */
export function resolvePath(url, base) {
  return LoaderUtils.resolveURL(url, base);
}

import { LOD } from '../objects/LOD.js';
import { Object3D } from '../core/Object3D.js';

// Compare the selected index, visibility and independent distance lookup
// through two updates. The second threshold depends on the first frame.
/**
 * @param {number} first
 * @param {number} second
 * @param {number} zoom
 * @returns {string}
 */
export function lodSweep(first, second, zoom) {
  const lod = new LOD();
  for (const [distance, hysteresis] of [[-25, .1], [0, 0], [10, .2]]) {
    lod.addLevel(new Object3D(), distance, hysteresis);
  }
  const camera = new Object3D();
  camera.zoom = zoom;
  return [first, second].map(z => {
    camera.position.z = z;
    camera.updateMatrixWorld();
    lod.update(camera);
    const selected = lod.getObjectForDistance(Math.abs(z));
    const flags = lod.levels.map(({object}) => Number(object.visible)).join('');
    return [lod.getCurrentLevel(), flags, lod.levels.findIndex(x => x.object === selected)].join('/');
  }).join(',');
}

import { getByteLength } from '../extras/TextureUtils.js';
import { BufferGeometry } from '../core/BufferGeometry.js';
import { Float32BufferAttribute } from '../core/BufferAttribute.js';
import { EdgesGeometry } from '../geometries/EdgesGeometry.js';
import { WireframeGeometry } from '../geometries/WireframeGeometry.js';

/**
 * @param {number} width
 * @param {number} height
 * @param {number} kind
 * @returns {number}
 */
export function textureBytes(width, height, kind) {
  const formats = [1023, 33776, 33779, 35841, 37809, 37814, 37820, 37821];
  return getByteLength(width & 65535, height & 65535, formats[kind & 7], 1009);
}

// Folded planes, open boundaries, repeated vertices and near-coincident
// endpoints. Compare every emitted float32 word, including endpoint order.
/**
 * @param {number} height
 * @param {number} gap
 * @param {number} threshold
 * @returns {string}
 */
export function crease(height, gap, threshold) {
  const geometry = new BufferGeometry();
  geometry.setAttribute('position', new Float32BufferAttribute([
    0, 0, 0, 1, 0, 0, 0, 1, 0,
    1, gap, 0, 0, gap, 0, 0, -1, height,
  ], 3));
  const words = g => new Uint32Array(g.attributes.position.array.buffer).join(',');
  return words(new EdgesGeometry(geometry, threshold)) + '/' + words(new WireframeGeometry(geometry));
}

import { Color } from '../math/Color.js';

/** @param {number} hex
 * @returns {string} */
export function sandboxRgba(hex) {
  const color = new Color(hex >>> 0);
  return [Math.floor(color.r * 255), Math.floor(color.g * 255),
    Math.floor(color.b * 255), 255].join(',');
}

import { instancedArray } from 'three/tsl';
import { BitonicSort } from '../../examples/jsm/gpgpu/BitonicSort.js';

/**
 * Capture the dispatches made by Three itself, including the final copy
 * when the last operation left the sorted keys in temporary storage.
 * @param {number} size
 * @param {number} group
 * @returns {string}
 */
export function bitonicTrace(size, group) {
  const count = 2 << ((size >>> 0) % 15);
  const workgroupSize = 1 << (group & 7);
  const sort = new BitonicSort(null, instancedArray(count, 'uint'), { workgroupSize });
  const names = new Map([
    [sort.swapLocalFn, 'swap'], [sort.setAlgoFn, 'next'],
    [sort.alignFn, 'align'], [sort.resetFn, 'reset'],
  ]);
  for (const buffer of ['Data', 'Temp']) {
    names.set(sort.flipGlobalNodes[buffer], 'flip' + buffer);
    names.set(sort.disperseGlobalNodes[buffer], 'disperse' + buffer);
    names.set(sort.disperseLocalNodes[buffer], 'local' + buffer);
  }
  const trace = [sort.dispatchSize, sort.workgroupSize, sort.swapOpCount, sort.stepCount];
  sort.compute({ compute(node) {
    if (!names.has(node)) throw new Error('unexpected bitonic dispatch');
    trace.push(names.get(node));
  } });
  return trace.join(',');
}

import WGSLNodeBuilder from '../renderers/webgpu/nodes/WGSLNodeBuilder.js';
import NodeVarying from '../nodes/core/NodeVarying.js';

// A second UV with its own sampling rule catches accidental reuse of
// the first varying's interpolation or location within the same shader.
const rules = [[null, null], ['perspective', 'centroid'], ['perspective', 'sample'],
  ['flat', 'first'], ['flat', 'either']];

/**
 * @param {number} first
 * @param {number} second
 * @returns {string}
 */
export function varyingPair(first, second) {
  const builder = new WGSLNodeBuilder(null, {});
  builder.varyings = [first, second].map((index, i) => {
    const rule = rules[(index >>> 0) % rules.length];
    const varying = new NodeVarying(i ? 'uvB' : 'uvA', 'vec2', ...rule);
    varying.needsInterpolation = true;
    return varying;
  });
  return builder.getVaryings('fragment').replace(/\s+/g, '');
}

import WebGPUBackend from '../renderers/webgpu/WebGPUBackend.js';

// Capture the actual command issued by Three without creating a GPU device.
// Shapes fit WebGPU's 256-lane limit. Leave room for the padded final row
// when a generated count is close to the end of the u32 index range.
const groups = [[64, 1, 1], [8, 8, 1], [4, 4, 4], [3, 5, 7], [16, 16, 1]];

/**
 * @param {number} count
 * @param {number} shape
 * @param {number} limit
 * @returns {string}
 */
export function computeDispatch(count, shape, limit) {
  const backend = new WebGPUBackend();
  backend.device = { limits: { maxComputeWorkgroupsPerDimension: limit === 131072 ? 131072 : 65535 } };
  const node = { count: count & 0x7fffffff, workgroupSize: groups[(shape >>> 0) % groups.length] };
  const group = {}, pipeline = {}, calls = [];
  backend.get(pipeline).pipeline = {};
  backend.get(group).passEncoderGPU = {
    setPipeline() {},
    dispatchWorkgroups(x, y, z) { calls.push([x, y, z]); },
  };
  backend.compute(group, node, [], pipeline);
  if (calls.length !== 1) throw new Error('expected exactly one dispatch');
  return calls[0].join(',');
}
