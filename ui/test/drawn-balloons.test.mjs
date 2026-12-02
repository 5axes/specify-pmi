// Inspection balloons on the drawn callouts: the numbers are the engine's (the file's own, or for an
// unsaved callout the one Save will write); each callout is drawn where the engine places it, the same before and after Save.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { pathToFileURL } from 'node:url';
import { requireEngine } from './engine-path.mjs';
import { drawnBalloons, oneViewFile, oneViewLabels, reviewDrawnFromScene, scenePendingState } from '../src/specify/one-view.ts';
import { assertNear } from './near.mjs';
import { bundleSpecifyRuntime, fakeDom } from './fake-dom.mjs';
import { drawnViews, EDGE_ON, partCentre } from '../src/specify/drawn.ts';
import { ranges } from '../src/specify/characteristics.ts';

const { modulePath, wasmPath } = requireEngine();
const wasm = await import(pathToFileURL(modulePath).href);
await wasm.default({ module_or_path: readFileSync(wasmPath) });

test('a drawn item carries its link\'s number; items with none, and no scene, have no balloon', () => {
  const drawn = { links: { a: { faces: [], number: 4 }, b: { faces: [] }, c: { faces: [], number: 12 } } };
  assert.deepEqual([...drawnBalloons(drawn)], [['a', [4]], ['c', [12]]]);
  assert.equal(drawnBalloons(null).size, 0);
});

// The bracket with a datum frame and the five general dimensions called out, as the editor holds it.
const answers = {
  'part.general_tolerance': 'ISO 2768-m', 'part.edges': 'Deburr only', 'datum.A': [0], 'datum.B': [2], 'datum.C': [8],
  'part.process': 'sheet metal',
  'extra.1': { faces: [6], kind: 'distance', value: '±0.1', reference: [0] },
  'extra.2': { faces: [4], kind: 'distance', value: '±0.1', reference: [2] },
  'extra.3': { faces: [3], kind: 'distance', value: '±0.3', reference: [0] },
  'extra.4': { faces: [7], kind: 'distance', value: '±0.3', reference: [2] },
  'extra.5': { faces: [8], kind: 'distance', value: '±0.3', reference: [9] },
  'datum.A.flatness': 'none', 'datum.B.control': 'none', 'datum.C.control': 'none',
};
const bytes = gunzipSync(readFileSync('../tests/fixtures/parts/sheet-metal/bent-bracket.step.gz'));
const numbers = (scene) => Object.values(scene.specify).flatMap((v) => (typeof v.number === 'number' ? [v.number] : [])).sort((a, b) => a - b);

test('planned numbers: the engine\'s for the unsaved callouts are the numbers Save writes', () => {
  const eng = new wasm.IntentEngine('bent-bracket.step', bytes);
  try {
    const planned = JSON.parse(eng.pmiScene(JSON.stringify({ answers, auto: [] })));
    assert.deepEqual(numbers(planned), [1, 2, 3, 4, 5, 6, 7, 8]);
    const saved = JSON.parse(eng.edit(JSON.stringify({ fill: answers })));
    assert.ok(saved.written);
    const after = JSON.parse(wasm.pmiScene(new Uint8Array(saved.bytes), undefined));
    assert.deepEqual(numbers(after), numbers(planned));
    // Each datum keeps its number and the dimensions carry theirs, item by item.
    for (const letter of ['A', 'B', 'C']) assert.equal(after.specify[`datum:${letter}`].number, planned.specify[`datum:${letter}`].number);
    // The drawn links carry them, so the balloons do.
    const read = reviewDrawnFromScene(planned, JSON.parse(eng.snapshot()).analysis);
    assert.ok(read.ok, read.reason);
    assert.deepEqual([...drawnBalloons(read.value)].map(([, n]) => n[0]).sort((a, b) => a - b), [1, 2, 3, 4, 5, 6, 7, 8]);
  } finally { eng.free?.(); }
});

// What the editor shows before Save when ``kept`` of the datum frame's suggestions are kept (Save writes
// them and the call-outs); the rest are shown as suggestions Save does not write.
const datumFrame = ['part.general_tolerance', 'part.edges', 'part.process', 'datum.A', 'datum.B', 'datum.C', 'datum.A.flatness', 'datum.B.control', 'datum.C.control'];
const calls = Object.fromEntries(Object.entries(answers).filter(([id]) => id.startsWith('extra.')));
const flow = (kept) => {
  const suggested = datumFrame.filter((id) => !kept.includes(id));
  return { suggested, fill: Object.fromEntries(Object.entries(answers).filter(([id]) => !suggested.includes(id))) };
};

// Before Save the engine draws what Save writes as Save's own plan, laid out as Save lays it out, and the suggestions
// shown around it (#348; quiddity 0.7.0-rc.8: one layout engine), so each callout is where the file Save writes draws
// it, for a part with no PMI presentation of its own (this bracket).
for (const [name, kept, count] of [['kept', datumFrame, 8], ['not kept', [], 5]]) {
  test(`every callout is drawn identically before and after Save, where the engine places it (suggestions ${name})`, () => {
    const eng = new wasm.IntentEngine('bent-bracket.step', bytes);
    // The engine's presentation, as the 3D view draws it (#335: the view lays nothing out itself).
    const lay = (scene, analysis) => {
      const read = reviewDrawnFromScene(scene, analysis);
      assert.ok(read.ok, read.reason);
      return read.value;
    };
    // What a callout is drawn as: its strokes (its text's glyphs among them) and fills, whatever it is named. A
    // saved file states its text as strokes only, so the live scene's text strings and roles are not compared.
    const drawing = (pmi) => new Map(Object.entries(pmi.presentation.items).flatMap(([item, gs]) => {
      const number = pmi.links[item]?.number;
      // As JSON (absent fields dropped, as the layout serialises them).
      return number ? [[number, JSON.parse(JSON.stringify(gs.map(({ polylines, triangles }) => ({ polylines, triangles }))))]] : [];
    }));
    const { suggested, fill } = flow(kept);
    try {
      const { analysis } = JSON.parse(eng.snapshot());
      const before = lay(JSON.parse(eng.pmiScene(JSON.stringify({ answers, auto: suggested, suggested }))), analysis);
      const saved = JSON.parse(eng.edit(JSON.stringify({ fill })));
      assert.ok(saved.written);
      const eng2 = new wasm.IntentEngine('bent-bracket.specified.step', new Uint8Array(saved.bytes));
      try {
        const snap = JSON.parse(eng2.snapshot());
        // The suggestions not kept are still shown after Save, as suggestions.
        const shown = { ...Object.fromEntries(suggested.map((id) => [id, answers[id]])), ...snap.analysis.resume?.answers ?? {} };
        const raw = JSON.parse(eng2.pmiScene(JSON.stringify({ answers: shown, auto: suggested, suggested })));
        const after = lay(raw, snap.analysis);
        const [was, now] = [drawing(before), drawing(after)];
        assert.deepEqual([...now.keys()].sort((a, b) => a - b), [...was.keys()].sort((a, b) => a - b), 'the same numbered callouts');
        assert.deepEqual([...was.keys()].sort((a, b) => a - b), Array.from({ length: count }, (_, i) => i + 1));
        // The same to a micrometre: the layout's coordinates are computed (#320).
        for (const [number, geometry] of was) assertNear(now.get(number), geometry, `callout ${number} is drawn the same`, { absolute: 1e-6, relative: 0 });
        // Specify wrote them, and the file says so.
        for (const item of Object.keys(after.presentation.items)) {
          if (after.links[item]?.number) assert.equal(after.links[item].written, true, `${item} is marked as written by Specify`);
        }
        // A suggestion not kept is drawn, before and after Save, with no number and so no balloon.
        for (const pmi of [before, after]) {
          for (const id of suggested.filter((q) => /^datum\.[A-Z]$/.test(q))) {
            const item = `datum:${id.slice('datum.'.length)}`;
            assert.ok(pmi.presentation.items[item], `${item} is drawn`);
            assert.equal(pmi.links[item]?.number, undefined, `${item} has no number`);
            assert.equal(drawnBalloons(pmi).has(item), false, `${item} has no balloon`);
          }
        }
      } finally { eng2.free?.(); }
    } finally { eng.free?.(); }
  });

  test(`after Save every callout is drawn as the file Save wrote draws it, numbered as before (suggestions ${name})`, () => {
    const eng = new wasm.IntentEngine('bent-bracket.step', bytes);
    const lay = (scene, analysis) => {
      const read = reviewDrawnFromScene(scene, analysis);
      assert.ok(read.ok, read.reason);
      return read.value;
    };
    const drawing = (pmi) => new Map(Object.entries(pmi.presentation.items).flatMap(([item, gs]) => {
      const number = pmi.links[item]?.number;
      return number ? [[number, JSON.parse(JSON.stringify(gs.map(({ polylines, triangles }) => ({ polylines, triangles }))))]] : [];
    }));
    const { suggested, fill } = flow(kept);
    try {
      const { analysis } = JSON.parse(eng.snapshot());
      const before = lay(JSON.parse(eng.pmiScene(JSON.stringify({ answers, auto: suggested, suggested }))), analysis);
      const saved = JSON.parse(eng.edit(JSON.stringify({ fill })));
      assert.ok(saved.written);
      const eng2 = new wasm.IntentEngine('bent-bracket.specified.step', new Uint8Array(saved.bytes));
      try {
        const snap = JSON.parse(eng2.snapshot());
        const shown = { ...Object.fromEntries(suggested.map((id) => [id, answers[id]])), ...snap.analysis.resume?.answers ?? {} };
        const after = lay(JSON.parse(eng2.pmiScene(JSON.stringify({ answers: shown, auto: suggested, suggested }))), snap.analysis);
        // The file's own graphics, as any other reader of it sees them.
        const file = lay(JSON.parse(wasm.pmiScene(new Uint8Array(saved.bytes), undefined)), snap.analysis);
        const [was, now, written] = [drawing(before), drawing(after), drawing(file)];
        assert.deepEqual([...now.keys()].sort((a, b) => a - b), [...was.keys()].sort((a, b) => a - b), 'the same numbered callouts');
        assert.deepEqual([...was.keys()].sort((a, b) => a - b), Array.from({ length: count }, (_, i) => i + 1));
        assert.deepEqual([...written.keys()].sort((a, b) => a - b), [...now.keys()].sort((a, b) => a - b), 'the file draws each numbered callout');
        for (const [number, geometry] of written) assertNear(now.get(number), geometry, `callout ${number} is drawn as the file draws it`, { absolute: 1e-6, relative: 0 });
        for (const item of Object.keys(after.presentation.items)) {
          if (after.links[item]?.number) assert.equal(after.links[item].written, true, `${item} is marked as written by Specify`);
        }
      } finally { eng2.free?.(); }
    } finally { eng.free?.(); }
  });
}

test('the numbers shown for the call-outs, the suggestions not kept, are the numbers Save writes', () => {
  const eng = new wasm.IntentEngine('bent-bracket.step', bytes);
  try {
    const { suggested, fill } = flow([]);
    const planned = JSON.parse(eng.pmiScene(JSON.stringify({ answers, auto: suggested, suggested })));
    assert.deepEqual(numbers(planned), [1, 2, 3, 4, 5]);
    for (const letter of ['A', 'B', 'C']) assert.equal(planned.specify[`datum:${letter}`].number, undefined);
    const saved = JSON.parse(eng.edit(JSON.stringify({ fill })));
    const file = JSON.parse(wasm.pmiScene(new Uint8Array(saved.bytes), undefined));
    // Item by item: each call-out's number, by its faces, is the one written.
    const byFaces = (scene) => Object.fromEntries((scene.pmi.pmi.dimensions ?? []).map((row) => [JSON.stringify(row.value.kind), scene.specify[row.id]?.number]));
    assert.deepEqual(byFaces(file), byFaces(planned));
  } finally { eng.free?.(); }
});

test('a called-out dimension drawn before Save covers its fallback label (no second, undrawn mark)', () => {
  const eng = new wasm.IntentEngine('bent-bracket.step', bytes);
  try {
    const { analysis } = JSON.parse(eng.snapshot());
    const { suggested } = flow([]);
    const scene = JSON.parse(eng.pmiScene(JSON.stringify({ answers, auto: suggested, suggested })));
    const read = reviewDrawnFromScene(scene, analysis);
    assert.ok(read.ok, read.reason);
    const pending = new Map(Object.entries(calls).map(([id, value]) => [id, { kind: 'fill', id, value, text: value.value }]));
    const file = oneViewFile(read.value, analysis, [], pending);
    const { coveredQuestions, unsavedItems } = scenePendingState(file, pending);
    const labels = oneViewLabels(null, analysis, [], file, pending, answers, new Set(), false).labels;
    for (const id of Object.keys(calls)) {
      const item = Object.keys(file.drawn.presentation.items).find((i) => file.drawn.links[i]?.question === id);
      assert.ok(item, `${id} is drawn, and its drawn item answers ${id}`);
      assert.ok(unsavedItems.has(item), `${id}'s callout is drawn as unsaved`);
      assert.ok(coveredQuestions.has(id), `${id} is covered by its drawn callout`);
      // The fallback label stands for the same question, so the panel's coverage leaves it out.
      assert.ok(labels.some((l) => l.id === `pending:${id}` && l.question === id));
      assert.equal(file.extras.has(`drawing:${item}`), false, `${id} is not listed as a drawing annotation`);
    }
  } finally { eng.free?.(); }
});

// A part's scene with ``given`` answered and Specify's suggestions all kept (the editor's "Keep all"), and the
// balloons the 3D view's drawn layer places on it, each with its item and ring (world points, in its plane).
async function placedBalloons(file, bytes, given) {
  const { THREE, createDrawnLayer } = await bundleSpecifyRuntime();
  const eng = new wasm.IntentEngine(file, bytes);
  let drawn;
  let mesh;
  try {
    const snap = JSON.parse(eng.snapshot());
    const { analysis } = snap;
    mesh = snap.mesh;
    const all = JSON.parse(wasm.acceptDefaults(JSON.stringify(analysis), JSON.stringify(given)));
    const read = reviewDrawnFromScene(JSON.parse(eng.pmiScene(JSON.stringify({ answers: all, auto: [] }))), analysis);
    assert.ok(read.ok, read.reason);
    drawn = read.value;
  } finally { eng.free?.(); }
  return { drawn, mesh, ...(await balloonsOn(drawn, mesh)) };
}

// The balloons the 3D view's drawn layer places on a drawn scene, each with its item and ring (world points, in its plane).
async function balloonsOn(drawn, mesh) {
  const { THREE, createDrawnLayer } = await bundleSpecifyRuntime();
  const numbered = drawnBalloons(drawn);
  const itemOf = new Map([...numbered].map(([item, n]) => [ranges(n), item]));
  const prevDocument = globalThis.document;
  globalThis.document = fakeDom();
  const scene = new THREE.Scene();
  let balloons;
  try {
    const camera = new THREE.OrthographicCamera();
    const [lo, hi] = mesh.bbox;
    const nav = { scene, camera, diagonal: Math.hypot(...[0, 1, 2].map((k) => hi[k] - lo[k])), size: () => [800, 600], onFrame() {} };
    const layer = createDrawnLayer(nav, globalThis.document.createElement('div'), { onClick() {}, centre: partCentre(mesh.positions) });
    layer.setBalloons(numbered);
    layer.set(drawn);
    // Each balloon: its number (a tag no pointer reaches) and the ring drawn just before it.
    balloons = scene.children.flatMap((o, i) => {
      const inner = o.isCSS2DObject ? o.element.firstElementChild : null;
      if (inner?.style.pointerEvents !== 'none') return [];
      const a = scene.children[i - 1].geometry.attributes.instanceStart;
      const ring = Array.from({ length: a.count }, (_, k) => [a.getX(k), a.getY(k), a.getZ(k)]);
      return [{ label: inner.textContent, item: itemOf.get(inner.textContent), ring, normal: unitv(crossp(sub(ring[5], ring[0]), sub(ring[15], ring[0]))) }];
    });
    layer.dispose();
  } finally { globalThis.document = prevDocument; }
  return { numbered, balloons };
}
const sub = (p, q) => [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
const dotp = (p, q) => p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
const crossp = (p, q) => [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
const unitv = (p) => { const l = Math.hypot(...p); return p.map((x) => x / l); };
// A graphic's text cells, each as its four corners.
const textCells = (g) => (g.textPlacements ?? []).filter((t) => t.cellBox && g.text[t.textIndex ?? 0]?.trim()).map((t) => {
  const x = unitv(t.xAxis);
  const y = unitv(crossp(t.normal, x));
  const [[u0, v0], [u1, v1]] = t.cellBox;
  const at = (u, v) => [0, 1, 2].map((k) => t.origin[k] + x[k] * u + y[k] * v);
  return { text: g.text[t.textIndex ?? 0], normal: unitv(t.normal), ring: [at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1)] };
});
// Points' box seen along ``right`` and ``up``.
const rectOf = (points, right, up) => {
  const u = points.map((p) => dotp(p, right));
  const v = points.map((p) => dotp(p, up));
  return { x0: Math.min(...u), x1: Math.max(...u), y0: Math.min(...v), y1: Math.max(...v) };
};

// A reopened file's balloons stand where they stood before Save, at the same size: the engine's layout of what the
// file states is recognised in its callouts, stroke for stroke, and gives them back the roles and text placements the
// balloon is placed from (rc.7). And one balloon size for the part: the largest text height of the engine's callouts.
for (const [name, file, bytes, given] of [
  ['GRM-03 thumbwheel, Paul\'s answers', 'GRM-03_thumbwheel_drive_screw.step', () => readFileSync('../tests/fixtures/parts/GRM-03_thumbwheel_drive_screw.step'), {
    'diameter.fit:turned_steps:12': 'h6', 'diameter.fit:turned_steps:3': 'knurl:straight', 'part.material': 'Brass CZ121 (CW614N)',
  }],
  ['mounting plate, Keep all', 'mounting_plate.step', () => gunzipSync(readFileSync('test/fixtures/mounting_plate.step.gz')), {}],
]) {
  test(`${name}: every balloon is in the same place and the same size before Save and after Save and reopen`, async () => {
    const eng = new wasm.IntentEngine(file, bytes());
    let before; let after; let mesh;
    try {
      const snap = JSON.parse(eng.snapshot());
      mesh = snap.mesh;
      const all = JSON.parse(wasm.acceptDefaults(JSON.stringify(snap.analysis), JSON.stringify(given)));
      const read = reviewDrawnFromScene(JSON.parse(eng.pmiScene(JSON.stringify({ answers: all, auto: [] }))), snap.analysis);
      assert.ok(read.ok, read.reason);
      before = read.value;
      const saved = JSON.parse(eng.edit(JSON.stringify({ fill: all })));
      assert.ok(saved.written);
      const eng2 = new wasm.IntentEngine(file.replace('.step', '.specified.step'), new Uint8Array(saved.bytes));
      try {
        const snap2 = JSON.parse(eng2.snapshot());
        const reread = reviewDrawnFromScene(JSON.parse(eng2.pmiScene(JSON.stringify({ answers: snap2.analysis.resume?.answers ?? {}, auto: [] }))), snap2.analysis);
        assert.ok(reread.ok, reread.reason);
        after = reread.value;
      } finally { eng2.free?.(); }
    } finally { eng.free?.(); }
    const [was, now] = [(await balloonsOn(before, mesh)).balloons, (await balloonsOn(after, mesh)).balloons];
    assert.ok(was.length >= 5, `the callouts are ballooned (${was.length})`);
    const byLabel = (bs) => new Map(bs.map((b) => [b.label, b.ring]));
    const [w, n] = [byLabel(was), byLabel(now)];
    assert.deepEqual([...n.keys()].sort(), [...w.keys()].sort(), 'the same balloons');
    // Its ring the same to a micrometre: where it stands and how big it is (#320: computed, compared with a tolerance).
    for (const [label, ring] of w) assertNear(n.get(label), ring, `balloon ${label}`, { absolute: 1e-6, relative: 0 });
    // One size: every single-number balloon's ring is as tall as every other's.
    const height = (ring) => Math.hypot(...sub(ring[10], ring[0]));
    const heights = was.map((b) => height(b.ring));
    // The rings are stored as float32 vertices (about 1e-5 mm at 100 mm from the origin).
    for (const h of heights) assert.ok(Math.abs(h - heights[0]) < 1e-5 * heights[0], `balloon heights ${heights.map((x) => x.toFixed(6)).join(', ')}`);
  });
}

// text-to-cad's mounting plate, as #346's pictures drew it: on its Bottom view the 76's balloon and datum B's
// sat on each other, the two callouts on parallel planes 4 mm apart (z 4 and z 8), each placed clear only of
// what was in its own plane. Checked in the axis views (the view tabs); an oblique view is not.
test('mounting plate: no balloon overlaps another balloon or any callout text in the axis views that show both', async () => {
  const { drawn, mesh, numbered, balloons } = await placedBalloons('mounting_plate.step',
    gunzipSync(readFileSync('test/fixtures/mounting_plate.step.gz')), { 'part.locating': 'position tolerances' });
  assert.ok(numbered.size >= 8, `the plate's callouts are numbered (${numbered.size})`);
  // One a numbered callout drawn (a note's number is in the notes block, not drawn here).
  assert.ok(balloons.length >= 8, `the callouts are ballooned (${balloons.length})`);
  const texts = [...Object.entries(drawn.presentation.items), ['', drawn.presentation.unlinked]]
    .flatMap(([item, gs]) => gs.flatMap((g) => textCells(g).map((c) => ({ ...c, label: `${item} "${c.text}"` }))));
  assert.ok(texts.length > 0);

  const views = drawnViews(drawn, () => true, partCentre(mesh.positions));
  assert.ok(views.length >= 2, 'the plate has view tabs');
  const problems = [];
  for (const view of views) {
    const look = unitv(view.eye.map((x) => -x));
    const up = view.up ? unitv(view.up) : unitv(Math.abs(look[2]) > 0.9 ? [0, 1, 0] : [0, 0, 1]);
    const right = unitv(crossp(look, up));
    const upright = crossp(right, look);
    // Seen in this view (not edge-on), facing it or not: "Hide callouts facing away" is off by default.
    const seen = (s) => Math.abs(dotp(s.normal, look)) >= EDGE_ON;
    const rect = (s) => rectOf(s.ring, right, upright);
    const overlap = (r, q) => Math.min(r.x1, q.x1) - Math.max(r.x0, q.x0) > 1e-3 && Math.min(r.y1, q.y1) - Math.max(r.y0, q.y0) > 1e-3;
    const shown = balloons.filter(seen);
    for (const [i, b] of shown.entries()) {
      const r = rect(b);
      for (const c of shown.slice(i + 1)) if (overlap(r, rect(c))) problems.push(`${view.name}: balloon ${b.label} overlaps balloon ${c.label}`);
      for (const t of texts.filter(seen)) if (overlap(r, rect(t))) problems.push(`${view.name}: balloon ${b.label} overlaps ${t.label}`);
    }
  }
  assert.deepEqual(problems, []);
});

// A balloon moves out from its callout only so far: within three balloon heights of its callout's text (of
// its strokes, for a callout with no text), measured in the balloon's plane.
for (const [name, file, bytes, given] of [
  ['mounting plate', 'mounting_plate.step', () => gunzipSync(readFileSync('test/fixtures/mounting_plate.step.gz')), { 'part.locating': 'position tolerances' }],
  ['GRM-01', 'GRM-01_shank.step', () => gunzipSync(readFileSync('../tests/fixtures/parts/GRM-01_shank.step.gz')), {}],
  ['GRM-03 thumbwheel', 'GRM-03_thumbwheel_drive_screw.step', () => readFileSync('../tests/fixtures/parts/GRM-03_thumbwheel_drive_screw.step'), {
    'datum.A': [2], 'datum.B': [0], 'hole.function:holes:14.15': 'tapped:M2', 'hole.full_thread:holes:14.15': '6.5',
    'hole.position:holes:14.15': '0.1', 'diameter.fit:turned_steps:12': 'h6', 'diameter.fit:turned_steps:6': 'thread:M3',
    'diameter.fit:turned_steps:3': 'knurl:straight',
  }],
]) {
  test(`${name}: every balloon sits beside its callout, within three balloon heights of it`, async () => {
    const { drawn, balloons } = await placedBalloons(file, bytes(), given);
    assert.ok(balloons.length >= 3, `the callouts are ballooned (${balloons.length})`);
    const far = [];
    for (const b of balloons) {
      assert.ok(b.item, `balloon ${b.label} belongs to a numbered item`);
      // The balloon's own axes: its height across the ring (its 0th and 10th points face each other).
      const height = Math.hypot(...sub(b.ring[10], b.ring[0]));
      const up = unitv(sub(b.ring[10], b.ring[0]));
      const right = crossp(up, b.normal);
      const r = rectOf(b.ring, right, up);
      const gs = drawn.presentation.items[b.item] ?? [];
      const cells = gs.flatMap(textCells).map((c) => c.ring);
      const targets = cells.length ? cells : gs.flatMap((g) => g.polylines.flat().map((p) => [p]));
      const gap = Math.min(...targets.map((pts) => {
        const q = rectOf(pts, right, up);
        return Math.hypot(Math.max(0, q.x0 - r.x1, r.x0 - q.x1), Math.max(0, q.y0 - r.y1, r.y0 - q.y1));
      }));
      if (!(gap <= 3 * height)) far.push(`balloon ${b.label} (${b.item}) is ${(gap / height).toFixed(2)} balloon heights from its callout`);
    }
    assert.deepEqual(far, []);
  });
}
