// The 3D view's PMI as the review draws it, shared by the local app and the useSpecifyHost hook so there is one copy:
// the engine's exact scene for the person's answers and held edits, with Specify's un-asked defaults drawn as
// "Suggested by Specify", read for the review and laid out on its annotation planes. No React here.
import type { WorkerClient } from '../../engine/rpc.ts';
import type { EngineFile } from '../../engine/save.ts';
import type { PmiAnalysis, PmiAnswers, PmiMesh, PmiQuestion } from '../../types/pmi.ts';
import type { DrawnPmi } from '../drawn.ts';
import { normalizeDraftingPmi } from '../drafting-layout.ts';
import { asEngineTakes, isDimensionQuestion } from '../edits/adapter.ts';
import type { PendingEdits } from '../edits/pending.ts';
import { readSceneSemanticLabels, reviewDrawnFromScene, type SceneSemanticLabel } from '../one-view.ts';

/** The review state the engine's `pmiScene` takes (`exact`: as given). */
export interface SceneState { answers: PmiAnswers; auto: string[]; suggested: string[] }

/** The PMI as drawn, and the scene's semantic labels (SpecifyReview's ``drawn`` and ``sceneSemantic``). */
export interface DrawnScene { drawn: DrawnPmi | null; semantic: ReadonlyMap<string, SceneSemanticLabel> }

export const NO_SEMANTIC: ReadonlyMap<string, SceneSemanticLabel> = new Map();

/** Builds the exact scene review state passed to `engine.pmiScene`, keeping un-asked general
 * length/location defaults out of stacking so before-Save and after-Save layouts match. The
 * defaults shown are suggestions Save does not write (`suggested`): the engine numbers none of
 * them, so every number shown is the one Save writes. ``answers``: the engine's (``forEngine``);
 * ``questions``: the review's, as the screens show them; ``pending``: the part's held edits, a change of a
 * stated row among them: the engine draws its new value in place of the file's, as planned (``gap``). */
export function sceneStateFor(
  answers: PmiAnswers,
  questions: readonly PmiQuestion[],
  statedIds: ReadonlySet<string>,
  readOnly: boolean,
  pending?: PendingEdits,
): SceneState {
  if (readOnly) return { answers, auto: [], suggested: [] };
  const given: Record<string, unknown> = { ...answers };
  if (pending) {
    for (const edit of pending.values()) {
      // A change of a stated row is drawn as Save writes it, its new requirement unsaved (the engine's `gap`); the rest of a stated
      // row's edits (a removal) are the review's to show.
      if (statedIds.has(edit.id)) {
        if (edit.kind === 'change') given[edit.id] = edit.value;
        continue;
      }
      if (edit.kind === 'fill') given[edit.id] = edit.value;
      else if (edit.kind === 'none') given[edit.id] = 'none';
      else if (edit.kind === 'clear') delete given[edit.id];
    }
  }
  const sceneAnswers: Record<string, unknown> = { ...given };
  const auto: string[] = [];
  for (const q of questions) {
    if (isDimensionQuestion(q.id) || statedIds.has(q.id) || q.id in given) continue;
    if (q.default === null || q.default === undefined || q.default === '') continue;
    if (Array.isArray(q.default) && q.default.length === 0) continue;
    sceneAnswers[q.id] = q.default;
    auto.push(q.id);
  }
  return { answers: asEngineTakes(sceneAnswers), auto, suggested: auto };
}

/** The engine's exact scene of ``file`` for ``state``, read for the review and laid out on its annotation planes
 * (``drawn`` null when the scene cannot be read). The engine refusing the state rejects. */
export async function drawnScene(client: Pick<WorkerClient, 'request'>, file: EngineFile, state: SceneState, analysis: PmiAnalysis, mesh: PmiMesh): Promise<DrawnScene> {
  const raw = await client.request('scene', { ...file, state, exact: true });
  const read = reviewDrawnFromScene(raw, analysis);
  const semantic = readSceneSemanticLabels(raw);
  return { drawn: read.ok ? normalizeDraftingPmi(read.value, raw, analysis, mesh, semantic) : null, semantic };
}
