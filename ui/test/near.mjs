// Comparing computed numbers in the UI tests (#320): computed values can differ in their last digits
// (CI Linux planned 4.8999999999999995 where macOS planned 4.9), so a test compares them within a
// stated tolerance, never exactly or as text. Ids, names, kinds and counts still compare exactly.
import assert from 'node:assert/strict';

/** The default tolerance: 1e-9 absolute (mm, or whatever the number measures), or 1e-9 relative to the
 * larger magnitude, whichever is wider. The Rust suites state the same. */
export const NEAR = 1e-9;

/** Whether `a` and `b` are equal within `absolute`, or `relative` of the larger magnitude. */
export const near = (a, b, { absolute = NEAR, relative = NEAR } = {}) =>
  Math.abs(a - b) <= Math.max(absolute, relative * Math.max(Math.abs(a), Math.abs(b)));

/** Each difference between `actual` and `expected`, by path: objects by key, arrays by index,
 * numbers within the tolerance, everything else exactly. */
export function differences(actual, expected, tolerance = {}, path = '') {
  const here = path || '(the value)';
  if (typeof actual === 'number' && typeof expected === 'number') {
    return near(actual, expected, tolerance) || (Number.isNaN(actual) && Number.isNaN(expected)) ? [] : [`${here}: expected ${expected} actual ${actual}`];
  }
  if (Array.isArray(actual) && Array.isArray(expected)) {
    if (actual.length !== expected.length) return [`${here}: expected ${expected.length} elements, actual ${actual.length}`];
    return actual.flatMap((v, i) => differences(v, expected[i], tolerance, `${path}[${i}]`));
  }
  const object = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
  if (object(actual) && object(expected)) {
    const keys = [...new Set([...Object.keys(expected), ...Object.keys(actual)])];
    return keys.flatMap((k) => {
      const at = path ? `${path}.${k}` : k;
      if (!(k in actual)) return [`${at}: missing, expected ${JSON.stringify(expected[k])}`];
      if (!(k in expected)) return [`${at}: not expected, actual ${JSON.stringify(actual[k])}`];
      return differences(actual[k], expected[k], tolerance, at);
    });
  }
  return Object.is(actual, expected) || (actual === expected) ? [] : [`${here}: expected ${JSON.stringify(expected)} actual ${JSON.stringify(actual)}`];
}

/** Asserts `actual` matches `expected` structurally, numbers within `tolerance` ({ absolute, relative },
 * by default NEAR each), everything else exactly; a failure lists each difference by its path. */
export function assertNear(actual, expected, message = '', tolerance = {}) {
  const found = differences(actual, expected, tolerance);
  assert.ok(found.length === 0, `${message ? `${message}: ` : ''}not equal within tolerance:\n  ${found.join('\n  ')}`);
}
