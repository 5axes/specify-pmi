import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';
import { pathToFileURL } from 'node:url';
import { requireEngine } from './engine-path.mjs';
import { bestDrawnView, drawnFromScene, drawnViews, graphicNormal, partCentre, withoutNotesBlock } from '../src/specify/drawn.ts';
import { findStatedOrigin, findStepOrigin, isSpecifyCreated, resolveStatedOrigin } from '../src/specify/origin.ts';
import { assertNear } from './near.mjs';
import { bundleSpecifyRuntime, fakeDom } from './fake-dom.mjs';
import {
  isDecidedNoCallout, oneViewFile, oneViewLabels, readSceneSemanticLabels, reviewDrawnFromScene, scenePendingState,
} from '../src/specify/one-view.ts';
import { chosenForYou } from '../src/specify/chosen.ts';
import { noteStatements, notesAsWritten } from '../src/specify/characteristics.ts';

const { modulePath, wasmPath } = requireEngine();
const wasm = await import(pathToFileURL(modulePath).href);
await wasm.default({ module_or_path: readFileSync(wasmPath) });

const rowsOf = (analysis, questions = []) => {
  const qById = new Map(questions.map((q) => [q.id, q]));
  return [
    ...analysis.table.rows.map((r) => ({
      id: r.id, state: r.state, open: r.open, faces: r.faces, label: r.id,
      ...(qById.has(r.id) ? { question: qById.get(r.id) } : {}),
    })),
    ...analysis.table.file_pmi.map((r, i) => ({
      id: r.number ?? r.id ?? `item:${i}`, state: 'stated', open: false, faces: r.faces, label: r.text, other: true,
    })),
  ];
};

const pointToPlaneDist = (pt, face) => {
  if (!face?.direction) return Infinity;
  const n = face.direction;
  const nLen = Math.hypot(n[0], n[1], n[2]) || 1;
  return Math.abs(
    (pt[0] - face.centroid[0]) * n[0]
    + (pt[1] - face.centroid[1]) * n[1]
    + (pt[2] - face.centroid[2]) * n[2],
  ) / nLen;
};

test('isDecidedNoCallout distinguishes explicit general/none decisions from null unanswered gaps', () => {
  assert.equal(isDecidedNoCallout('general'), true);
  assert.equal(isDecidedNoCallout('General'), true);
  assert.equal(isDecidedNoCallout('none'), true);
  assert.equal(isDecidedNoCallout('None (as machined)'), true);
  assert.equal(isDecidedNoCallout(null), false);
  assert.equal(isDecidedNoCallout(undefined), false);
  assert.equal(isDecidedNoCallout('fit:H7'), false);
  assert.equal(isDecidedNoCallout('tapped:M6'), false);
});

// #338: before Save the notes block reads as Save writes it -- the engine's worded notes (the scene's
// notation, haecceity's notes block), never an answer's raw text; process and locating write no note.
test('unsaved part answers: no bare pending notes; the notes block before Save is the one Save writes', () => {
  const bytes = gunzipSync(readFileSync('../tests/fixtures/parts/GRM-01_shank.step.gz'));
  const eng = new wasm.IntentEngine('GRM-01_shank.step', bytes);
  // The panel's notes, as SpecifyReview words them, from a review and its scene.
  const panel = (intent, analysis, scene) => {
    const drawn = drawnFromScene(scene);
    assert.ok(drawn.ok, drawn.reason);
    return notesAsWritten(noteStatements(intent, analysis), { ...analysis.part, ...intent.part },
      drawn.value.links, readSceneSemanticLabels(scene)).map((n) => n.text);
  };
  try {
    const { analysis } = JSON.parse(eng.snapshot());
    const answers = {
      'part.material': 'Brass CZ121', 'part.general_tolerance': 'ISO 2768-m', 'part.surface_finish': 'Ra 3.2',
      'part.edges': 'Break sharp edges 0.2 max', 'part.coating': 'Anodise black', 'part.process': 'machined',
      'part.locating': 'position tolerances',
    };
    const pending = new Map(Object.entries(answers).map(([id, value]) => [id, { kind: 'fill', id, value, text: value }]));
    const preview = JSON.parse(eng.review(JSON.stringify(answers)));
    const rows = rowsOf(analysis, preview.questions);
    const out = oneViewLabels(preview.intent, analysis, rows, oneViewFile(null, analysis, rows, new Map()), pending, answers, new Set(), false);
    assert.deepEqual(out.notes.map((n) => n.cells[0]), [], 'no raw answer shown as a note');

    const planned = JSON.parse(eng.pmiScene(JSON.stringify({ answers })));
    const before = panel(preview.intent, analysis, planned);
    // The notes block Save writes, as the engine draws it: "N  TEXT" under its heading.
    const block = drawnFromScene(planned).value.presentation.items['part.coating']
      .find((g) => g.source === 'generated' && g.name === 'General notes').text.slice(1).map((line) => line.replace(/^\d+\s+/, ''));
    for (const text of before.filter((t) => !t.startsWith('MATERIAL'))) assert.ok(block.includes(text), `${text} is in ${block.join(' | ')}`);
    assert.ok(before.includes('SURFACE FINISH Ra 3.2 UNLESS OTHERWISE STATED'), before.join(' | '));
    assert.ok(!before.some((t) => /machined|position tolerances/i.test(t)), 'process and locating are no notes');

    const saved = JSON.parse(eng.edit(JSON.stringify({ fill: answers })));
    assert.ok(saved.written, 'Save succeeds');
    const eng2 = new wasm.IntentEngine('GRM-01_shank.specified.step', new Uint8Array(saved.bytes));
    try {
      const snap2 = JSON.parse(eng2.snapshot());
      const rev2 = JSON.parse(eng2.review(JSON.stringify(snap2.analysis.resume?.answers ?? {})));
      const after = JSON.parse(wasm.pmiScene(new Uint8Array(saved.bytes), undefined));
      assert.deepEqual(panel(rev2.intent, snap2.analysis, after), before, 'before Save reads as after');
    } finally { eng2.free(); }
  } finally { eng.free(); }
});

// #338: a planned general diameter has no question of its own (general lengths do); it is what
// the general tolerance covers, never listed as another tool's "Drawing annotation".
test('planned general diameters are general dimensions, not foreign drawing annotations', () => {
  const eng = new wasm.IntentEngine('pin.step', readFileSync('../tests/fixtures/parts/pin.step'));
  try {
    const { analysis } = JSON.parse(eng.snapshot());
    const answers = JSON.parse(wasm.acceptDefaults(JSON.stringify(analysis), '{}'));
    const review = JSON.parse(eng.review(JSON.stringify(answers)));
    const scene = JSON.parse(eng.pmiScene(JSON.stringify({ answers })));
    const diameters = Object.entries(scene.specify).filter(([id, v]) => v.general && id.endsWith('/diameter'));
    assert.ok(diameters.length > 0 && diameters.every(([, v]) => v.question === undefined), 'the pin has a planned general diameter, with no question');
    const read = reviewDrawnFromScene(scene, analysis);
    assert.ok(read.ok, read.reason);
    const rows = rowsOf(analysis, review.questions);
    const file = oneViewFile(read.value, analysis, rows, new Map());
    assert.deepEqual([...file.extras.values()].map((l) => l.cells[0]), [], 'no drawing annotations');
    for (const [id] of diameters) assert.equal(file.labels.get(id)?.group, 'general', `${id} is a general dimension`);
  } finally { eng.free(); }
});

test('Ø8 general-tolerance hole never gets a ⊕ gap marker or floating pill before Keep all, after Keep all, when answered general, or after Save', () => {
  const bytes = gunzipSync(readFileSync('../tests/fixtures/parts/GRM-01_shank.step.gz'));
  const eng = new wasm.IntentEngine('GRM-01_shank.step', bytes);
  try {
    const { analysis } = JSON.parse(eng.snapshot());
    const bare = JSON.parse(eng.review('{}'));
    const shownQs = bare.questions.filter((q) => !q.id.startsWith('length:') && !q.id.startsWith('location:'));
    const rows = rowsOf(analysis, shownQs);
    const holeRow = rows.find((r) => r.id === 'hole.function:holes:6');
    assert.ok(holeRow, 'GRM-01 has the Ø8 hole row');
    assert.equal(holeRow.question?.default, 'general');

    // 1. Before Keep all (opening state): no ⊕ gap marker for the routine `general` hole.
    const emptyFile = oneViewFile(null, analysis, rows, new Map());
    const atOpen = oneViewLabels(bare.intent, analysis, rows, emptyFile, new Map(), {}, new Set(bare.open), false);
    assert.equal(atOpen.labels.some((l) => l.question === 'hole.function:holes:6'), false, 'no ⊕ gap marker at open');

    // 2. After Keep all (before Save): Keep all keeps chosenForYou (does not touch holes:6).
    const chosen = chosenForYou(shownQs, {}, analysis);
    const keepAnswers = Object.fromEntries(chosen.map((c) => [c.id, shownQs.find((q) => q.id === c.id).default]));
    const keepPending = new Map(Object.entries(keepAnswers).map(([id, value]) => [id, { kind: 'fill', id, value }]));
    const afterKeepRev = JSON.parse(eng.review(JSON.stringify(keepAnswers)));
    const afterKeep = oneViewLabels(afterKeepRev.intent, analysis, rows, emptyFile, keepPending, keepAnswers, new Set(afterKeepRev.open), false);
    assert.equal(afterKeep.labels.some((l) => l.question === 'hole.function:holes:6'), false, 'no ⊕ gap marker after Keep all');

    // 3. Explicitly answering the Ø8 hole as `general` before Save: no floating "general tolerance" pill either.
    const genPending = new Map(keepPending);
    genPending.set('hole.function:holes:6', { kind: 'fill', id: 'hole.function:holes:6', value: 'general', text: 'general tolerance' });
    const withGen = oneViewLabels(afterKeepRev.intent, analysis, rows, emptyFile, genPending, { ...keepAnswers, 'hole.function:holes:6': 'general' }, new Set(), false);
    assert.equal(withGen.labels.some((l) => l.question === 'hole.function:holes:6'), false, 'no floating pill when answered general');

    // 4. After Save (following Keep all): engine still reports hole.function:holes:6 as gap+suggestion=general;
    //    UI matches before-Save and emits no ⊕ gap marker.
    const saved = JSON.parse(eng.edit(JSON.stringify({ fill: keepAnswers })));
    assert.ok(saved.written, 'Save succeeds');
    const eng2 = new wasm.IntentEngine('GRM-01_shank.specified.step', new Uint8Array(saved.bytes));
    try {
      const snap2 = JSON.parse(eng2.snapshot());
      const stored2 = snap2.analysis.resume?.answers ?? {};
      const rev2 = JSON.parse(eng2.review(JSON.stringify(stored2)));
      const rows2 = rowsOf(snap2.analysis, rev2.questions);
      const afterSaveRow = rows2.find((r) => r.id === 'hole.function:holes:6');
      assert.equal(afterSaveRow?.state, 'gap', 'engine still reports untouched general hole as gap after Keep-all Save');
      const afterSave = oneViewLabels(rev2.intent, snap2.analysis, rows2, oneViewFile(null, snap2.analysis, rows2, new Map()), new Map(), stored2, new Set(rev2.open), false);
      assert.equal(afterSave.labels.some((l) => l.question === 'hole.function:holes:6'), false, 'no ⊕ gap marker after Save');
    } finally {
      eng2.free();
    }

    // 5. Answering the Ø8 hole with a real fit (`fit:H7`) DOES show an unsaved callout before Save.
    const fitAnswers = { ...keepAnswers, 'hole.function:holes:6': 'fit:H7' };
    const fitPending = new Map(keepPending);
    fitPending.set('hole.function:holes:6', { kind: 'fill', id: 'hole.function:holes:6', value: 'fit:H7', text: 'H7' });
    const fitRev = JSON.parse(eng.review(JSON.stringify(fitAnswers)));
    const withFit = oneViewLabels(fitRev.intent, analysis, rows, emptyFile, fitPending, fitAnswers, new Set(fitRev.open), false);
    const fitLabel = withFit.labels.find((l) => l.question === 'hole.function:holes:6');
    assert.ok(fitLabel?.unsaved, 'fit:H7 produces an unsaved callout');

    // 6. A synthetic real open required gap (default: null) with faces DOES get a ⊕ gap marker,
    //    and a row decided `none` does NOT.
    const synthRows = [
      { id: 'hole.function:holes:6', state: 'gap', open: true, faces: [6], label: 'Ø8 hole', question: { id: 'hole.function:holes:6', kind: 'choice', prompt: 'What is the Ø8 hole for?', faces: [6], default: null, diameter: 8, attention: 'required' } },
    ];
    const reqGap = oneViewLabels(null, analysis, synthRows, emptyFile, new Map(), {}, new Set(['hole.function:holes:6']), false);
    assert.ok(reqGap.labels.some((l) => l.id === 'gap:hole.function:holes:6' && l.cells[0] === 'hole Ø8'), 'real required gap gets ⊕ marker');
    // A row the file leaves open but the review does not ask (a hole's position when holes are
    // located by ± dimensions) is no open gap: no ⊕ marker (#334).
    const notAsked = oneViewLabels(null, analysis, synthRows, emptyFile, new Map(), {}, new Set(), false);
    assert.equal(notAsked.labels.some((l) => l.id === 'gap:hole.function:holes:6'), false, 'a row the review has no open question for gets no ⊕ marker');
    const nonePending = new Map([['hole.function:holes:6', { kind: 'none', id: 'hole.function:holes:6' }]]);
    const noneOut = oneViewLabels(null, analysis, synthRows, emptyFile, nonePending, {}, new Set(), false);
    assert.equal(noneOut.labels.some((l) => l.question === 'hole.function:holes:6'), false, 'decided none gets no marker or pill');
  } finally {
    eng.free();
  }
});

test('GRM-01 as the engine draws it (#335: the view lays nothing out): datums on their faces, one leader tip per hole stack, two extension lines per dimension; after Save, the file\'s own graphics', () => {
  const bytes = gunzipSync(readFileSync('../tests/fixtures/parts/GRM-01_shank.step.gz'));
  const eng = new wasm.IntentEngine('GRM-01_shank.step', bytes);
  try {
    const { analysis, mesh } = JSON.parse(eng.snapshot());
    const bare = JSON.parse(eng.review('{}'));
    const shownQs = bare.questions.filter((q) => !q.id.startsWith('length:') && !q.id.startsWith('location:'));
    const chosen = chosenForYou(shownQs, {}, analysis);
    const keepAnswers = Object.fromEntries(chosen.map((c) => [c.id, shownQs.find((q) => q.id === c.id).default]));

    // Before Save: the live exact pmiScene, read as the 3D view draws it.
    const rawBefore = JSON.parse(eng.pmiScene(JSON.stringify({ answers: keepAnswers, auto: [] })));
    const readBefore = reviewDrawnFromScene(rawBefore, analysis);
    assert.ok(readBefore.ok, readBefore.reason);
    const before = readBefore.value;
    const leaderOf = (g) => g.polylines[g.polylineRoles.indexOf('leader')];

    // Every datum's leader starts on its datum face's plane (0.00 mm gap).
    const faceById = new Map(analysis.faces.map((f) => [f.id, f]));
    for (const letter of ['A', 'B', 'C']) {
      const id = `datum:${letter}`;
      const gs = before.presentation.items[id];
      assert.equal(gs?.length, 1, `${id} has one graphic`);
      const leader = leaderOf(gs[0]);
      assert.ok(leader, `${id} has a leader`);
      const planeFace = before.links[id].faces.map((fid) => faceById.get(fid)).find((f) => f?.kind === 'plane');
      assert.ok(planeFace, `${id} references a planar face`);
      assert.ok(pointToPlaneDist(leader[0], planeFace) < 0.05, `${id} leader starts on the datum plane`);
    }

    // The M6 hole's thread and position callouts are one stack: their leaders start at the same tip, on the hole.
    const m6Thread = before.presentation.items['thread:holes:20.25']?.[0];
    const m6Pos = before.presentation.items['position:holes:20.25']?.[0];
    assert.ok(m6Thread && m6Pos, 'M6 thread and position callouts exist');
    const [tip, posTip] = [leaderOf(m6Thread)[0], leaderOf(m6Pos)[0]];
    assert.ok(Math.hypot(tip[0] - posTip[0], tip[1] - posTip[1], tip[2] - posTip[2]) < 1e-6, 'thread and position leaders share one tip');
    // The engine's leader touches the bore (axis +z through the origin, ⌀5, 57.38 deep), not the counterbore's rim.
    const hole20 = analysis.features.find((f) => f.id === 'holes:20.25');
    const { diameter, depth } = hole20.record;
    assert.ok(Math.abs(Math.hypot(tip[0], tip[1]) - diameter / 2) < 0.05 && tip[2] >= 0 && tip[2] <= depth, `hole leader tip ${tip} is on the bore`);

    // Linear/basic dimensions have 2 extension lines and their dimension line.
    const dimIds = Object.keys(before.presentation.items).filter((k) => /^planner:(contract:)?dim:plane:/.test(k));
    assert.equal(dimIds.length, 3, 'three basic locating dimensions');
    for (const id of dimIds) {
      const g = before.presentation.items[id][0];
      assert.equal(g.polylineRoles.filter((r) => r === 'extension').length, 2, `${id} has 2 extension lines`);
      assert.ok(g.polylineRoles.includes('dimension'), `${id} has a dimension line`);
    }

    // After Save: the view is the file's own graphics, where Save wrote them.
    const saved = JSON.parse(eng.edit(JSON.stringify({ fill: keepAnswers })));
    assert.ok(saved.written);
    const eng2 = new wasm.IntentEngine('GRM-01_shank.specified.step', new Uint8Array(saved.bytes));
    try {
      const snap2 = JSON.parse(eng2.snapshot());
      const stored2 = snap2.analysis.resume?.answers ?? {};
      const readAfter = reviewDrawnFromScene(JSON.parse(eng2.pmiScene(JSON.stringify({ answers: stored2, auto: [] }))), snap2.analysis);
      assert.ok(readAfter.ok);
      const readFile = reviewDrawnFromScene(JSON.parse(wasm.pmiScene(new Uint8Array(saved.bytes), undefined)), snap2.analysis);
      assert.ok(readFile.ok);
      for (const id of ['datum:A', 'datum:B', 'datum:C', 'thread:holes:20.25', 'position:holes:20.25', 'thread:holes:7', 'position:holes:7', ...dimIds]) {
        const [gAfter, gFile] = [readAfter.value.presentation.items[id]?.[0], readFile.value.presentation.items[id]?.[0]];
        assert.ok(gAfter && gFile, `${id} drawn after Save and in the file`);
        assertNear(gAfter.polylines, gFile.polylines, `${id} drawn as the file draws it`, { absolute: 1e-6, relative: 0 });
      }
      // Plain part without an explicit STEP origin gets no origin triad before or after Save.
      assert.equal(findStatedOrigin(bytes, analysis, before), null);
      assert.equal(findStatedOrigin(new Uint8Array(saved.bytes), snap2.analysis, readAfter.value), null);
    } finally {
      eng2.free();
    }
  } finally {
    eng.free();
  }
});

// GRM-01 has no PMI presentation of its own: what Save writes is drawn before Save where the file draws it (#348).
test('GRM-01: every callout and the Best view are the same before and after Save', () => {
  const bytes = gunzipSync(readFileSync('../tests/fixtures/parts/GRM-01_shank.step.gz'));
  const eng = new wasm.IntentEngine('GRM-01_shank.step', bytes);
  try {
    const { analysis } = JSON.parse(eng.snapshot());
    const bare = JSON.parse(eng.review('{}'));
    const shownQs = bare.questions.filter((q) => !q.id.startsWith('length:') && !q.id.startsWith('location:'));
    const chosen = chosenForYou(shownQs, {}, analysis);
    const keepAnswers = Object.fromEntries(chosen.map((c) => [c.id, shownQs.find((q) => q.id === c.id).default]));
    const before = reviewDrawnFromScene(JSON.parse(eng.pmiScene(JSON.stringify({ answers: keepAnswers, auto: [] }))), analysis).value;
    const saved = JSON.parse(eng.edit(JSON.stringify({ fill: keepAnswers })));
    const eng2 = new wasm.IntentEngine('GRM-01_shank.specified.step', new Uint8Array(saved.bytes));
    try {
      const snap2 = JSON.parse(eng2.snapshot());
      const after = reviewDrawnFromScene(JSON.parse(eng2.pmiScene(JSON.stringify({ answers: snap2.analysis.resume?.answers ?? {}, auto: [] }))), snap2.analysis).value;
      const camBefore = bestDrawnView(withoutNotesBlock(before), () => true);
      const camAfter = bestDrawnView(withoutNotesBlock(after), () => true);
      assertNear([camAfter.eye, camAfter.up], [camBefore.eye, camBefore.up], 'Best view unchanged across Save', { absolute: 1e-6, relative: 0 });
      const dimIds = Object.keys(before.presentation.items).filter((k) => /^planner:(contract:)?dim:plane:/.test(k));
      for (const id of ['datum:A', 'datum:B', 'datum:C', 'thread:holes:20.25', 'position:holes:20.25', 'thread:holes:7', 'position:holes:7', ...dimIds]) {
        assertNear(after.presentation.items[id]?.[0]?.polylines, before.presentation.items[id]?.[0]?.polylines, `${id} drawn the same across Save`, { absolute: 1e-3, relative: 0 });
      }
    } finally {
      eng2.free();
    }
  } finally {
    eng.free();
  }
});

test('NIST CTC-01: draws file-native graphics as the file has them, resolves MBD_0 camera sign, and detects explicit STEP origin point', () => {
  const bytes = gunzipSync(readFileSync('../tests/fixtures/nist/nist_ctc_01_asme1_ap242.stp.gz'));
  const eng = new wasm.IntentEngine('nist_ctc_01.stp', bytes);
  try {
    const { analysis, mesh } = JSON.parse(eng.snapshot());
    const raw = JSON.parse(eng.pmiScene(JSON.stringify({ answers: {}, auto: [] })));
    const read = reviewDrawnFromScene(raw, analysis);
    assert.ok(read.ok, read.reason);
    const norm = read.value;

    // All 23 file-native graphics are the file's, drawn as it has them.
    const nativeCount = Object.entries(norm.presentation.items)
      .flatMap(([item, gs]) => gs.filter((g) => !isSpecifyCreated(item, g)))
      .length;
    assert.ok(nativeCount >= 20, `draws the file-native graphics (${nativeCount})`);

    // MBD_0's saved camera (STEP's direction points toward the camera) is offered looking at the front of
    // the graphics it shows: the eye is on the side most of their planes face.
    const mbd = norm.presentation.views.find((v) => v.direction);
    assert.ok(mbd, 'NIST has a saved camera view');
    const view = drawnViews(norm, () => true, partCentre(mesh.positions)).find((v) => v.key === `view:${mbd.id}`);
    assert.ok(view, 'the saved view is offered');
    const members = mbd.graphics.flatMap((id) => Object.values(norm.presentation.items).flat().filter((g) => g.id === id).slice(0, 1));
    const facing = members.map((g) => graphicNormal(g, norm.presentation.planes, partCentre(mesh.positions))).filter(Boolean)
      .map((n) => n[0] * view.eye[0] + n[1] * view.eye[1] + n[2] * view.eye[2]);
    assert.ok(facing.length > 0 && facing.filter((d) => d > 0.05).length > facing.filter((d) => d < -0.05).length,
      `MBD_0's eye faces its graphics (${facing.map((d) => d.toFixed(2))})`);
    const best = bestDrawnView(norm, () => true);
    assert.ok(best && best.key === 'best' && best.name === 'Best view');

    // Explicit isolated origin point detected at (-325, -175, 0) matching Datum B hole.
    const origin = findStatedOrigin(bytes, analysis, norm);
    assert.ok(origin, 'detects explicit stated origin on NIST CTC-01');
    assert.equal(origin.source, 'step-point');
    assert.ok(Math.hypot(origin.position[0] - (-325), origin.position[1] - (-175), origin.position[2]) < 1e-3);
  } finally {
    eng.free();
  }
});

test('findStatedOrigin detects explicit CONSTRUCTIVE_GEOMETRY_REPRESENTATION AXIS2_PLACEMENT_3D', () => {
  const stepText = `ISO-10303-21;
DATA;
#1 = CARTESIAN_POINT('Origin', (10.0, 20.0, 30.0));
#2 = DIRECTION('Z', (0.0, 0.0, 1.0));
#3 = DIRECTION('X', (1.0, 0.0, 0.0));
#4 = AXIS2_PLACEMENT_3D('CSYS_1', #1, #2, #3);
#5 = CONSTRUCTIVE_GEOMETRY_REPRESENTATION('csys', (#4), #99);
ENDSEC;
END-ISO-10303-21;`;
  const origin = findStatedOrigin(new TextEncoder().encode(stepText), { faces: [], features: [], existing: [] }, null);
  assert.ok(origin);
  assert.equal(origin.source, 'step-csys');
  assert.deepEqual(origin.position, [10, 20, 30]);
  assert.deepEqual(origin.xAxis, [1, 0, 0]);
  assert.deepEqual(origin.yAxis, [0, 1, 0]);
  assert.deepEqual(origin.zAxis, [0, 0, 1]);
});

test('spindle_pmi_after: strips file General notes via withoutNotesBlock, links drawn items, generates fallback for unpresented M2 thread', () => {
  const bytes = gunzipSync(readFileSync('test/fixtures/spindle_pmi_after.step.gz'));
  const eng = new wasm.IntentEngine('spindle.step', bytes);
  try {
    const { analysis } = JSON.parse(eng.snapshot());
    const rawScene = JSON.parse(wasm.pmiScene(bytes));
    const read = reviewDrawnFromScene(rawScene, analysis);
    assert.ok(read.ok, read.reason);
    const drawn = read.value;
    const allNames = [
      ...Object.values(drawn.presentation.items).flat(),
      ...drawn.presentation.unlinked,
    ].map((g) => g.name.toLowerCase());
    assert.ok(!allNames.includes('general notes'), `General notes stripped: ${allNames}`);

    const rows = rowsOf(analysis);
    const file = oneViewFile(drawn, analysis, rows, new Map());
    assert.ok([...file.labels.values()].some((l) => l.question === 'datum.A'), 'Datum A linked');
    assert.ok([...file.labels.values()].some((l) => l.question === 'hole.function:holes:14'), 'bore linked');

    // Unpresented M2 thread receives a fallback label.
    const threadIdx = analysis.existing.findIndex((e) => e.kind === 'note' && e.type === 'internal thread');
    assert.ok(threadIdx >= 0);
    assert.equal(file.covered.has(threadIdx), false);
    const out = oneViewLabels(null, analysis, rows, file, new Map(), {}, new Set(), false);
    const threadLabel = out.labels.find((l) => l.id === `existing:${threadIdx}`);
    assert.ok(threadLabel, 'unpresented thread gets a fallback label');
    assert.equal(threadLabel.question, 'hole.function:holes:15.16');

    // Pending change hides the old drawn graphic and marks the edit unsaved.
    const pending = new Map([['hole.function:holes:14', { kind: 'change', id: 'hole.function:holes:14', value: 'fit:H7', text: 'H7' }]]);
    const replaced = oneViewFile(drawn, analysis, rows, pending);
    assert.equal([...replaced.labels.values()].some((l) => l.question === 'hole.function:holes:14'), false);
    // The change's own ink, which the engine draws as planned (`gap`), stands, marked unsaved (the review's colour key follows).
    const bore = [...file.labels.values()].find((l) => l.question === 'hole.function:holes:14').sceneItem;
    const planned = { ...drawn, links: { ...drawn.links, [bore]: { ...drawn.links[bore], status: 'gap' } } };
    const changed = oneViewFile(planned, analysis, rows, pending);
    assert.ok(changed.labels.has(bore), 'the change is drawn');
    assert.ok(scenePendingState(changed, pending).unsavedItems.has(bore), 'and marked unsaved');
    const { unsavedItems } = scenePendingState(file, new Map([['datum.A', { kind: 'fill', id: 'datum.A', value: [0] }]]));
    assert.ok(unsavedItems.size > 0, 'scenePendingState flags pending scene items for unsaved ink and diagram key');
  } finally {
    eng.free();
  }
});

test('drawn-layer & annotations DOM: unsaved burnt-amber ink, in-file blueprint-blue ink, origin triad excluded from bounds/hit, no Unsaved pills', async () => {
  const { THREE, createAnnotations, createDrawnLayer, STANDARD_INK, STANDARD_UNSAVED_INK, STANDARD_LIT_INK } = await bundleSpecifyRuntime();
  const prevDocument = globalThis.document;
  const dom = fakeDom();
  globalThis.document = dom;
  try {
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera();
    camera.position.set(0, 0, 100);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld();
    const nav = { scene, camera, diagonal: 100, size: () => [800, 600], onFrame() {} };
    const container = dom.createElement('div');
    const layer = createDrawnLayer(nav, container, { onClick() {}, titleOf: () => 'Datum A · bottom face' });
    const samplePmi = {
      presentation: {
        items: {
          'datum:A': [{
            id: 'generated:datums:datum:A', source: 'generated', name: 'Datum A',
            polylines: [[[0, 0, 0], [10, 0, 0]]], polylineRoles: ['leader'], triangles: [], text: ['A'],
            textPlacements: [{ textIndex: 0, origin: [10, 0, 0], xAxis: [1, 0, 0], normal: [0, 0, 1], height: 3, cellBox: [[-2, -2], [2, 2]] }],
          }],
        },
        unlinked: [], semanticIds: ['datum:A'], planes: [], views: [],
      },
      links: { 'datum:A': { faces: [0], status: 'stated', question: 'datum.A' } },
    };
    layer.set(samplePmi);
    layer.setVisible(true);
    assert.equal(container.dataset.drawnItems, `datum:A ${STANDARD_INK}`, 'in-file item draws in blueprint blue');
    // Seen edge-on (#335) it is hidden, with "Hide callouts facing away" off; square to the view again, drawn.
    layer.filter({ default: true, existing: true, general: true }, false);
    camera.position.set(100, 0, 0);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld();
    layer.tightPoints();
    assert.equal(container.dataset.drawnItems, '', 'an edge-on callout is not drawn');
    camera.position.set(0, 0, 100);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld();
    layer.tightPoints();
    assert.equal(container.dataset.drawnItems, `datum:A ${STANDARD_INK}`, 'square to the view it is drawn again');

    // Marking item unsaved switches its ink colour to burnt amber without creating any floating pill.
    layer.setUnsaved(new Set(['datum:A']));
    assert.equal(container.dataset.drawnItems, `datum:A ${STANDARD_UNSAVED_INK}`, 'unsaved item draws in burnt amber');
    const tags = scene.children.filter((o) => o.isCSS2DObject);
    assert.ok(tags.every((t) => !t.element.textContent.includes('Unsaved')), 'no floating Unsaved pill on 3D callout');

    // Lighting switches to STANDARD_LIT_INK.
    layer.light('datum:A');
    assert.equal(container.dataset.drawnItems, `datum:A ${STANDARD_LIT_INK}`);
    layer.light(null);

    // Origin triad renders RGB x/y/z labels and is excluded from bounds() and tightPoints().
    const boundsBefore = layer.bounds().clone();
    layer.setOrigin({ position: [500, 500, 500], xAxis: [1, 0, 0], yAxis: [0, 1, 0], zAxis: [0, 0, 1], source: 'step-csys' });
    const axisLabels = scene.children
      .filter((o) => o.isCSS2DObject && o.element.className === 'pmi-origin-axis')
      .map((o) => o.element.textContent)
      .sort();
    assert.deepEqual(axisLabels, ['x', 'y', 'z'], 'origin triad renders x/y/z axis labels');
    const boundsAfter = layer.bounds();
    assert.ok(boundsAfter.equals(boundsBefore), 'origin triad is excluded from drawn bounds()');
    assert.equal(layer.tightPoints().some((p) => p.x > 100), false, 'origin triad is excluded from tightPoints()');
    layer.dispose();

    // Fallback DOM annotations: unsaved shown in burnt amber with NO "Unsaved" pill, and real gap gets ⊕.
    const annScene = new THREE.Scene();
    const annNav = { scene: annScene, camera, diagonal: 100, size: () => [800, 600], onFrame() {} };
    const annContainer = dom.createElement('div');
    const mesh = { format: 'pmi-assist-mesh', version: 2, binding: { schema: 1 }, bbox: [[0, 0, 0], [10, 10, 10]], positions: [0, 0, 0, 10, 0, 0, 0, 10, 0], indices: [0, 1, 2], faces: [[0, 1]], edges: [], missing: [] };
    const analysis = { binding: { schema: 1 }, faces: [{ id: 0, kind: 'plane', centroid: [3, 3, 0], direction: [0, 0, 1] }], features: [], existing: [] };
    const annotations = createAnnotations(annNav, annContainer, { mesh, analysis, onClick() {}, occluders: () => [] });
    annotations.set([
      { id: 'pending:extra.1', question: 'extra.1', kind: 'note', group: 'answered', unsaved: true, faces: [0], cells: ['⏥ 0.05'] },
      { id: 'gap:hole.1', question: 'hole.1', kind: 'note', group: 'default', gap: 'Ø8 hole', faces: [0], cells: ['hole Ø8'] },
    ]);
    const annTags = annScene.children.filter((o) => o.isCSS2DObject);
    const pendingEl = annTags.find((t) => t.element.dataset.pmiQuestion === 'extra.1')?.element;
    const gapEl = annTags.find((t) => t.element.dataset.pmiQuestion === 'hole.1')?.element;
    assert.ok(pendingEl && gapEl);
    assert.equal(pendingEl.style.color, STANDARD_UNSAVED_INK, 'unsaved fallback label uses burnt amber colour');
    assert.equal(pendingEl.textContent.includes('Unsaved'), false, 'unsaved fallback label has no Unsaved pill');
    assert.ok(gapEl.className.includes('pmi-gap'), 'real gap fallback label gets pmi-gap class');
    assert.equal(gapEl.firstElementChild.firstElementChild.textContent, '⊕ ');
    annotations.dispose();
  } finally {
    globalThis.document = prevDocument;
  }
});

test('drawn layer: amber items and the notes block are drawn whatever the Show menu says (rc.6)', async () => {
  const { THREE, createDrawnLayer, STANDARD_INK, STANDARD_UNSAVED_INK } = await bundleSpecifyRuntime();
  const prevDocument = globalThis.document;
  const dom = fakeDom();
  globalThis.document = dom;
  try {
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera();
    camera.position.set(0, 0, 100);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld();
    const nav = { scene, camera, diagonal: 100, size: () => [800, 600], onFrame() {} };
    const container = dom.createElement('div');
    const layer = createDrawnLayer(nav, container, { onClick() {} });
    const graphic = (id, name, x, source = 'generated') => ({
      id, source, name, polylines: [[[x, 0, 0], [x + 5, 0, 0]]], polylineRoles: ['leader'], triangles: [], text: [name],
      textPlacements: [{ textIndex: 0, origin: [x, 0, 0], xAxis: [1, 0, 0], normal: [0, 0, 1], height: 3, cellBox: [[-2, -2], [2, 2]] }],
    });
    // The live scene states what Save would write, so an accepted suggestion is 'stated' as the
    // file's own is; the notes block is Specify's, drawn under the part's notes.
    layer.set({
      presentation: {
        items: {
          'datum:A': [graphic('file:1', 'Datum A', 0, 'file')],
          'position:holes:1': [graphic('generated:position:holes:1', 'Position', 10)],
          'part.surface_finish': [graphic('generated:general-notes', 'General notes', 20)],
          'size:holes:2': [graphic('generated:size:holes:2', 'Size', 30)],
        },
        unlinked: [], semanticIds: [], planes: [], views: [],
      },
      links: {
        'datum:A': { faces: [0], status: 'stated', question: 'datum.A' },
        'position:holes:1': { faces: [0], status: 'stated', question: 'hole.position:holes:1' },
        'part.surface_finish': { faces: [], status: 'stated', question: 'part.surface_finish' },
        'size:holes:2': { faces: [0], status: 'decided_none', question: 'hole.size:holes:2' },
      },
    });
    layer.setVisible(true);
    layer.setUnsaved(new Set(['position:holes:1', 'part.surface_finish']));
    const items = () => (container.dataset.drawnItems ?? '').split('\n').filter(Boolean).map((l) => l.split(' ')[0]).sort();
    const amber = ['part.surface_finish', 'position:holes:1'];
    const all = { default: true, existing: true, general: true };
    layer.filter(all, false);
    assert.deepEqual(items(), ['datum:A', ...amber, 'size:holes:2'].sort());
    assert.ok(container.dataset.drawnItems.includes(`position:holes:1 ${STANDARD_UNSAVED_INK}`));
    assert.ok(container.dataset.drawnItems.includes(`datum:A ${STANDARD_INK}`));
    // "In the file" hides only the file's ink; "Suggested by Specify" only the suggested ink.
    layer.filter({ ...all, existing: false }, false);
    assert.deepEqual(items(), [...amber, 'size:holes:2'].sort(), 'In the file off: amber and the notes block stay');
    layer.filter({ ...all, default: false }, false);
    assert.deepEqual(items(), ['datum:A', ...amber].sort(), 'Suggested by Specify off: amber and the notes block stay');
    layer.filter({ ...all, general: false }, false);
    assert.deepEqual(items(), ['datum:A', ...amber, 'size:holes:2'].sort(), 'General dimensions off: amber stays');
    layer.filter({ default: false, existing: false, general: false }, false);
    assert.deepEqual(items(), amber, 'everything off: amber and the notes block stay');
    // Saved (no longer amber), the same item follows "In the file" again.
    layer.setUnsaved(new Set());
    assert.deepEqual(items(), [], 'once saved, In the file governs it');
    layer.dispose();
  } finally {
    globalThis.document = prevDocument;
  }
});

test('a callout is drawn with the same strokes before and after Save: the engine\'s text, not a second face (GRM-03 thread)', async () => {
  const bytes = readFileSync(new URL('../../tests/fixtures/parts/GRM-03_thumbwheel_drive_screw.step', import.meta.url));
  const fill = { 'hole.function:holes:14.15': 'tapped:M2', 'hole.full_thread:holes:14.15': '6.5' };
  const eng = new wasm.IntentEngine('GRM-03_thumbwheel_drive_screw.step', bytes);
  let before; let after;
  try {
    before = drawnFromScene(JSON.parse(eng.pmiScene(JSON.stringify({ answers: fill })))).value;
    after = drawnFromScene(JSON.parse(wasm.pmiScene(eng.editFile(JSON.stringify({ fill })).bytes()))).value;
  } finally { eng.free?.(); }
  const thread = (d) => d.presentation.items['thread:holes:14.15']?.[0];
  const [planned, saved] = [thread(before), thread(after)];
  assert.ok(planned && saved, 'the thread callout is drawn before and after Save');
  assert.equal(planned.source, 'generated');
  assert.equal(saved.source, 'file');
  assert.ok(planned.polylineRoles.includes('text'), 'the engine lays out the text as strokes before Save');
  assertNear(saved.polylines, planned.polylines, 'the saved callout is the planned one, stroke for stroke');

  // The 3D view draws every one of those strokes before Save, its text's included, and no text in another face.
  const { THREE, createDrawnLayer } = await bundleSpecifyRuntime();
  const prevDocument = globalThis.document;
  globalThis.document = fakeDom();
  try {
    // Seen square to the callout's plane (edge-on it would be hidden).
    const [nx, ny, nz] = planned.textPlacements[0].normal;
    const camera = new THREE.PerspectiveCamera();
    camera.position.set(100 * nx, 100 * ny, 100 * nz);
    camera.lookAt(0, 0, 0);
    camera.updateMatrixWorld();
    const scene = new THREE.Scene();
    const nav = { scene, camera, diagonal: 100, size: () => [800, 600], onFrame() {} };
    for (const [graphic, links] of [[planned, before.links], [saved, after.links]]) {
      const container = globalThis.document.createElement('div');
      const layer = createDrawnLayer(nav, container, { onClick() {} });
      layer.set({ presentation: { items: { 'thread:holes:14.15': [graphic] }, unlinked: [], semanticIds: [], planes: [], views: [] }, links });
      layer.setVisible(true);
      layer.filter({ default: true, existing: true, general: true }, false);
      assert.equal(Number(container.dataset.drawnPolylines), graphic.polylines.filter((l) => l.length > 1).length, `${graphic.source}: every stroke drawn`);
      assert.equal(scene.children.filter((o) => o.isCSS2DObject).length, 0, `${graphic.source}: no text set in a font`);
      assert.equal(container.dataset.drawnTexts, graphic.source === 'generated' ? '1' : '0');
      layer.dispose();
    }
  } finally {
    globalThis.document = prevDocument;
  }
});

test('a held full-thread depth is drawn by its thread callout, not as a fallback label of its own (GRM-03 "6.5")', () => {
  const file = {
    drawn: {
      presentation: { items: { 'thread:holes:14.15': [{ id: 'g', source: 'generated', name: 'M2×0.4-6H ↧ 6.5', polylines: [], triangles: [], text: [] }] }, unlinked: [] },
      links: { 'thread:holes:14.15': { faces: [], status: 'gap', question: 'hole.function:holes:14.15' } },
    },
    labels: new Map(),
  };
  const pending = new Map([['hole.full_thread:holes:14.15', { kind: 'fill', id: 'hole.full_thread:holes:14.15', value: '6.5', text: '6.5' }]]);
  const { coveredQuestions, unsavedItems } = scenePendingState(file, pending);
  assert.ok(coveredQuestions.has('hole.function:holes:14.15'));
  assert.ok(coveredQuestions.has('hole.full_thread:holes:14.15'), 'the depth is covered by the thread callout');
  assert.ok(unsavedItems.has('thread:holes:14.15'), 'a held depth turns its thread callout amber');
  // The file's own callout (a reopened file) still says the saved depth: a changed one keeps its label.
  const saved = { ...file, drawn: { ...file.drawn, presentation: { ...file.drawn.presentation, items: { 'thread:holes:14.15': [{ ...file.drawn.presentation.items['thread:holes:14.15'][0], source: 'file' }] } } } };
  const reopened = scenePendingState(saved, new Map([['hole.full_thread:holes:14.15', { kind: 'change', id: 'hole.full_thread:holes:14.15', value: '4', text: '4' }]]));
  assert.ok(!reopened.coveredQuestions.has('hole.full_thread:holes:14.15'), 'a changed depth on a file\'s callout is not covered');
});

test('hole callouts preserve fit class and tolerance text matching the engine (GRM-01 Ø8 H7, deviations, and spindle Ø3.3 H11)', () => {
  // 1. GRM-01 Ø8 hole with fit:H7 -> ⌀8 H7, and with +0.1/-0.05 -> ⌀8 +0.1/-0.05.
  {
    const bytes = gunzipSync(readFileSync('../tests/fixtures/parts/GRM-01_shank.step.gz'));
    const eng = new wasm.IntentEngine('GRM-01_shank.step', bytes);
    try {
      const { analysis, mesh } = JSON.parse(eng.snapshot());
      const rawFit = JSON.parse(eng.pmiScene(JSON.stringify({ answers: { 'hole.function:holes:6': 'fit:H7' }, auto: [] })));
      const engineFitText = rawFit.presentation.items['planner:dim:hole:6/bore.diameter']?.[0]?.text?.[0];
      assert.equal(engineFitText, '⌀8 H7');
      const semFit = readSceneSemanticLabels(rawFit);
      assert.deepEqual(semFit.get('planner:dim:hole:6/bore.diameter')?.cells, ['⌀8 H7']);
      const readFit = reviewDrawnFromScene(rawFit, analysis);
      assert.ok(readFit.ok, readFit.reason);
      // The 3D view draws the engine's text as it is.
      assert.deepEqual(readFit.value.presentation.items['planner:dim:hole:6/bore.diameter']?.[0]?.text, [engineFitText]);

      const rawDev = JSON.parse(eng.pmiScene(JSON.stringify({ answers: { 'extra.1': { faces: [6], kind: 'size', value: '+0.1/-0.05' } }, auto: [] })));
      const devId = Object.keys(rawDev.presentation.items).find((k) => k.includes('extra.1'));
      assert.ok(devId);
      const engineDevText = rawDev.presentation.items[devId]?.[0]?.text?.[0];
      assert.equal(engineDevText, '⌀8 +0.1/-0.05');
      const readDev = reviewDrawnFromScene(rawDev, analysis);
      assert.ok(readDev.ok, readDev.reason);
      assert.deepEqual(readDev.value.presentation.items[devId]?.[0]?.text, [engineDevText]);
    } finally {
      eng.free();
    }
  }
  // 2. Saved spindle fixture: ⌀3.3 H11 bore in both pmiScene and raw haecceity.pmi/1.
  {
    const bytes = gunzipSync(readFileSync('test/fixtures/spindle_pmi_after.step.gz'));
    const eng = new wasm.IntentEngine('spindle.step', bytes);
    try {
      const { analysis, mesh } = JSON.parse(eng.snapshot());
      const rawScene = JSON.parse(wasm.pmiScene(bytes));
      const engineName = rawScene.presentation.items['planner:dim:hole:14/bore.diameter']?.[0]?.name;
      assert.equal(engineName, '⌀3.3 H11');
      const sem = readSceneSemanticLabels(rawScene);
      assert.deepEqual(sem.get('planner:dim:hole:14/bore.diameter')?.cells, ['⌀3.3 H11']);
      const read = reviewDrawnFromScene(rawScene, analysis);
      assert.ok(read.ok, read.reason);
      // After Save the file draws the callout's strokes, named as the engine names it.
      assert.equal(read.value.presentation.items['planner:dim:hole:14/bore.diameter']?.[0]?.name, engineName);
    } finally {
      eng.free();
    }
    const rawPmi = JSON.parse(gunzipSync(readFileSync('test/fixtures/19-spindle-semantic-links-only.pmi.json.gz')));
    const semRaw = readSceneSemanticLabels({ pmi: rawPmi });
    assert.deepEqual(semRaw.get('3')?.cells, ['⌀3.3 H11']);
  }
});

test('public drawnFromScene + withoutNotesBlock path draws each existing requirement once (no duplicate labels)', () => {
  for (const fixturePath of ['test/fixtures/spindle_pmi_after.step.gz', 'test/fixtures/19-spindle-semantic-links-only.step.gz']) {
    const bytes = gunzipSync(readFileSync(fixturePath));
    const eng = new wasm.IntentEngine(fixturePath, bytes);
    try {
      const { analysis } = JSON.parse(eng.snapshot());
      const rawScene = JSON.parse(wasm.pmiScene(bytes));
      // Public host path: drawnFromScene -> withoutNotesBlock, without calling reviewDrawnFromScene or supplying reviewItems.
      const read = drawnFromScene(rawScene);
      assert.ok(read.ok, read.reason);
      const drawn = withoutNotesBlock(read.value);
      assert.equal(drawn.reviewItems, undefined, 'public helper does not require caller-supplied reviewItems');

      const rows = rowsOf(analysis);
      const file = oneViewFile(drawn, analysis, rows, new Map());
      const out = oneViewLabels(null, analysis, rows, file, new Map(), {}, new Set(), true);

      // Every existing requirement that has file ink is covered once and NOT duplicated as a camera-facing label.
      const threadIdx = analysis.existing.findIndex((e) => e.kind === 'note' && e.type === 'internal thread');
      assert.ok(threadIdx >= 0, `${fixturePath}: has unpresented M2 thread`);
      for (let i = 0; i < analysis.existing.length; i++) {
        if (i === threadIdx) {
          assert.equal(file.covered.has(i), false, `${fixturePath}: unpresented thread is not covered by file ink`);
          assert.equal(out.labels.filter((l) => l.id === `existing:${i}`).length, 1, `${fixturePath}: unpresented thread gets one fallback label`);
        } else {
          assert.equal(file.covered.has(i), true, `${fixturePath}: existing:${i} (${analysis.existing[i].text}) is covered by drawn ink`);
          assert.equal(out.labels.some((l) => l.id === `existing:${i}`), false, `${fixturePath}: existing:${i} (${analysis.existing[i].text}) is not duplicated as a label`);
        }
      }
      assert.equal(out.labels.length, 1, `${fixturePath}: only the unpresented M2 thread falls back to a camera-facing label`);
    } finally {
      eng.free();
    }
  }
});

test('public drawnFromScene + withoutNotesBlock embeds semantic labels, dimension metadata, and worker step_origin, and draws what the review path draws', () => {
  // 1. GRM-01: public drawnFromScene -> withoutNotesBlock (a host's \`drawn\`, which SpecifyReview draws as it is) draws
  //    exactly what the app's path (reviewDrawnFromScene) draws: the same graphics, planes and fit text.
  {
    const bytes = gunzipSync(readFileSync('../tests/fixtures/parts/GRM-01_shank.step.gz'));
    const eng = new wasm.IntentEngine('GRM-01_shank.step', bytes);
    try {
      const { analysis } = JSON.parse(eng.snapshot());
      const bare = JSON.parse(eng.review('{}'));
      const shownQs = bare.questions.filter((q) => !q.id.startsWith('length:') && !q.id.startsWith('location:'));
      const chosen = chosenForYou(shownQs, {}, analysis);
      const keepAnswers = Object.fromEntries(chosen.map((c) => [c.id, shownQs.find((q) => q.id === c.id).default]));
      const raw = JSON.parse(eng.pmiScene(JSON.stringify({ answers: { ...keepAnswers, 'hole.function:holes:6': 'fit:H7' }, auto: [] })));

      const read = drawnFromScene(raw);
      assert.ok(read.ok, read.reason);
      const shown = withoutNotesBlock(read.value);
      assert.ok(shown.sceneSemantic && Object.keys(shown.sceneSemantic).length > 0, 'drawnFromScene embeds sceneSemantic');
      assert.ok(shown.sceneDimensions && Object.keys(shown.sceneDimensions).length > 0, 'drawnFromScene embeds sceneDimensions');

      // The app's path (host/scene.ts) reads the same scene for the review.
      const review = reviewDrawnFromScene(raw, analysis);
      assert.ok(review.ok, review.reason);
      const app = withoutNotesBlock(review.value);
      assert.deepEqual(shown.presentation.items, app.presentation.items);
      assert.deepEqual(shown.presentation.planes, app.presentation.planes);
      assert.deepEqual(shown.presentation.items['planner:dim:hole:6/bore.diameter']?.[0]?.text, ['⌀8 H7']);
    } finally {
      eng.free();
    }
  }

  // 2. NIST CTC-01: worker attaches step_origin on scene -> drawnFromScene -> withoutNotesBlock -> resolveStatedOrigin.
  {
    const bytes = gunzipSync(readFileSync('../tests/fixtures/nist/nist_ctc_01_asme1_ap242.stp.gz'));
    const eng = new wasm.IntentEngine('nist_ctc_01.stp', bytes);
    try {
      const { analysis } = JSON.parse(eng.snapshot());
      const raw = JSON.parse(eng.pmiScene(JSON.stringify({ answers: {}, auto: [] })));
      const workerOrigin = findStepOrigin(bytes);
      assert.ok(workerOrigin, 'findStepOrigin extracts isolated STEP point from NIST CTC-01');
      const read = drawnFromScene({ ...raw, step_origin: workerOrigin });
      assert.ok(read.ok, read.reason);
      const shown = withoutNotesBlock(read.value);
      assert.ok(shown.stepOrigin, 'withoutNotesBlock preserves stepOrigin from drawnFromScene');
      const resolved = resolveStatedOrigin(shown.stepOrigin, analysis, shown);
      assert.deepEqual(resolved, findStatedOrigin(bytes, analysis, shown));
    } finally {
      eng.free();
    }
  }
});
