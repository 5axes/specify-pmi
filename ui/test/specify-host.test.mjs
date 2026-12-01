// The host composition (useSpecifyHost's core, SpecifyHost): the review props built from the file's table, the one edit
// list a save composes, the save and the re-read, on the real worker (a fake Worker hands messages to its onmessage).
import { test, before } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { gunzipSync } from 'node:zlib';
import { pathToFileURL } from 'node:url';
import { build } from 'esbuild';
import { requireEngine } from './engine-path.mjs';
import { IntentEngine } from './engine-fixture.mjs';
import { WorkerClient } from '../src/engine/rpc.ts';
import { SpecifyHost } from '../src/specify/host/specify-host.ts';
import { composeEditList } from '../src/specify/host/compose.ts';
import { createElement } from 'react';
import { renderToString } from 'react-dom/server';
import { useSpecifyHost } from '../src/specify/host/use-specify-host.ts';
import { followedAnswers, forEngine, forScreens, statedRows } from '../src/specify/edits/adapter.ts';
import { groupQuestions, needs, rowState } from '../src/specify/review.ts';
import { PendingEdits } from '../src/specify/edits/pending.ts';

const { modulePath, wasmPath } = requireEngine();
const dir = mkdtempSync(join(tmpdir(), 'specify-host-'));
let client;

before(async () => {
  // The engine as the worker loads it from a host's wasmUrl: its glue, started on the .wasm read from disk.
  const shim = join(dir, 'engine.mjs');
  const glue = JSON.stringify(pathToFileURL(modulePath).href);
  writeFileSync(shim, `import init from ${glue};
import { readFileSync } from 'node:fs';
export * from ${glue};
export default () => init({ module_or_path: readFileSync(${JSON.stringify(wasmPath)}) });\n`);
  const out = join(dir, 'worker.mjs');
  await build({ entryPoints: [new URL('../src/engine/intent.worker.ts', import.meta.url).pathname], bundle: true, format: 'esm', platform: 'node',
    outfile: out, external: ['@draftwright/specify-pmi-wasm'], logLevel: 'silent' });
  const replies = [];
  globalThis.self = { postMessage: (m) => replies.shift()?.(m) };
  await import(pathToFileURL(out).href);
  const worker = {
    postMessage(data) {
      if (data.id !== undefined) replies.push((m) => worker.onmessage({ data: m }));
      globalThis.self.onmessage({ data });
    },
    terminate() {}, onmessage: null, onerror: null, onmessageerror: null,
  };
  client = new WorkerClient(() => worker);
  worker.postMessage({ wasmUrl: pathToFileURL(shim).href });
});


const plate = readFileSync(new URL('../../tests/fixtures/parts/plate.step', import.meta.url));
const pin = readFileSync(new URL('../../tests/fixtures/parts/pin.step', import.meta.url));
const assembly = readFileSync(new URL('../../tests/fixtures/parts/assembly.step', import.meta.url));
const file = (name, bytes, sourceId = name, part) => ({ name, bytes: new Uint8Array(bytes), sourceId, ...(part === undefined ? {} : { part }) });
const rowsOf = (bytes) => {
  const engine = new IntentEngine('written.step', bytes);
  try { return Object.fromEntries(JSON.parse(engine.table()).rows.map((r) => [r.id, r])); } finally { engine.free(); }
};
/** A host on ``f`` with the options a test names, its table read. */
async function hostOn(f, options = {}) {
  const host = new SpecifyHost({ client, file: f, answers: {}, ...options });
  await host.setFile(f);
  return host;
}
const dimension = { id: 'length:1', what: 'the 40 mm width', kind: 'size', faces: [6], reference: [] };

test('the review props come from the file table: stated rows, unit, one view, taken keys', async () => {
  const saved = await client.edit(file('plate.step', plate), { edits: { fill: { 'part.material': 'Aluminium 6061' } } });
  assert.equal(saved.written, true);
  const stated = await hostOn(file('stated.step', saved.bytes));
  const props = stated.reviewProps();
  assert.ok(props, 'props once the table is read');
  assert.match(String(props.stated.values['part.material']), /Aluminium 6061/);
  assert.ok(props.stated.texts['part.material']);
  assert.equal(props.lengthUnit, 'mm');
  assert.ok(props.oneView.rows.some((r) => r.id === 'part.material' && r.state === 'stated'));
  assert.deepEqual(props.takenKeys, []);
  const bare = await hostOn(file('plate.step', plate));
  assert.deepEqual(bare.reviewProps().stated.values, {}, 'a bare plate states nothing');
  assert.equal(bare.reviewProps().calledOutDimensions.size, 0);
});

test('the edit list composes answers, a removal and a call-out; the row\'s last word stands', async () => {
  const saved = await client.edit(file('plate.step', plate), { edits: { fill: { 'part.material': 'Aluminium 6061' } } });
  const host = await hostOn(file('stated.step', saved.bytes), { answers: { 'part.general_tolerance': 'ISO 2768-m', 'part.material': 'Aluminium 6061' } });
  const props = host.reviewProps();
  props.stated.onRemove('part.material');
  assert.equal(host.reviewProps().stated.removed.has('part.material'), true);
  assert.equal(host.reviewProps().callOutDimension(dimension, '0.1'), true);
  const list = await host.compose();
  assert.equal(list.fill['part.general_tolerance'], 'ISO 2768-m');
  assert.ok(list.items.remove.some((t) => typeof t === 'string' || t.id === 'part.material'), 'the bin is a removal');
  const [key] = Object.keys(list.fill).filter((k) => k.startsWith('extra.'));
  assert.ok(key, 'the call-out is an Added by you entry');
  assert.equal(list.fill[key].value, '±0.1');
  assert.deepEqual([...host.reviewProps().calledOutDimensions], [['length:1', '0.1']]);
  assert.deepEqual(host.reviewProps().takenKeys.includes(key), true);
});

test('a call-out reaches the host\'s answers, and taking it back removes it', async () => {
  let answers = { 'part.material': 'Steel' };
  const host = await hostOn(file('plate.step', plate), { answers, onAnswers: (a) => { answers = a; } });
  host.reviewProps().callOutDimension(dimension, '0.1');
  const key = Object.keys(answers).find((k) => k.startsWith('extra.'));
  assert.ok(key && answers['part.material'] === 'Steel');
  host.options.answers = answers;
  host.reviewProps().callOutDimension(dimension, '');
  assert.equal(Object.keys(answers).some((k) => k.startsWith('extra.')), false);
});

test('Save accepting defaults writes what the defaults answer; without it, only what was answered', async () => {
  const plain = await (await hostOn(file('plate.step', plate), { answers: { 'part.material': 'Steel' } })).compose();
  const defaulted = await (await hostOn(file('plate.step', plate), { answers: { 'part.material': 'Steel' }, acceptDefaults: true })).compose();
  assert.deepEqual(Object.keys(plain.fill), ['part.material']);
  assert.ok(Object.keys(defaulted.fill ?? {}).length > 1 || Object.keys(defaulted).some((k) => k !== 'fill'), 'defaults add entries');
  assert.equal(defaulted.fill['part.material'], 'Steel');
});

test('a host whose Save writes the defaults tells the review so: its suggestions are accepted (#371)', async () => {
  const plain = await hostOn(file('plate.step', plate), { answers: { 'part.material': 'Steel' } });
  const defaulted = await hostOn(file('plate.step', plate), { answers: { 'part.material': 'Steel' }, acceptDefaults: true });
  assert.equal(plain.reviewProps().keepsDefaults, undefined);
  assert.equal(defaulted.reviewProps().keepsDefaults, true);
});

test('accepted defaults write the general dimensions and the empty decisions, as a 0.2 answers file does', async () => {
  const host = await hostOn(file('plate.step', plate), { answers: {}, acceptDefaults: true });
  const accepted = await client.acceptDefaults(file('plate.step', plate), {});
  const dims = Object.keys(accepted).filter((id) => id.startsWith('length:') || id.startsWith('location:'));
  const empty = Object.entries(accepted).filter(([, v]) => Array.isArray(v) && !v.length).map(([id]) => id);
  const edits = await host.compose();
  const sent = new Set([...Object.keys(edits.fill ?? {}), ...(edits.none ?? [])]);
  assert.ok(dims.length + empty.length > 0, 'the plate has general dimensions or empty decisions to check');
  for (const id of [...dims, ...empty]) assert.ok(sent.has(id), `${id} is in the edit list`);
  for (const id of empty) assert.ok((edits.none ?? []).includes(id), `${id} is a decision of none`);
  const saved = await host.save();
  assert.equal(saved.written, true, saved.message);
});

test('the BOM rule: bom.* entries only when the table has bom.* rows; the host can opt out', async () => {
  const answers = { 'part.material': 'Steel', 'bom.item': '12' };
  const ruled = await (await hostOn(file('plate.step', plate), { answers })).compose();
  assert.equal('bom.item' in ruled.fill, false);
  assert.equal(ruled.fill['part.material'], 'Steel');
  const optedOut = await (await hostOn(file('plate.step', plate), { answers, bom: false })).compose();
  assert.equal(optedOut.fill['bom.item'], '12');
});

test('beforeSave gets the composed list and returns the one sent: an entry it drops is not in the saved file', async () => {
  let seen;
  const answers = { 'part.material': 'Aluminium 6061', 'part.general_tolerance': 'ISO 2768-m' };
  const host = await hostOn(file('plate.step', plate), { answers, beforeSave: (edits) => {
    seen = structuredClone(edits);
    const { 'part.general_tolerance': _, ...fill } = edits.fill;
    return { ...edits, fill };
  } });
  const done = await host.save();
  assert.equal(done.written, true, done.message);
  assert.ok('part.general_tolerance' in seen.fill, 'the hook saw the composed list');
  const rows = rowsOf(done.bytes);
  assert.equal(rows['part.material'].state, 'stated');
  assert.notEqual(rows['part.general_tolerance'].state, 'stated', 'the dropped entry is not in the file');
});

test('Save applies the list, carries project and payload, reads the saved file again and reports', async () => {
  const saved = [];
  const host = await hostOn(file('plate.step', plate), { answers: { 'part.material': 'Aluminium 6061' }, payload: { name: 'test-app', value: { n: 1 } }, onSaved: (o, f) => saved.push([o, f]) });
  assert.deepEqual(host.reviewProps().stated.values, {});
  const done = await host.save();
  assert.equal(done.written, true, done.message);
  assert.equal(saved.length, 1);
  assert.ok(host.getSnapshot().lastReport);
  assert.equal(host.getSnapshot().saving, false);
  assert.match(String(host.reviewProps().stated.values['part.material']), /Aluminium 6061/, 'new table, new props');
  assert.equal(host.pendingEdits().size, 0);
  assert.equal(await host.save(), null, 'answers equal to the file leave nothing to apply');
});

test('Save through a transport of the host\'s own sends the same list; a refusal is reported whole', async () => {
  let sent;
  const via = await hostOn(file('plate.step', plate), { answers: { 'part.material': 'Steel' }, saveVia: async (edits, f) => { sent = edits; return client.edit(f, { edits }); } });
  assert.equal((await via.save()).written, true);
  assert.equal(sent.fill['part.material'], 'Steel');
  const refused = await hostOn(file('plate.step', plate), { answers: { 'no.such:row': 'x' } });
  const outcome = await refused.save();
  assert.equal(outcome.written, false);
  assert.ok(refused.getSnapshot().refused.failures.length >= 1);
});

test('a new file re-reads the table and drops the held edits; the props match the new file', async () => {
  const saved = await client.edit(file('plate.step', plate), { edits: { fill: { 'part.material': 'Aluminium 6061' } } });
  const a = file('a.step', saved.bytes);
  const host = await hostOn(a);
  host.reviewProps().stated.onRemove('part.material');
  assert.equal(host.pendingEdits().size, 1);
  assert.ok(host.reviewProps().stated.values['part.material']);
  const b = file('b.step', plate);
  const reading = host.setFile(b);
  assert.equal(host.reviewProps(), null, 'no props for the old file while the new one is read');
  await reading;
  assert.deepEqual(host.reviewProps().stated.values, {}, 'the stated rows are B\'s');
  assert.equal(host.pendingEdits().size, 0, 'the old file\'s edits are gone');
});

test('a call-out and a bin outlast a part switch, per part, and still save', async () => {
  const parts = await client.request('parts', { name: 'assembly.step', bytes: new Uint8Array(assembly) });
  assert.ok(parts.length >= 2, 'the fixture has two parts');
  const bytes = new Uint8Array(assembly);
  const at = (part) => ({ name: 'assembly.step', bytes, sourceId: `assembly.step#${part}`, part });
  const host = await hostOn(at(0));
  assert.equal(host.reviewProps().callOutDimension(dimension, '0.1'), true);
  assert.equal(host.pendingEdits().size, 1);
  await host.setFile(at(1));
  assert.equal(host.pendingEdits().size, 0, 'part 1 has none of part 0\'s');
  assert.equal(host.reviewProps().calledOutDimensions.size, 0);
  await host.setFile(at(0));
  assert.deepEqual([...host.reviewProps().calledOutDimensions], [['length:1', '0.1']], 'back on part 0 the call-out is still there');
  const list = await host.compose();
  assert.ok(Object.keys(list.fill).some((k) => k.startsWith('extra.')), 'and still saves');
  const done = await host.save();
  assert.equal(done.written, true, done.message);
});

test('the BOM rule keeps bom.* entries when the table has bom.* rows', () => {
  const row = (id) => ({ id, kind: 'bom', feature: 'bom', faces: [], state: 'gap', open: false });
  const read = (rows) => ({ table: { rows, file_pmi: [], decided_none: [] }, bare: [], model: { part: null, features: [], datums: null, other: [] }, analysis: { existing: [] }, stated: { ids: new Set(), values: {}, questions: [], texts: {}, decided: new Set() } });
  const answers = { 'bom.make_buy': 'buy', 'part.material': 'Steel' };
  assert.deepEqual(composeEditList(read([row('bom.make_buy'), row('part.material')]), answers, new PendingEdits()).fill, answers);
  assert.deepEqual(composeEditList(read([row('part.material')]), answers, new PendingEdits()).fill, { 'part.material': 'Steel' });
});

test('drafts lie under the held edits and are sent with them; a person\'s edit on the row replaces the draft', async () => {
  const drafts = { 0: { fill: { 'part.material': 'Brass' }, none: [] } };
  const host = await hostOn(file('plate.step', plate), { drafts });
  const all = host.allPending();
  assert.equal(all.get(0).get('part.material').kind, 'fill');
  assert.equal(all.get(0).get('part.material').draft, true);
  assert.equal(host.pendingEdits().get('part.material').draft, true);
  assert.equal((await host.compose()).fill['part.material'], 'Brass');
  // The person's own edit on that row: held, replaces the draft, and a draft is never held itself.
  host.setPending(host.pendingEdits().with({ kind: 'fill', id: 'part.material', name: 'Material', value: 'Steel', text: 'Steel' }));
  assert.equal(host.pendingEdits().get('part.material').value, 'Steel');
  assert.equal(host.pendingEdits().get('part.material').draft, undefined);
  host.setPending(host.pendingEdits());
  assert.equal(host.pendingEdits().size, 1);
  host.options.drafts = {};
  host.setPending(new PendingEdits());
  assert.equal(host.pendingEdits().size, 0, 'with the drafts gone and no held edit, nothing is listed');
});

test('a transport of the host\'s own gets a list per part for several parts, and the held edits are rebased on what was written (an answer given during the save is rebuilt against it)', async () => {
  const bytes = new Uint8Array(assembly);
  const at = (part, gen = 0) => ({ name: 'assembly.step', bytes, sourceId: `assembly.step#${part}${gen ? `@${gen}` : ''}`, part });
  const sentTo = [];
  let host;
  host = await hostOn(at(0), { several: true, keepHeld: true, drafts: { 1: { fill: { 'part.material': 'Brass' } } },
    saveVia: async (edits, f) => { sentTo.push(edits);
      // While the save runs the person answers part 0's material again, and gives the other a note: both are rebuilt against the saved file.
      host.answered(0, 'part.material', 'Titanium');
      return client.edit(f, { edits: edits.find((l) => l.part === 0).edits }); } });
  host.setPending(host.pendingEdits().with({ kind: 'fill', id: 'part.material', name: 'Material', value: 'Steel', text: 'Steel' }));
  const done = await host.save();
  assert.equal(done.written, true, done.message);
  assert.deepEqual(sentTo[0].map((l) => l.part), [0, 1], 'a list per part with edits, drafts included');
  assert.equal(sentTo[0][1].edits.fill['part.material'], 'Brass');
  // The sent edit is gone; the one made during the save is held again against the saved file (a change of what it wrote).
  const now = host.allPending().get(0);
  assert.equal(now.size, 1, 'only the answer given during the save is held');
  assert.deepEqual([now.get('part.material').kind, now.get('part.material').value, now.get('part.material').expect], ['change', 'Titanium', 'Steel'], 'rebuilt as a change of what was written');
});

test('an answer given while Save ran is rebuilt against the saved file, and one back to the old value goes', async () => {
  const f = file('plate.step', plate);
  const host = await hostOn(f, { keepHeld: true });
  const read = host.getSnapshot().read;
  host.answered(0, 'part.material', 'Steel', { read });
  assert.equal(host.pendingEdits().get('part.material').value, 'Steel');
  let reopened;
  host.options.saveVia = async (edits, file) => {
    // The person changes the answer mid-save.
    host.answered(0, 'part.material', 'Titanium', { read });
    const done = await client.edit(file, { edits });
    reopened = { written: true, file: { ...file, bytes: done.bytes, sourceId: 'plate.step@1' } };
    return reopened;
  };
  const done = await host.save();
  assert.equal(done.written, true);
  const edit = host.pendingEdits().get('part.material');
  assert.equal(edit.kind, 'change', 'a change on the saved value');
  assert.equal(edit.value, 'Titanium');
  assert.match(String(edit.expect), /Steel/);
  // Taking the answer back during a save: the saved value is removed again.
  host.options.saveVia = async (edits, file) => {
    host.answered(0, 'part.material', undefined, { read: host.getSnapshot().read });
    const out = await client.edit(file, { edits });
    return { written: true, file: { ...file, bytes: out.bytes, sourceId: 'plate.step@2' } };
  };
  host.discard();
  host.answered(0, 'part.material', 'Gold', { read: host.getSnapshot().read });
  const second = await host.save();
  assert.equal(second.written, true);
  assert.equal(host.pendingEdits().get('part.material').kind, 'remove', 'back to nothing: the saved value is a removal');
});

test('composeAll gives every part\'s list as Save would send it, sends nothing and keeps the held edits', async () => {
  const bytes = new Uint8Array(assembly);
  const at = (part) => ({ name: 'assembly.step', bytes, sourceId: `assembly.step#${part}`, part });
  let sent = 0;
  const spy = { request: (...a) => client.request(...a), acceptDefaults: (...a) => client.acceptDefaults(...a), edit: async (...a) => { sent++; return client.edit(...a); } };
  const host = await hostOn(at(0), { client: spy, several: true, keepHeld: true, drafts: { 1: { fill: { 'part.material': 'Brass' } } } });
  host.setPending(host.pendingEdits().with({ kind: 'fill', id: 'part.material', name: 'Material', value: 'Steel', text: 'Steel' }));
  const all = await host.composeAll();
  assert.deepEqual(all.map((l) => l.part), [0, 1]);
  assert.equal(all[0].edits.fill['part.material'], 'Steel');
  assert.equal(all[1].edits.fill['part.material'], 'Brass');
  assert.equal(sent, 0, 'nothing sent, even without saveVia');
  assert.equal(host.pendingEdits().size, 1, 'the edit is still held');
  assert.deepEqual(await host.composeAll(), all, 'the same again');
});

test('several parts without saveVia throw before anything is sent', async () => {
  let sent = 0;
  const spy = { request: (...a) => client.request(...a), acceptDefaults: (...a) => client.acceptDefaults(...a), edit: async (...a) => { sent++; return client.edit(...a); } };
  const host = await hostOn(file('plate.step', plate), { client: spy, several: true });
  host.setPending(host.pendingEdits().with({ kind: 'fill', id: 'part.material', name: 'Material', value: 'Steel', text: 'Steel' }));
  await assert.rejects(() => host.save(), /several parts need saveVia/);
  assert.equal(sent, 0);
  assert.equal(host.getSnapshot().saving, false);
  assert.equal(host.pendingEdits().size, 1, 'the edit is still held');
});

test('held edits round-trip through JSON into a fresh host and survive its first file; onHeldChange gets them; a save drops what it sent', async () => {
  const bytes = new Uint8Array(assembly);
  const at = (part) => ({ name: 'assembly.step', bytes, sourceId: `assembly.step#${part}`, part });
  const seen = [];
  const host = await hostOn(at(0), { keepHeld: true, onHeldChange: (kind, part, held) => seen.push({ kind, part, held }) });
  assert.equal(host.reviewProps().callOutDimension(dimension, '0.1'), true);
  host.setPending(host.pendingEdits().with({ kind: 'fill', id: 'part.material', name: 'Material', value: 'Steel', text: 'Steel' }));
  const held = host.heldEdits();
  assert.deepEqual(seen.at(-1).held, held, 'onHeldChange carries the held edits');
  assert.equal(held.version, 1);
  assert.ok(Object.keys(held.callOuts).length >= 1);
  const revived = JSON.parse(JSON.stringify(held));
  const fresh = await hostOn(at(0), { held: revived });
  assert.deepEqual(fresh.heldEdits(), held, 'the same edits, call-out keys and displaced entries');
  assert.deepEqual(fresh.pendingEdits().values(), host.pendingEdits().values());
  // A different first file does not drop them either, and a later change of the option is ignored.
  const other = await hostOn(file('plate.step', plate), { held: revived });
  assert.deepEqual(other.heldEdits(), held);
  other.options.held = { version: 1, parts: {}, callOuts: {}, displaced: {} };
  await other.setFile(file('plate2.step', plate));
  assert.equal(other.heldEdits().parts['0'], undefined, 'a second, new file drops them as any held edits go');
  assert.deepEqual((await hostOn(at(0), { held: { ...revived, version: 2 } })).heldEdits().parts, {}, 'an unknown version is none');
  // Save: what was sent is no longer held, and the host is told.
  const saved = [];
  const p = await hostOn(file('plate.step', plate), { held: { version: 1, parts: { 0: [{ kind: 'fill', id: 'part.material', name: 'Material', value: 'Steel', text: 'Steel' }] }, callOuts: {}, displaced: {} },
    onHeldChange: (kind, part, h) => saved.push({ kind, part, h }) });
  assert.equal(p.heldEdits().parts['0'].length, 1);
  assert.equal((await p.save()).written, true);
  assert.deepEqual(p.heldEdits().parts, {});
  assert.deepEqual(saved.at(-1).h.parts, {}, 'the host persisting held edits is told the sent ones are gone');
});

test('the hook renders: no props until the table is read, with its first snapshot', () => {
  let seen;
  const Probe = () => { seen = useSpecifyHost({ client, file: file('plate.step', plate), answers: {} }); return null; };
  renderToString(createElement(Probe));
  assert.equal(seen.reviewProps, null);
  assert.equal(seen.externalAnswers, null, 'null, not an empty object, until the table is read');
  assert.equal(seen.externalReview, null);
  assert.equal(seen.ready, false);
  assert.equal(seen.saving, false);
  assert.equal(seen.pending.size, 0);
  assert.equal(typeof seen.save, 'function');
});

// A file Specify wrote already states its answers: composing them again, defaults accepted, is no edit (a host that
// opens the written file, re-applies its stored answers and saves must find nothing to write).
const spindleSample = readFileSync(new URL('../../tests/fixtures/spindle.step', import.meta.url));
for (const name of ['spindle', 'spindle_pmi_before', '19-spindle-semantic-links-only', 'cast_bearing_unit_before', 'gramil_shaft_before', 'enclosure_base_pmi_before']) {
  test(`composing over a file Specify wrote is idempotent: ${name}`, async () => {
    const bytes = name === 'spindle' ? spindleSample : gunzipSync(readFileSync(new URL(`./fixtures/${name}.step.gz`, import.meta.url)));
    const first = await hostOn(file(`${name}.step`, bytes), { answers: {}, acceptDefaults: true });
    const all = await client.acceptDefaults(file(`${name}.step`, bytes), {});
    const written = await client.edit(file(`${name}.step`, bytes), { edits: await first.compose() });
    assert.equal(written.written, true);
    // The person's answers alone (none), and the full answer set the first save was composed from.
    for (const answers of [{}, all]) {
      const again = await hostOn(file(`${name}-written.step`, written.bytes), { answers, acceptDefaults: true });
      assert.deepEqual(await again.compose(), {}, 'nothing to write');
      assert.equal(await again.save(), null);
    }
  });
}

test('general dimensions: stated rows and the review include them on request, and forEngine keeps the ids it is told to', () => {
  const q = (id) => ({ id, prompt: id, kind: 'text' });
  const table = { rows: [
    { id: 'length:planes:1-9', state: 'stated', value: '±0.1' },
    { id: 'part.material', state: 'stated', value: 'Steel' },
  ] };
  const bare = [q('length:planes:1-9'), q('part.material')];
  const review = { questions: [q('length:planes:1-9'), q('location:holes:3'), q('part.material'), q('part.notes')], open: ['length:planes:1-9', 'location:holes:3', 'part.notes'], intent: {}, problems: [] };
  const plain = statedRows(table, bare);
  assert.deepEqual([...plain.ids], ['part.material'], 'by default a general dimension is no stated row');
  assert.deepEqual(forScreens(review, plain).questions.map((x) => x.id), ['part.notes', 'part.material']);
  const withDims = statedRows(table, bare, undefined, { generalDimensions: true });
  assert.deepEqual([...withDims.ids].sort(), ['length:planes:1-9', 'part.material']);
  const shown = forScreens(review, withDims, { generalDimensions: true });
  assert.deepEqual(shown.questions.map((x) => x.id), ['location:holes:3', 'part.notes', 'length:planes:1-9', 'part.material']);
  assert.deepEqual(shown.open, ['location:holes:3', 'part.notes']);
  const answers = { 'part.material': 'Steel', 'length:planes:1-9': '±0.1', 'part.notes': 'x' };
  assert.deepEqual(Object.keys(forEngine(answers, withDims)), ['part.notes'], 'stated rows are stripped');
  assert.deepEqual(Object.keys(forEngine(answers, withDims, { keep: ['length:planes:1-9'] })), ['length:planes:1-9', 'part.notes']);
  assert.deepEqual(Object.keys(forEngine(answers, withDims, { keep: new Set(['part.material']) })), ['part.material', 'part.notes']);
});

test('an answer the save reports as waiting stays held after the save, and the props carry it as `waiting`', async () => {
  const waiting = [{ entry: 'fill["part.notes"]', id: 'part.notes', waits_for: ['part.general_tolerance'], message: 'waits' }];
  const host = await hostOn(file('plate.step', plate), { saveVia: async (edits, f) => {
    const written = await client.edit(f, { edits: { fill: { 'part.material': 'Brass' } } });
    return { written: true, report: { ...written.report, waiting } };
  } });
  host.setPending(host.pendingEdits()
    .with({ kind: 'fill', id: 'part.material', name: 'Material', value: 'Brass', text: 'Brass' })
    .with({ kind: 'fill', id: 'part.notes', name: 'Notes', value: 'x', text: 'x' }));
  assert.equal((await host.save()).written, true);
  assert.deepEqual(host.pendingEdits().values().map((e) => e.id), ['part.notes'], 'the written edit goes, the waiting one stays');
  assert.deepEqual(host.reviewProps().waiting, [{ part: 0, id: 'part.notes', waits_for: ['part.general_tolerance'], message: 'waits' }]);
});

// #344: a refusal the writer reports reaches the panel: the props carry the report's not_written lines.
test('what the save reports as not written is carried in the props as `notWritten`, in the report\'s words', async () => {
  const line = 'answer part.material (\'Brass\'): the plan supplied no writable PMI on this feature; remains open';
  const host = await hostOn(file('plate.step', plate), { saveVia: async (edits, f) => {
    const written = await client.edit(f, { edits: { fill: { 'part.material': 'Brass' } } });
    return { written: true, report: { ...written.report, not_written: [line] } };
  } });
  assert.deepEqual(host.reviewProps().notWritten, [], 'nothing before a save');
  host.setPending(host.pendingEdits().with({ kind: 'fill', id: 'part.material', name: 'Material', value: 'Brass', text: 'Brass' }));
  assert.equal((await host.save()).written, true);
  assert.deepEqual(host.reviewProps().notWritten, [{ part: 0, message: line, question: 'part.material' }]);
  // Another file shows none of this file's lines: the report is the saved file's.
  await host.setFile(file('pin.step', readFileSync(new URL('../../tests/fixtures/parts/pin.step', import.meta.url))));
  assert.deepEqual(host.reviewProps()?.notWritten ?? [], [], 'another file shows no lines from the last one');
});

// The editor's sequence: write with the part's choices, reopen the bytes, and compose a partial answer set with defaults accepted.
test('composing a partial answer set over a file Specify wrote is no edit (the editor\'s sequence)', async () => {
  const bytes = readFileSync(new URL('../../tests/fixtures/spindle-sample.step', import.meta.url));
  const first = await hostOn(file('spindle.step', bytes), { answers: { 'part.locating': '± dimensions', 'part.material': '6082-T6', 'datum.A': [6] }, acceptDefaults: true });
  const list = await first.compose();
  assert.ok(Object.keys(list).length, 'the first write has edits');
  const written = await client.edit(file('spindle.step', bytes), { edits: list });
  assert.equal(written.written, true, written.message);
  const again = await hostOn(file('spindle-written.step', written.bytes), { answers: { 'part.material': '6082-T6', 'datum.A': [6] }, acceptDefaults: true });
  const accepted = await client.acceptDefaults(file('spindle-written.step', written.bytes), { 'part.material': '6082-T6', 'datum.A': [6] });
  assert.equal(accepted['part.locating'], '± dimensions', "the file's stored choice is kept");
  assert.deepEqual(accepted['datum.C'], [], 'the empty datum decision is accepted too');
  assert.deepEqual(await again.compose(), {}, 'nothing to write');
  assert.equal(await again.save(), null);
});

test('the hook returns the file\'s stated rows, and externalAnswers is the stated values with the host\'s answers over them', async () => {
  const saved = await client.edit(file('plate.step', plate), { edits: { fill: { 'part.material': 'Aluminium 6061' } } });
  const f = file('stated.step', saved.bytes);
  const read = (await hostOn(f)).currentRead();
  let seen;
  const Probe = ({ generalDimensions }) => { seen = useSpecifyHost({ client, file: f, read, answers: { 'part.notes': 'x' }, generalDimensions }); return null; };
  renderToString(createElement(Probe, {}));
  assert.deepEqual([...seen.stated.ids], ['part.material']);
  assert.match(String(seen.externalAnswers['part.material']), /Aluminium 6061/, 'a stated row reads as answered');
  assert.equal(seen.externalAnswers['part.notes'], 'x');
  assert.deepEqual(Object.keys(forEngine(seen.externalAnswers, seen.stated)).sort(), ['part.notes'], 'forEngine strips what the file states');
  assert.deepEqual(Object.keys(forEngine(seen.externalAnswers, seen.stated, { keep: ['part.material'] })).sort(), ['part.material', 'part.notes']);
  assert.equal(seen.externalReview, null, 'the review is made after render');
  // The option reaches the stated rows the hook returns: a general dimension the file states is one with it, none without.
  const withDims = { ...read, table: { ...read.table, rows: [...read.table.rows, { id: 'length:planes:1-2', state: 'stated', value: '±0.1' }] },
    bare: [...read.bare, { id: 'length:planes:1-2', prompt: 'length', kind: 'text' }] };
  const Dims = ({ on }) => { seen = useSpecifyHost({ client, file: f, read: withDims, answers: {}, generalDimensions: on }); return null; };
  renderToString(createElement(Dims, { on: false }));
  assert.equal(seen.stated.ids.has('length:planes:1-2'), false);
  renderToString(createElement(Dims, { on: true }));
  assert.equal(seen.stated.ids.has('length:planes:1-2'), true);
  assert.equal(seen.externalAnswers['length:planes:1-2'], '±0.1');
});

// The review a host passes straight to SpecifyReview's externalReview is the engine's whole review: with acceptDefaults the
// worker's `review` (what Save writes), so the intent has the general dimensions (the characteristics table's general row),
// and the problems are the engine's; questions and open are as the screens show them. A part whose defaults give general
// dimensions and a problem (its datum notes): the spindle's defaults no longer propose an uncited datum B, so it has none.
test('the host\'s review is the engine\'s whole review: intent with its general dimensions, problems, questions as the screens show them', async () => {
  const bytes = readFileSync(new URL('../../tests/fixtures/parts/default_datum_a_takes_every_coplanar_face.step', import.meta.url));
  const f = file('default_datum_a_takes_every_coplanar_face.step', bytes);
  const host = await hostOn(f, { acceptDefaults: true });
  const read = host.currentRead();
  const review = await host.review(read, read.stated);
  const engine = await client.request('review', { ...f, answers: {} });
  assert.ok(engine.intent.general.length > 0 && engine.problems.length > 0, 'the fixture has general dimensions and a problem');
  assert.deepEqual(review, forScreens(engine, read.stated), 'the engine\'s review, nothing stripped or recomputed');
  assert.deepEqual(review.intent.general, engine.intent.general);
  assert.deepEqual(review.problems, engine.problems);
  assert.ok(review.intent.anchors, 'the intent keeps its anchors');
  // Without acceptDefaults, the review of the answers alone, as whole.
  const plain = await hostOn(f, { answers: { 'part.material': '6082-T6' } });
  const given = await plain.review(read, read.stated);
  assert.deepEqual(given, forScreens(await client.request('review-given', { ...f, answers: { 'part.material': '6082-T6' } }), read.stated));
  assert.equal(given.intent.part.material, '6082-T6');
  assert.deepEqual(given.problems, engine.problems);
});

test('a review the engine refuses sets the host\'s error with its message; the next review made clears it', async () => {
  const host = await hostOn(file('plate.step', plate), { answers: { 'datum.A': 'not faces' } });
  const read = host.currentRead();
  assert.equal(await host.review(read, read.stated), null);
  const { error } = host.getSnapshot();
  assert.ok(error, 'error is set');
  const direct = await client.request('review-given', { ...file('plate.step', plate), answers: { 'datum.A': 'not faces' } }).then(() => null, (e) => e.message);
  assert.equal(error, direct, 'the engine\'s own message');
  host.options = { ...host.options, answers: {} };
  assert.ok(await host.review(read, read.stated));
  assert.equal(host.getSnapshot().error, null);
});

// Re-saving a removal: held edits restored onto the file that removal wrote are sent again; the engine reports the removal
// (and a clear of nothing stored, and notes answered as a list) unchanged, so the list sent is the rest of it, and nothing at all when that is all.
test('a removal or clear the file already shows done is dropped from the list Save sends', async () => {
  const saved = await client.edit(file('plate.step', plate), { edits: { fill: { 'part.material': 'Aluminium 6061' } } });
  const first = await hostOn(file('stated.step', saved.bytes), { answers: { 'part.notes': ['deburr', 'break edges'] } });
  first.reviewProps().stated.onRemove('part.material');
  const list = await first.compose();
  assert.ok(list.items.remove.length, 'the bin is a removal');
  const removed = await client.edit(file('stated.step', saved.bytes), { edits: list });
  assert.equal(removed.written, true, removed.message);
  const again = await hostOn(file('removed.step', removed.bytes), { answers: { 'part.notes': ['deburr', 'break edges'] }, held: JSON.parse(JSON.stringify(first.heldEdits())) });
  assert.ok(list.fill?.['part.notes'], 'the notes are written with the removal');
  assert.deepEqual(await again.compose(), {}, 'the removal and the notes (a list, stated as one text) sent again are no edit');
  const unchanged = await client.request('check-edits', { ...file('removed.step', removed.bytes), edits: { ...list, clear: ['part.coating'] } });
  assert.equal(unchanged.applicable, true, unchanged.message);
  assert.ok(unchanged.unchanged.includes('clear["part.coating"]'), JSON.stringify(unchanged.unchanged));
});

// The 3D view's PMI the hook builds (`scene`): the code the local app draws it with (host/scene.ts), on the engine's exact scene.
test('the drawn scene: an answer shows its value, an unanswered default is drawn as suggested, a held change draws its new value', async () => {
  const fill = { 'datum.A': [2], 'datum.B': [1], 'datum.C': [0], 'hole.function:holes:12': 'tapped:M5', 'hole.position:holes:12': '0.1' };
  const saved = await client.edit(file('plate.step', plate), { edits: { fill } });
  const f = file('stated.step', saved.bytes);
  const grid = 'hole.position:hole_patterns.grid:6.7.8.10.11.13';
  const gridFit = 'hole.function:hole_patterns.grid:6.7.8.10.11.13';
  const drawnOf = async (answers, held) => {
    const host = await hostOn(f, { answers });
    const read = host.currentRead();
    const review = await host.review(read, read.stated);
    if (held) host.answered(0, held[0], held[1], { read, review });
    const { drawn, semantic } = await host.drawnScene(read, review);
    assert.ok(drawn && semantic.size > 0, 'the scene is read and laid out');
    // Drawn as the engine presents it (#335): every callout keeps the plane the engine put it on.
    const planeIds = new Set(drawn.presentation.planes.map((p) => p.id));
    const placed = Object.values(drawn.presentation.items).flat().filter((g) => g.source === 'generated' && g.planeId);
    assert.ok(placed.length > 0 && placed.every((g) => planeIds.has(g.planeId)), 'each generated callout is on a plane the engine states');
    assert.equal(drawn.draftingNormalized, undefined, 'not laid out again by the UI');
    const items = (q) => Object.entries(drawn.links).filter(([, l]) => l.question === q)
      // A graphic Save wrote draws its text as strokes, named by it.
      .map(([item, l]) => ({ number: l.number, status: l.status, text: (drawn.presentation.items[item] ?? []).flatMap((g) => (g.text.length ? g.text : [g.name])).join(' ') }));
    return { host, read, review, items, state: host.sceneState(read, review) };
  };
  const plain = await drawnOf({});
  // Unanswered: Specify's default is drawn, as a suggestion Save does not write (no number).
  assert.ok(plain.state.suggested.includes(grid) && plain.state.suggested.includes(gridFit));
  assert.ok(plain.items(grid).some((i) => /⌀0\.6/.test(i.text)), 'the suggested position is drawn');
  assert.ok(plain.items(grid).every((i) => i.number === undefined), 'a suggestion has no number');
  // Answered: the answer's value, numbered as Save writes it; the other default stays suggested.
  const answered = await drawnOf({ [grid]: '0.3' });
  assert.ok(answered.items(grid).some((i) => /⌀0\.3/.test(i.text) && typeof i.number === 'number'), 'the answer is drawn and numbered');
  assert.ok(!answered.items(grid).some((i) => /⌀0\.6/.test(i.text)));
  assert.equal(answered.state.suggested.includes(grid), false);
  assert.ok(answered.state.suggested.includes(gridFit) && answered.items(gridFit).length > 0, 'the unanswered fit is still suggested');
  // A held change to a stated row: its new value is drawn, planned (unsaved), in place of the file's.
  const changed = await drawnOf({}, ['hole.position:holes:12', '0.2']);
  assert.equal(changed.host.pendingEdits().get('hole.position:holes:12')?.kind, 'change');
  assert.ok(changed.items('hole.position:holes:12').some((i) => /⌀0\.2/.test(i.text) && i.status === 'gap'));
  assert.ok(!changed.items('hole.position:holes:12').some((i) => /⌀0\.1/.test(i.text)));
  // The hook returns no drawn view without `scene`; with it, the props carry the slot until the scene is built (after render).
  let seen;
  const Probe = ({ scene }) => { seen = useSpecifyHost({ client, file: f, read: plain.read, answers: {}, scene }); return null; };
  renderToString(createElement(Probe, { scene: false }));
  assert.equal(seen.drawn, null);
  assert.equal('drawn' in seen.reviewProps, false, 'without scene the host draws its own');
  renderToString(createElement(Probe, { scene: true }));
  assert.equal(seen.drawn, null, 'built after render, once the review is made');
  assert.equal(seen.reviewProps.drawn, null);
  assert.ok(seen.reviewProps.sceneSemantic instanceof Map);
});

// Paul, 2026-11-29: a requirement the file states, changed and not saved, is drawn as the change (⌀0.17), marked unsaved, not the
// file's ⌀0.2; after Save it is the file's ⌀0.17, unmarked. The review's colour key follows the unsaved items (one-view).
test('the drawn scene: a held change of a stated tolerance draws the new value unsaved; after Save it is stated', async () => {
  const position = 'hole.position:holes:12';
  const fill = { 'datum.A': [2], 'datum.B': [1], 'datum.C': [0], 'hole.function:holes:12': 'tapped:M5', [position]: '0.2' };
  const written = await client.edit(file('plate.step', plate), { edits: { fill } });
  const host = await hostOn(file('stated.step', written.bytes));
  const drawnNow = async () => {
    const read = host.currentRead();
    const review = await host.review(read, read.stated);
    const { drawn } = await host.drawnScene(read, review);
    return { read, review, items: Object.entries(drawn.links).filter(([, l]) => l.question === position)
      // A graphic Save wrote draws its text as strokes, named by it.
      .map(([item, l]) => ({ status: l.status, number: l.number, text: (drawn.presentation.items[item] ?? []).flatMap((g) => (g.text.length ? g.text : [g.name])).join(' ') })) };
  };
  const before = await drawnNow();
  const frame = (items) => items.filter((i) => /⌀0\.\d/.test(i.text));
  assert.deepEqual(frame(before.items).map((i) => [i.status, /⌀0\.2\b/.test(i.text)]), [['stated', true]], JSON.stringify(before.items));
  host.answered(0, position, '0.17', { read: before.read, review: before.review });
  assert.equal(host.pendingEdits().get(position)?.kind, 'change');
  const held = await drawnNow();
  const shown = frame(held.items);
  assert.equal(shown.length, 1, JSON.stringify(held.items));
  assert.match(shown[0].text, /⌀0\.17/);
  assert.equal(shown[0].status, 'gap', 'planned: unsaved');
  assert.equal(shown[0].number, frame(before.items)[0].number, 'the number Save keeps for it');
  const done = await host.save();
  assert.equal(done.written, true, done.message);
  assert.equal(host.pendingEdits().size, 0);
  const after = frame((await drawnNow()).items);
  assert.equal(after.length, 1, JSON.stringify(after));
  assert.match(after[0].text, /⌀0\.17/);
  assert.equal(after[0].status, 'stated');
});

// A "None needed" kept as 'none' for the part's notes (the old answer shape) is no notes: over a file stating notes, the change
// the host composes takes them away (written as decided none); over a file whose notes are decided none, it is no edit.
test('part.notes \'none\' composes to no notes: a change over stated notes, nothing over none', async () => {
  const stated = await client.edit(file('plate.step', plate), { edits: { fill: { 'part.notes': ['deburr', 'break edges'] } } });
  const host = await hostOn(file('notes.step', stated.bytes), { answers: { 'part.notes': 'none' } });
  const list = await host.compose();
  assert.deepEqual(list.change?.['part.notes']?.to, []);
  const saved = await host.save();
  assert.equal(saved.written, true, saved.message);
  assert.equal(rowsOf(new Uint8Array(saved.bytes))['part.notes'].state, 'decided_none');
  const again = await hostOn(file('none.step', saved.bytes), { answers: { 'part.notes': 'none' } });
  assert.deepEqual(await again.compose(), {});
  const bare = await hostOn(file('plate.step', plate), { answers: { 'part.notes': 'none' } });
  assert.deepEqual((await bare.compose()).none, ['part.notes']);
  // The review takes it too (the engine's answers take the notes as a list).
  const read = bare.currentRead();
  assert.ok(await bare.review(read, read.stated), bare.getSnapshot().error ?? '');
});

// A general dimension's answer is keyed by the faces it is measured between. When datum B moves (face 1 to face 3), the
// engine re-plans the hole's location as location:holes:3-9 and moves the answer given to location:holes:1-9 there: the
// review reports the move, the host's answers read as answered under the new id, and Save writes the location from B.
test('a general dimension\'s answer follows a moved datum: the review shows the new row answered and Save writes it', async () => {
  const f = file('plate.step', plate);
  const all = await client.acceptDefaults(f, { 'part.material': '6082-T6' });
  assert.equal(all['location:holes:1-9'], '30 ±0.2 from B');
  const answers = { ...all, 'datum.B': [3] };
  for (const acceptDefaults of [false, true]) {
    const host = await hostOn(f, { answers, acceptDefaults, generalDimensions: true });
    const read = host.currentRead();
    const review = await host.review(read, read.stated);
    assert.deepEqual(review.followed, [{ from: 'location:holes:1-9', to: 'location:holes:3-9', value: '30 ±0.2 from B' }]);
    assert.ok(!review.open.includes('location:holes:3-9'), `open: ${review.open}`);
    // What the hook passes as externalAnswers: the new row answered, as the review lists it.
    const shown = followedAnswers({ ...read.stated.values, ...answers }, review);
    assert.equal(shown['location:holes:3-9'], '30 ±0.2 from B');
    assert.equal('location:holes:1-9' in shown, false);
    const q = review.questions.find((x) => x.id === 'location:holes:3-9');
    assert.ok(q, 'the review asks the new row');
    assert.equal(needs(q, shown), null);
    const row = groupQuestions(review.questions).find((g) => g.questions.includes(q));
    assert.equal(rowState(row, shown), 'set', 'the row reads as answered');
    // The intent's row is the person's answer, not a suggestion.
    const planned = review.intent.general.find((r) => r.question === 'location:holes:3-9');
    assert.ok(planned && planned.default !== true, JSON.stringify(planned));
  }
  // Save composes the answers as given (the table's row for the hole, and B's new face) and the engine writes the
  // location from B's face.
  const host = await hostOn(f, { answers });
  const edits = await host.compose();
  assert.equal(edits.fill['location:holes:1-9'], '30 ±0.2 from B');
  assert.deepEqual(edits.fill['datum.B'], [3]);
  const saved = await host.save();
  assert.equal(saved.written, true, saved.message);
  const rows = rowsOf(host.currentRead().file.bytes);
  assert.equal(rows['location:holes:3-9']?.state, 'stated');
});
