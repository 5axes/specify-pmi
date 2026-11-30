// #338: callouts laid out again (after a Save) outside the view are brought into it; the test of
// "outside" is the camera's own projection, with a small margin kept clear.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { outsideView } from '../src/specify/look.ts';

test('a callout point beyond the view (or in its edge margin) is outside it; points well inside are not', () => {
  const camera = new THREE.OrthographicCamera(-10, 10, 10, -10, 0.1, 100);
  camera.position.set(0, -50, 0);
  camera.up.set(0, 0, 1);
  camera.lookAt(0, 0, 0);
  camera.updateProjectionMatrix();
  const v = (x, y, z) => new THREE.Vector3(x, y, z);
  assert.equal(outsideView([v(0, 0, 0), v(9, 3, -9)], camera), false, 'inside');
  assert.equal(outsideView([v(0, 0, 0), v(12, 0, 0)], camera), true, 'off to the right');
  assert.equal(outsideView([v(0, 0, 0), v(0, 0, -11)], camera), true, 'below');
  assert.equal(outsideView([v(9.9, 0, 0)], camera), true, 'in the edge margin');
  // Zoomed in (as a person's move does), the same point leaves the view.
  camera.zoom = 2;
  camera.updateProjectionMatrix();
  assert.equal(outsideView([v(9, 3, -9)], camera), true, 'zoomed in, off the view');
  assert.equal(outsideView([], camera), false, 'nothing drawn');
});
