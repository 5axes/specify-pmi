// What a click means, in pmi-assist face indices. Pure, no three.js or DOM.
// Ported from pmi-assist-viewer (picker/selection.js).
//
// The picker only proposes. pmi-assist decides whether faces make a valid
// answer (a datum must be coplanar faces or one hole) and says why not; these
// modes just save clicking every half of a split bore by hand.
import type { PmiAnalysis, PmiBinding, PmiFace, PmiFeature } from '../types/pmi';

export const MODES = ['face', 'feature', 'coplanar'] as const;
export type PickMode = (typeof MODES)[number];

export interface AnalysisIndex {
  readonly faces: ReadonlyMap<number, PmiFace>;
  readonly featuresOf: ReadonlyMap<number, readonly PmiFeature[]>;
  /** Each flat face's coplanar group (quiddity's datum candidates), ascending. */
  readonly coplanar: ReadonlyMap<number, readonly number[]>;
}

/** The face owning ``triangle``, given each face's [start, count] triangle range. */
export function faceOfTriangle(
  ranges: readonly (readonly [number, number])[],
  triangle: number,
): number | null {
  let lo = 0;
  let hi = ranges.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const range = ranges[mid];
    if (!range) return null;
    const [start, count] = range;
    if (triangle < start) hi = mid - 1;
    else if (triangle >= start + count) lo = mid + 1;
    else return mid;
  }
  return null;
}

/** Faces by id, and the features each face belongs to, smallest first. */
export function indexAnalysis(analysis: PmiAnalysis): AnalysisIndex {
  const faces = new Map(analysis.faces.map((f) => [f.id, f]));
  const featuresOf = new Map<number, PmiFeature[]>();
  for (const feature of analysis.features) {
    for (const id of feature.faces) {
      const list = featuresOf.get(id) ?? [];
      list.push(feature);
      featuresOf.set(id, list);
    }
  }
  for (const list of featuresOf.values()) list.sort((a, b) => a.faces.length - b.faces.length);
  const coplanar = new Map<number, readonly number[]>();
  for (const plane of analysis.datum_candidates?.planes ?? []) {
    const group = [...plane.faces].sort((a, b) => a - b);
    for (const id of group) coplanar.set(id, group);
  }
  return { faces, featuresOf, coplanar };
}

/** The faces a click on ``face`` selects in ``mode``. */
export function expand(index: AnalysisIndex, face: number, mode: PickMode): number[] {
  if (mode === 'feature') return featureFaces(index, face);
  if (mode === 'coplanar') return coplanarFaces(index, face);
  return [face];
}

// The smallest recognised feature on the face. A hole gives its bore -- the
// bore faces quiddity reports, not its chamfer or drill point -- because that
// is what a datum or a size refers to.
function featureFaces(index: AnalysisIndex, face: number): number[] {
  const feature = (index.featuresOf.get(face) ?? []).find((f) => f.family !== 'hole_patterns');
  if (!feature) return [face];
  const bores = feature.family === 'holes' ? feature.record['bore_faces'] : undefined;
  const faces = Array.isArray(bores) && bores.length ? (bores as number[]) : feature.faces;
  return [...faces].sort((a, b) => a - b);
}

// Every flat face of the body facing the same way at the same level: a datum
// made of two flanges is clicked once. The groups are quiddity's coplanar
// groups (the analysis's datum candidates); a face in none is alone.
function coplanarFaces(index: AnalysisIndex, face: number): number[] {
  return [...(index.coplanar.get(face) ?? [face])];
}

/**
 * The selection after clicking ``faces``. A click on something wholly
 * selected removes it; anything else adds it, or with ``replace`` stands alone.
 */
export function toggle(
  selection: ReadonlySet<number>,
  faces: readonly number[],
  replace = false,
): Set<number> {
  if (faces.every((id) => selection.has(id))) {
    const next = new Set(selection);
    for (const id of faces) next.delete(id);
    return next;
  }
  return new Set(replace ? faces : [...selection, ...faces]);
}

/** Whether a mesh was made from the file an analysis describes, numbered the same way. */
export function sameBinding(a: PmiBinding, b: PmiBinding): boolean {
  return a.source_sha256 === b.source_sha256 && a.face_count === b.face_count
    && a.loader_version === b.loader_version;
}

