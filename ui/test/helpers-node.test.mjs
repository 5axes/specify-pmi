// The built ./helpers entry loads under plain Node (no CSS, no DOM) and has what a host's Node code and tests use.
// Needs dist/ (npm run build); test:package runs it with HELPERS_DIST=required so a missing build fails there.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const entry = resolve(import.meta.dirname, '../dist/helpers.js');
const built = existsSync(entry);
if (!built && process.env.HELPERS_DIST === 'required') throw new Error('dist/helpers.js is missing; run `npm run build`');

test('dist/helpers.js imports under plain Node and exports the host surface', { skip: !built && 'dist/ not built' }, () => {
  const names = ['as9102', 'xlsx', 'zip', 'workbookFiles', 'diffQuery', 'WorkerClient', 'createIntentEngine',
    'tolerancingMode', 'intentParts', 'intentPart', 'editorDefault', 'readCarried', 'characteristics'];
  const script = `import(${JSON.stringify(pathToFileURL(entry).href)}).then(m => console.log(JSON.stringify(Object.keys(m))))`;
  // A fresh Node, no loader flags: what a host's own process does.
  const exported = JSON.parse(execFileSync(process.execPath, ['-e', script], { encoding: 'utf8' }));
  const missing = names.filter(name => !exported.includes(name));
  assert.deepEqual(missing, []);
});

// Nothing a host imports from ./helpers changes unannounced (rc.5 dropped NOTES_BLOCK without a
// CHANGELOG line). helpers-exports.json lists every runtime export, both ways: a removal fails, and
// so does a new export not yet listed (so its later removal would be caught too). To change the
// surface on purpose, declare it in the CHANGELOG and update the list in the same change.
test('dist/helpers.js exports exactly the names in helpers-exports.json', { skip: !built && 'dist/ not built' }, () => {
  const listed = JSON.parse(readFileSync(resolve(import.meta.dirname, 'helpers-exports.json'), 'utf8'));
  const script = `import(${JSON.stringify(pathToFileURL(entry).href)}).then(m => console.log(JSON.stringify(Object.keys(m))))`;
  const exported = new Set(JSON.parse(execFileSync(process.execPath, ['-e', script], { encoding: 'utf8' })));
  assert.deepEqual(listed.filter(name => !exported.has(name)), [], 'removed from ./helpers');
  assert.deepEqual([...exported].filter(name => !listed.includes(name)).sort(), [], 'new in ./helpers: add it to helpers-exports.json');
  assert.ok(exported.has('NOTES_BLOCK') && exported.has('isNotesBlock'));
});
