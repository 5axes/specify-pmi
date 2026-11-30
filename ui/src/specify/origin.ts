// The origin a STEP file states (an explicit coordinate system or origin point), or the frame of
// its own A | B | C datums, for the 3D view's origin triad. Pure, no three.js or DOM.

import type { PmiAnalysis } from '../types/pmi.ts';
import type { DrawnGraphic, DrawnPmi, DrawnPoint, PartOrigin } from './drawn.ts';

type Vec3 = [number, number, number];

const add = (a: DrawnPoint, b: DrawnPoint): Vec3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const sub = (a: DrawnPoint, b: DrawnPoint): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const scale = (a: DrawnPoint, s: number): Vec3 => [a[0] * s, a[1] * s, a[2] * s];
const dot = (a: DrawnPoint, b: DrawnPoint): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: DrawnPoint, b: DrawnPoint): Vec3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
const len = (a: DrawnPoint): number => Math.hypot(a[0], a[1], a[2]);
const unit = (a: DrawnPoint): Vec3 | null => {
  const n = len(a);
  return n > 1e-12 ? [a[0] / n, a[1] / n, a[2] / n] : null;
};

// Planner rows are `planner:dim:…`, or `planner:contract:dim:…` for a contract dimension.
const SPECIFY_ITEM_PREFIX = /^(datum:|planner:(?:contract:)?dim:|position:|thread:|flatness:|perpendicularity:|parallelism:|angularity:|cylindricity:|circularity:|runout:|total_runout:|profile:|concentricity:|symmetry:|straightness:|knurl:|surface:|extra\.)/;

function orthonormalBasis(rawZ: Vec3, rawX?: Vec3 | null): { xAxis: Vec3; yAxis: Vec3; zAxis: Vec3 } {
  const zAxis = unit(rawZ) ?? [0, 0, 1];
  let xCand = rawX ? sub(rawX, scale(zAxis, dot(rawX, zAxis))) : null;
  let xAxis = xCand ? unit(xCand) : null;
  if (!xAxis) {
    const fallback: Vec3 = Math.abs(zAxis[0]) < 0.9 ? [1, 0, 0] : [0, 1, 0];
    xCand = sub(fallback, scale(zAxis, dot(fallback, zAxis)));
    xAxis = unit(xCand) ?? [1, 0, 0];
  }
  const yAxis = unit(cross(zAxis, xAxis)) ?? [0, 1, 0];
  return { xAxis, yAxis, zAxis };
}

function intersectLinePlane(lineO: Vec3, lineD: Vec3, plP: Vec3, plN: Vec3): Vec3 | null {
  const denom = dot(lineD, plN);
  if (Math.abs(denom) < 0.1) return null;
  const t = dot(sub(plP, lineO), plN) / denom;
  return add(lineO, scale(lineD, t));
}

function resolveFileDatumFrame(
  analysis: PmiAnalysis,
  pmi: DrawnPmi | null,
): { position: Vec3; xAxis: Vec3; yAxis: Vec3; zAxis: Vec3 } | null {
  const faceById = new Map(analysis.faces.map((f) => [f.id, f]));
  const fileDatums = new Map<string, readonly number[]>();
  for (const e of analysis.existing ?? []) {
    if (e.kind !== 'datum' || !e.type || !e.faces?.length) continue;
    const letter = e.type.trim().toUpperCase();
    // Skip Specify-written datums so files without a native datum origin stay consistent across Save.
    if (analysis.resume) {
      const gs = pmi?.presentation.items[`datum:${letter}`] ?? [];
      if (gs.length > 0 && gs.every((g) => isSpecifyCreated(`datum:${letter}`, g, pmi?.links[`datum:${letter}`]?.written))) continue;
      if (gs.length === 0) continue;
    }
    if (!fileDatums.has(letter)) fileDatums.set(letter, e.faces);
  }
  const facesA = fileDatums.get('A');
  const facesB = fileDatums.get('B');
  const facesC = fileDatums.get('C');
  if (!facesA || !facesB || !facesC) return null;

  const planeOf = (fids: readonly number[]) => {
    const f = fids.map((id) => faceById.get(id)).find((x) => x?.kind === 'plane' && x.direction);
    if (!f?.direction) return null;
    const n = unit(f.direction);
    return n ? { point: [f.centroid[0], f.centroid[1], f.centroid[2]] as Vec3, normal: n } : null;
  };
  const cylOf = (fids: readonly number[]) => {
    const f = fids.map((id) => faceById.get(id)).find((x) => x?.kind === 'cylinder' && x.direction);
    if (!f?.direction) return null;
    const d = unit(f.direction);
    const o = f.origin ?? f.centroid;
    return d ? { origin: [o[0], o[1], o[2]] as Vec3, dir: d } : null;
  };

  const pA = planeOf(facesA);
  if (!pA) return null;
  const cB = cylOf(facesB);
  const cC = cylOf(facesC);
  const pB = planeOf(facesB);
  const pC = planeOf(facesC);

  if (cB && cC) {
    // Primary plane A + secondary cylinder B + tertiary cylinder C.
    const orig = intersectLinePlane(cB.origin, cB.dir, pA.point, pA.normal);
    const origC = intersectLinePlane(cC.origin, cC.dir, pA.point, pA.normal);
    if (!orig || !origC) return null;
    return { position: orig, ...orthonormalBasis(pA.normal, sub(origC, orig)) };
  }
  if (cB && pC) {
    const orig = intersectLinePlane(cB.origin, cB.dir, pA.point, pA.normal);
    if (!orig) return null;
    const yCand = sub(pC.normal, scale(pA.normal, dot(pC.normal, pA.normal)));
    const yAxis = unit(yCand);
    if (!yAxis) return null;
    const xAxis = unit(cross(yAxis, pA.normal)) ?? [1, 0, 0];
    return { position: orig, xAxis, yAxis, zAxis: pA.normal };
  }
  if (pB && pC) {
    // Three mutually non-coplanar datum planes A, B, C: Cramer's rule intersection.
    const [n1, n2, n3] = [pA.normal, pB.normal, pC.normal];
    const n2xn3 = cross(n2, n3);
    const det = dot(n1, n2xn3);
    if (Math.abs(det) < 0.1) return null;
    const num = add(
      scale(n2xn3, dot(n1, pA.point)),
      add(scale(cross(n3, n1), dot(n2, pB.point)), scale(cross(n1, n2), dot(n3, pC.point))),
    );
    const orig: Vec3 = [num[0] / det, num[1] / det, num[2] / det];
    return { position: orig, ...orthonormalBasis(n1, scale(n2, -1)) };
  }
  return null;
}

/**
 * Parses an explicit STEP coordinate system or isolated origin point from raw STEP bytes
 * (never a default B-rep placement). Pure, no WASM or DOM.
 */
export function findStepOrigin(bytes: Uint8Array | null): PartOrigin | null {
  if (!bytes || bytes.length === 0) return null;
  const text = new TextDecoder('latin1').decode(bytes);
  const dataIdx = text.indexOf('DATA;');
  const body = dataIdx >= 0 ? text.slice(dataIdx) : text;

  const points = new Map<string, { name: string; pt: Vec3 }>();
  const dirs = new Map<string, Vec3>();
  const axes3d = new Map<string, { name: string; ptRef: string; zRef?: string; xRef?: string }>();
  const curveSets = new Map<string, string[]>();
  const constructiveRefs: string[] = [];
  const wireframeRefs: string[] = [];

  const entRe = /(#\d+)\s*=\s*(CARTESIAN_POINT|DIRECTION|AXIS2_PLACEMENT_3D|GEOMETRIC_CURVE_SET|GEOMETRIC_SET|CONSTRUCTIVE_GEOMETRY_REPRESENTATION|GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION)\s*\(([^;]*)\);/g;
  let m: RegExpExecArray | null;
  while ((m = entRe.exec(body)) !== null) {
    const [, id, ty, args] = m as unknown as [string, string, string, string];
    if (ty === 'CARTESIAN_POINT') {
      const pm = /^'([^']*)'\s*,\s*\(\s*([^,]+),\s*([^,]+),\s*([^)]+)\)/.exec(args.trim());
      if (pm) {
        const x = Number(pm[2]), y = Number(pm[3]), z = Number(pm[4]);
        if (Number.isFinite(x) && Number.isFinite(y) && Number.isFinite(z)) {
          points.set(id, { name: pm[1]!, pt: [x, y, z] });
        }
      }
    } else if (ty === 'DIRECTION') {
      const dm = /\(\s*([^,]+),\s*([^,]+),\s*([^)]+)\)/.exec(args);
      if (dm) {
        const u = unit([Number(dm[1]), Number(dm[2]), Number(dm[3])]);
        if (u) dirs.set(id, u);
      }
    } else if (ty === 'AXIS2_PLACEMENT_3D') {
      const nm = /^'([^']*)'/.exec(args.trim());
      const refs = args.match(/#\d+/g) ?? [];
      if (refs[0]) {
        axes3d.set(id, {
          name: nm?.[1] ?? '',
          ptRef: refs[0],
          ...(refs[1] ? { zRef: refs[1] } : {}),
          ...(refs[2] ? { xRef: refs[2] } : {}),
        });
      }
    } else if (ty === 'GEOMETRIC_CURVE_SET' || ty === 'GEOMETRIC_SET') {
      curveSets.set(id, args.match(/#\d+/g) ?? []);
    } else if (ty === 'CONSTRUCTIVE_GEOMETRY_REPRESENTATION') {
      constructiveRefs.push(...(args.match(/#\d+/g) ?? []));
    } else if (ty === 'GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION') {
      wireframeRefs.push(...(args.match(/#\d+/g) ?? []));
    }
  }

  const resolveAxis = (ref: string): PartOrigin | null => {
    const ax = axes3d.get(ref);
    if (!ax) return null;
    const p = points.get(ax.ptRef);
    if (!p) return null;
    const rawZ = (ax.zRef ? dirs.get(ax.zRef) : null) ?? [0, 0, 1];
    const rawX = ax.xRef ? dirs.get(ax.xRef) : null;
    return { position: p.pt, ...orthonormalBasis(rawZ, rawX), source: 'step-csys' };
  };

  const expandRefs = (refs: string[]) => refs.flatMap((r) => [r, ...(curveSets.get(r) ?? [])]);
  for (const ref of expandRefs([...constructiveRefs, ...wireframeRefs])) {
    const resolved = resolveAxis(ref);
    if (resolved) return resolved;
  }
  for (const [id, ax] of axes3d) {
    if (/^(origin|csys|coord|datum\s*csys|wcs|mcs)/i.test(ax.name.trim())) {
      const resolved = resolveAxis(id);
      if (resolved) return resolved;
    }
  }
  for (const ref of expandRefs([...wireframeRefs, ...constructiveRefs])) {
    const p = points.get(ref);
    if (!p) continue;
    return {
      position: p.pt,
      xAxis: [1, 0, 0],
      yAxis: [0, 1, 0],
      zAxis: [0, 0, 1],
      source: 'step-point',
    };
  }
  return null;
}

/**
 * Resolves the effective stated origin by combining any explicit STEP origin (from the worker or
 * scene) with the file-native 3-datum reference frame (`A | B | C` in `analysis.existing`,
 * excluding Specify-created datums).
 */
export function resolveStatedOrigin(
  stepOrigin: PartOrigin | null,
  analysis: PmiAnalysis,
  pmi: DrawnPmi | null,
): PartOrigin | null {
  if (stepOrigin?.source === 'step-csys') return stepOrigin;
  const datumFrame = resolveFileDatumFrame(analysis, pmi);
  if (stepOrigin?.source === 'step-point') {
    return {
      position: stepOrigin.position,
      xAxis: datumFrame?.xAxis ?? stepOrigin.xAxis,
      yAxis: datumFrame?.yAxis ?? stepOrigin.yAxis,
      zAxis: datumFrame?.zAxis ?? stepOrigin.zAxis,
      source: 'step-point',
    };
  }
  if (stepOrigin) return stepOrigin;
  return datumFrame ? { ...datumFrame, source: 'datum-frame' } : null;
}

/**
 * Finds an explicit coordinate-system or datum origin stated by a STEP file (never a default
 * B-rep placement):
 * 1. Explicit STEP coordinate system (`CONSTRUCTIVE_GEOMETRY_REPRESENTATION` or wireframe
 *    `AXIS2_PLACEMENT_3D`, or a named origin/CSYS `AXIS2_PLACEMENT_3D`).
 * 2. Explicit STEP isolated origin point (`GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION`
 *    -> `GEOMETRIC_CURVE_SET` / `GEOMETRIC_SET` -> `CARTESIAN_POINT`).
 * 3. File-native 3-datum reference frame (`A | B | C` in `analysis.existing`, excluding
 *    Specify-created datums).
 */
export function findStatedOrigin(
  bytes: Uint8Array | null,
  analysis: PmiAnalysis,
  pmi: DrawnPmi | null,
): PartOrigin | null {
  return resolveStatedOrigin(findStepOrigin(bytes), analysis, pmi);
}

/**
 * Whether a graphic was created by Specify (live `source: 'generated'` before Save, or written
 * into the STEP by Specify after Save), rather than originating from an external CAD system's
 * graphical PMI.
 */
export function isSpecifyCreated(item: string, graphic: DrawnGraphic, written = false): boolean {
  // The file's own marker says Specify wrote it.
  if (written || graphic.source === 'generated') return true;
  if (graphic.triangles.length === 0 && SPECIFY_ITEM_PREFIX.test(item)) return true;
  return false;
}
