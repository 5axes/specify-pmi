import { test } from 'node:test';
import assert from 'node:assert/strict';
import { expand, indexAnalysis } from '../src/specify/selection.ts';

const plane = (id) => ({ id, kind: 'plane', area: 1, centroid: [0, 0, 0], direction: [0, 0, 1] });

test('a coplanar pick selects quiddity\'s coplanar group, and a face in none alone', () => {
  // Faces 1 and 3 are one group; 2 lies in the same plane in the picture but quiddity puts it
  // in another (another body), so it is not picked with them.
  const analysis = {
    faces: [plane(1), plane(2), plane(3), { id: 4, kind: 'cylinder', area: 1, centroid: [0, 0, 0] }],
    features: [],
    datum_candidates: { planes: [{ faces: [3, 1] }, { faces: [2] }] },
  };
  const index = indexAnalysis(analysis);
  assert.deepEqual(expand(index, 1, 'coplanar'), [1, 3]);
  assert.deepEqual(expand(index, 3, 'coplanar'), [1, 3]);
  assert.deepEqual(expand(index, 2, 'coplanar'), [2]);
  assert.deepEqual(expand(index, 4, 'coplanar'), [4]);
  // An analysis without candidates picks the face alone.
  assert.deepEqual(expand(indexAnalysis({ ...analysis, datum_candidates: undefined }), 1, 'coplanar'), [1]);
});
