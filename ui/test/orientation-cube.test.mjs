// The view cube's labels read as seen from outside, in the Z-up scene: each face's texture right
// and up, from its texture coordinates, are the viewer's (#338: BoxGeometry's own assume Y up).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cubeGeometry } from '../src/specify/orientation-cube.ts';

const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

test('every face label is upright and unmirrored from outside: sides Z up, TOP from the front, BOTTOM from below the front', () => {
  const box = cubeGeometry();
  const position = box.getAttribute('position');
  const normal = box.getAttribute('normal');
  const uv = box.getAttribute('uv');
  const side = 2 * Math.max(...Array.from(position.array, Math.abs));
  const seen = new Set();
  for (let i = 0; i < position.count; i++) {
    const n = [normal.getX(i), normal.getY(i), normal.getZ(i)].map(Math.round);
    const p = [position.getX(i), position.getY(i), position.getZ(i)];
    // Up: Z on the sides; on TOP the back (+Y), on BOTTOM the front (-Y), as tilted to from FRONT.
    const up = n[2] === 0 ? [0, 0, 1] : [0, n[2], 0];
    const right = cross(up, n); // right × up = outward: read from outside, not mirrored
    const name = n.join(',');
    seen.add(name);
    assert.ok(Math.abs(uv.getX(i) - (0.5 + dot(p, right) / side)) < 1e-6, `face ${name}: texture right is ${right}`);
    assert.ok(Math.abs(uv.getY(i) - (0.5 + dot(p, up) / side)) < 1e-6, `face ${name}: texture up is ${up}`);
  }
  assert.equal(seen.size, 6);
});
