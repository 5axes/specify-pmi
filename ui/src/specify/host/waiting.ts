// What a save left unwritten, read from the write report: an answer waiting on another, and each line of ``not_written``.
/** An answer the save did not write because it waits on another answer: it stays open (and pending). */
export interface WaitingAnswer { part: number; id: string; waits_for: string[]; message: string }

/** A line of a save's ``not_written``: what the writer did not write and why, in the report's own words. ``question`` is
 * the question it names (an ``answer <id> (…): …; remains open`` line), when it names one. */
export interface NotWritten { part: number; message: string; question?: string }

/** Each part's report: ``report`` for one part, or each of ``report.parts[].report`` for several. */
function eachReport(report: unknown, part: number, read: (r: unknown, at: number) => void): void {
  const parts = (report as { parts?: unknown } | null)?.parts;
  if (Array.isArray(parts)) {
    for (const p of parts as { part?: unknown; report?: unknown }[]) read(p.report, typeof p.part === 'number' ? p.part : part);
  } else read(report, part);
}

/** The answers a save's report says are waiting: ``report.waiting`` for one part, or each of
 * ``report.parts[].report.waiting`` for several. */
export function waitingOf(report: unknown, part: number): WaitingAnswer[] {
  const found: WaitingAnswer[] = [];
  eachReport(report, part, (r, at) => {
    const list = (r as { waiting?: unknown } | null)?.waiting;
    if (!Array.isArray(list)) return;
    for (const w of list as { id?: unknown; waits_for?: unknown; message?: unknown }[]) {
      if (typeof w.id === 'string') found.push({ part: at, id: w.id, waits_for: Array.isArray(w.waits_for) ? w.waits_for.filter((x): x is string => typeof x === 'string') : [], message: typeof w.message === 'string' ? w.message : `${w.id}: waits for another answer` });
    }
  });
  return found;
}

/** The lines a save's report lists as not written: ``report.not_written`` for one part, or each of
 * ``report.parts[].report.not_written`` for several. */
export function notWrittenOf(report: unknown, part: number): NotWritten[] {
  const found: NotWritten[] = [];
  eachReport(report, part, (r, at) => {
    const list = (r as { not_written?: unknown } | null)?.not_written;
    if (!Array.isArray(list)) return;
    for (const message of list) {
      if (typeof message !== 'string') continue;
      // A line of a several-part write starts with the part's name ("bracket: answer …").
      const question = /(?:^|: )answer (\S+) \(/.exec(message)?.[1];
      found.push(question ? { part: at, message, question } : { part: at, message });
    }
  });
  return found;
}

/** The row of the review a not-written line belongs to, or null for a line of the part as a whole: the question it names
 * (``extra.*`` the added requirements, ``datum.*`` the datums); else the feature it names ("… on turned_steps:2 …");
 * else the first feature whose questions are on every face it names ("… faces [2, 5] …"). */
export function notWrittenRow(
  line: Pick<NotWritten, 'message' | 'question'>,
  groups: readonly { key: string; questions: readonly { id: string; faces?: readonly number[] }[] }[],
): string | null {
  const { message, question } = line;
  if (question) {
    if (question.startsWith('extra.')) return 'added';
    if (question.startsWith('datum.')) return 'datums';
    return groups.find((g) => g.questions.some((q) => q.id === question))?.key ?? null;
  }
  const features = groups.filter((g) => !['part', 'bom', 'datums'].includes(g.key));
  const named = features.find((g) => new RegExp(`(?<![\\w:.])${g.key.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?![\\w:])`).test(message));
  if (named) return named.key;
  const faces = /faces \[([\d, ]+)\]/.exec(message)?.[1].split(',').map(Number);
  if (!faces?.length) return null;
  return features.find((g) => faces.every((f) => g.questions.some((q) => q.faces?.includes(f))))?.key ?? null;
}
