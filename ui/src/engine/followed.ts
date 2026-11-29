// The engine's re-keying of a general dimension's answer applied to answers a page holds (no engine logic here: the
// engine says what moved, and to what value). Kept apart so the worker can use it without the editing modules.
import type { IntentReview, PmiAnswers } from '../types/pmi.ts';

/** ``answers`` with the moves the engine's review made (``review.followed``): each general dimension's answer under the id
 * its row has now that its reference moved, with the value the engine gave it there. The same object when there are none. */
export function followedAnswers(answers: PmiAnswers, review: Pick<IntentReview, 'followed'> | null | undefined): PmiAnswers {
  const moves = (review?.followed ?? []).filter((f) => f.from in answers && !(f.to in answers));
  if (!moves.length) return answers;
  const out: Record<string, unknown> = { ...answers };
  for (const f of moves) { delete out[f.from]; out[f.to] = f.value; }
  return out;
}

