// A fake DOM, enough for the 3D view's layers to run under node, and the view's runtime bundled for it.
import { build } from 'esbuild';

export function fakeDom() {
  const makeStyle = () => {
    const map = new Map();
    return new Proxy({}, {
      set(_t, prop, val) { map.set(String(prop), String(val)); return true; },
      get(_t, prop) {
        if (prop === 'setProperty') return (k, v) => map.set(String(k), String(v));
        if (prop === 'getPropertyValue') return (k) => map.get(String(k)) ?? '';
        return map.get(String(prop)) ?? '';
      },
    });
  };
  const doc = { defaultView: { Element: Object }, createElement: null };
  const makeEl = (tag) => {
    const classes = new Set();
    const el = {
      tagName: tag.toUpperCase(),
      ownerDocument: doc,
      get className() { return [...classes].join(' '); },
      set className(v) {
        classes.clear();
        for (const c of String(v).split(/\s+/).filter(Boolean)) classes.add(c);
      },
      classList: {
        add: (...cs) => cs.forEach((c) => classes.add(c)),
        remove: (...cs) => cs.forEach((c) => classes.delete(c)),
        toggle: (c, force) => (force === undefined ? (classes.has(c) ? classes.delete(c) : classes.add(c)) : (force ? classes.add(c) : classes.delete(c))),
        contains: (c) => classes.has(c),
      },
      textContent: '',
      title: '',
      dataset: {},
      style: makeStyle(),
      children: [],
      parentElement: null,
      get parentNode() { return el.parentElement; },
      get firstElementChild() { return el.children[0] ?? null; },
      append(...nodes) {
        for (const n of nodes) {
          if (typeof n === 'string') el.textContent += n;
          else if (n && typeof n === 'object') { n.parentElement = el; el.children.push(n); }
        }
      },
      prepend(...nodes) {
        for (const n of [...nodes].reverse()) {
          if (n && typeof n === 'object') { n.parentElement = el; el.children.unshift(n); }
        }
      },
      appendChild(n) { el.append(n); return n; },
      removeChild(n) { n?.remove?.(); return n; },
      remove() {
        if (!el.parentElement) return;
        const idx = el.parentElement.children.indexOf(el);
        if (idx >= 0) el.parentElement.children.splice(idx, 1);
        el.parentElement = null;
      },
      addEventListener() {},
      setAttribute() {},
      getBoundingClientRect: () => ({ left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0 }),
    };
    return el;
  };
  doc.createElement = makeEl;
  return doc;
}

let runtimePromise;
export function bundleSpecifyRuntime() {
  runtimePromise ??= (async () => {
    const built = await build({
      stdin: {
        contents: `
          export * as THREE from 'three';
          export { createAnnotations } from './src/specify/annotations.ts';
          export { createDrawnLayer, STANDARD_INK, STANDARD_GAP_INK, STANDARD_UNSAVED_INK, STANDARD_LIT_INK } from './src/specify/drawn-layer.ts';
          export { toLabels } from './src/specify/labels.ts';
        `,
        resolveDir: process.cwd(),
        loader: 'ts',
      },
      bundle: true,
      write: false,
      format: 'esm',
      platform: 'browser',
    });
    return import(`data:text/javascript;base64,${Buffer.from(built.outputFiles[0].text).toString('base64')}`);
  })();
  return runtimePromise;
}
