import { test } from 'node:test';
import assert from 'node:assert/strict';
import { expand, indexAnalysis } from '../src/specify/selection.ts';

const analysis = {
  faces: [0, 1, 2, 3].map((id) => ({ id, kind: id === 3 ? 'plane' : 'cylinder', radius: 3, centroid: [0, 0, 0] })),
  features: [
    { id: 'holes:0.1.2.3', family: 'holes', record: { diameter: 6, bore_faces: [2, 0] }, faces: [0, 1, 2, 3] },
    { id: 'hole_patterns.set:0.1.2.3', family: 'hole_patterns', record: {}, faces: [0, 1, 2, 3] },
  ],
  existing: [],
};

test('a feature click on a hole selects the bore faces quiddity reports', () => {
  const index = indexAnalysis(analysis);
  // Face 1 is a cylinder of the bore's radius, but not one of the hole's bore faces.
  assert.deepEqual(expand(index, 1, 'feature'), [0, 2]);
  assert.deepEqual(expand(index, 3, 'face'), [3]);
});
