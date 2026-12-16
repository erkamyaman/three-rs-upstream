// Include typed-array edge cases that a random choice of kind can miss.
const emit = (fn, ...args) => console.log(JSON.stringify({ fn, args }));
for (let kind = 0; kind < 8; ++kind) {
  for (const value of [-1.5, -1, -.5, -.1, -.000001, 0, .1, .5, 1, 1.5]) emit('normalized', kind, value);
  for (const value of [-2147483648, -32768, -128, -1, 0, 1, 127, 255, 65535, 4294967295]) {
    emit('denormalized', kind, value);
  }
}
for (const seed of [0, 1, -1, 1234567, 2147483648, 4294967295]) {
  emit('seeded', seed);
  emit('uuid', seed);
  emit('randomInteger', seed, -32, 17);
  emit('randomFloat', seed, 3.5, -4.5);
  emit('randomSpread', seed, 12);
}
for (const url of ['', '/', '/sky.hdr', 'café/木.glb', 'tex.png?q=/x', '../x', '//cdn/x',
  'HTTPS://host/x', 'BlOb:abc', 'DATA:,hi', 'data:no-comma', 'data:,\n', 'blob:a\nb']) {
  emit('urlBase', url);
  for (const base of ['https://host:441/path/', 'HTTP://a/b/', 'assets/']) emit('resolvePath', url, base);
}
for (const first of [0, 10, 25, 60]) {
  for (const second of [0, 7.99, 8, 9.99, 10, 22.49, 22.5, 25, -25, 50]) {
    for (const zoom of [0, .5, 1, 2]) emit('lodSweep', first, second, zoom);
  }
}
for (let kind = 0; kind < 8; ++kind) {
  for (const [w, h] of [[1, 1], [4, 4], [5, 4], [9, 17], [255, 257], [65535, 65535]]) {
    emit('textureBytes', w, h, kind);
  }
}
for (const height of [-2, -1, 0, 1, 2]) {
  for (const gap of [-1, -.000051, -.000049, 0, .000049, .000051, 1]) {
    for (const threshold of [0, 1, 44.9, 45.1, 90, 180]) emit('crease', height, gap, threshold);
  }
}
// Exercise every sRGB component before the sandbox writes its linear byte texture.
for (let i = 0; i < 256; ++i) emit('sandboxRgba', (i << 16) | ((255 - i) << 8) | ((i * 73) & 255));
for (const hex of [0xff0000, 0x0000ff, 0, 0xffffff]) emit('sandboxRgba', hex);
// All powers of two from 2 to 32768, with 1 to 128 threads per group.
// Groups wider than half the input exercise Three's workgroup clamp.
for (let n = 0; n < 15; ++n) {
  for (let w = 0; w < 8; ++w) emit('bitonicTrace', n, w);
}
for (let a = 0; a < 5; ++a) {
  for (let b = 0; b < 5; ++b) emit('varyingPair', a, b);
}
// Cross the first and second workgroup rows at two device limits. Include
// the real 200³ texture and an integer that would lose precision as f32.
for (const [shape, lanes] of [64, 64, 64, 105, 256].entries()) {
  for (const limit of [65535, 131072]) {
    const row = lanes * limit;
    for (const count of [0, 1, lanes - 1, lanes, lanes + 1, row - 1, row, row + 1,
      2 * row, 2 * row + 1, 200 ** 3, 2 ** 24 + 1]) {
      emit('computeDispatch', count, shape, limit);
    }
  }
}
