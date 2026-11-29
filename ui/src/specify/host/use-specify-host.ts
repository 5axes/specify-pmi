import { useEffect, useMemo, useState, useSyncExternalStore } from 'react';
import type { IntentReview, PmiAnswers } from '../../types/pmi.ts';
import { followedAnswers, statedRows, type StatedRows } from '../edits/adapter.ts';
import type { EditOutcome } from '../../engine/save.ts';
import type { PendingEdits } from '../edits/pending.ts';
import type { EditList, SaveEdits } from '../edits/types.ts';
import type { HostRead } from './compose.ts';
import type { DrawnPmi } from '../drawn.ts';
import type { SceneSemanticLabel } from '../one-view.ts';
import { NO_SEMANTIC, type DrawnScene } from './scene.ts';
import { SpecifyHost, type HeldEdits, type ReviewPropsFromHost, type SavedElsewhere, type SpecifyHostOptions, type SpecifyHostState } from './specify-host.ts';

export interface UseSpecifyHost {
  /** Spread into SpecifyReview; null until the file's table is read (and while another file is being read). */
  reviewProps: ReviewPropsFromHost | null;
  /** The current file's stated rows (with the general dimensions when ``generalDimensions``), for ``forEngine(answers, stated, { keep })``: null until the table is read. */
  stated: StatedRows | null;
  /** ``SpecifyReview``'s ``externalAnswers``: the file's stated values with the host's answers over them (as the local app
   * shows them), null until the file's feature table has been read. A general dimension's answer the review moved to its
   * row's new id (its reference moved) is under that id (``followedAnswers``). */
  externalAnswers: PmiAnswers | null;
  /** The engine's whole review of the file under those answers (``SpecifyHost.review``: questions and open as the screens
   * show them, the intent with its general dimensions, numbers and anchors, problems), to pass straight to
   * ``SpecifyReview``'s ``externalReview``: null until the table has been read and the review made, and again while
   * another file is read. With ``acceptDefaults`` it is the review of what Save writes (Specify's defaults accepted). */
  externalReview: IntentReview | null;
  /** The table is read and the review made: ``reviewProps``, ``externalAnswers`` and ``externalReview`` are all set. */
  ready: boolean;
  /** With ``scene``: the 3D view's PMI, as the local app draws it (SpecifyReview's ``drawn``, also in ``reviewProps``): the engine's
   * exact scene of the host's answers and the part's held edits, Specify's defaults for the questions left open drawn as
   * "Suggested by Specify", and what the file states drawn from the file (a held change to it is marked unsaved by the review).
   * Rebuilt when the answers or the held edits change; the last one stays while the next is built. null until the review is
   * made, and without ``scene``. */
  drawn: DrawnPmi | null;
  /** With ``scene``: the scene's semantic labels (SpecifyReview's ``sceneSemantic``, also in ``reviewProps``). */
  sceneSemantic: ReadonlyMap<string, SceneSemanticLabel>;
  /** Composes answers, removals and call-outs into one edit list, sends it, and reads the saved file again. null: nothing to save. */
  save(): Promise<EditOutcome | SavedElsewhere | null>;
  saving: boolean;
  /** What the last written save reported. */
  lastReport: SpecifyHostState['lastReport'];
  /** The last save's refusal, naming each entry. */
  refused: SpecifyHostState['refused'];
  loading: boolean;
  /** The engine's message when reading the table or making the review was refused (``ready`` stays false). */
  error: string | null;
  /** Reads the file's table again. */
  refresh(): Promise<void>;
  /** The edit list Save would send now for the part shown. */
  compose(): Promise<EditList | null>;
  /** What Save would send now for every part, nothing sent (``SpecifyHost.composeAll``). */
  composeAll(): Promise<SaveEdits | null>;
  /** Every part's held edits, the agent's drafts laid under them. */
  pending: ReadonlyMap<number, PendingEdits>;
  /** The part shown's. */
  partPending: PendingEdits;
  /** The part shown's held edits replaced (what the bins and Call Out do). */
  setPending(next: PendingEdits): void;
  /** An answer of the review changed (see SpecifyHost.answered). */
  answered: SpecifyHost['answered'];
  /** The person's held edits as plain data, to keep across a reload (see SpecifyHostOptions.held). */
  heldEdits(): HeldEdits;
  /** Drops every held edit. */
  discard(): void;
}

/** The host side of SpecifyReview in one hook: see SpecifyHostOptions. Props the host owns (engine, session, drawn view, slots) stay its own. */
export function useSpecifyHost(options: SpecifyHostOptions): UseSpecifyHost {
  const [host] = useState(() => new SpecifyHost(options));
  host.options = options;
  const { file } = options;
  useEffect(() => { void host.setFile(file); }, [host, file.bytes, file.name, file.sourceId, file.part]);
  const state = useSyncExternalStore(host.subscribe, host.getSnapshot, host.getSnapshot);
  const read = host.currentRead();
  const [reviewed, setReviewed] = useState<{ read: HostRead; review: IntentReview } | null>(null);
  const [scene, setScene] = useState<(DrawnScene & { read: HostRead }) | null>(null);
  const drawnHere = options.scene && scene?.read === read ? scene : null;
  // The call-outs' numbers are the drawn scene's: the hook's own, unless the host gives one.
  if (options.scene && options.drawn === undefined) host.options = { ...options, drawn: drawnHere?.drawn ?? null };
  const built = useMemo(() => host.reviewProps(),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [host, state, options.file, options.read, options.drafts, options.answers, options.drawn, drawnHere]);
  const reviewProps = useMemo(() => built && options.scene ? { ...built, drawn: drawnHere?.drawn ?? null, sceneSemantic: drawnHere?.semantic ?? NO_SEMANTIC } : built,
    [built, options.scene, drawnHere]);
  const pending = host.allPending();
  const generalDimensions = Boolean(options.generalDimensions);
  const stated = useMemo(() => !read ? null : generalDimensions ? statedRows(read.table, read.bare, read.analysis, { generalDimensions }) : read.stated, [read, generalDimensions]);
  const answersKey = JSON.stringify(options.answers);
  useEffect(() => {
    if (!read || !options.client) return;
    let current = true;
    void host.review(read, stated!).then((review) => { if (current && review) setReviewed({ read, review }); });
    return () => { current = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [read, stated, options.client, options.acceptDefaults, answersKey]);
  const externalReview = read && reviewed?.read === read ? reviewed.review : null;
  // An answer the review moved to its row's new id (a datum moved) reads as answered there.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const externalAnswers = useMemo(() => stated ? followedAnswers({ ...stated.values, ...options.answers }, externalReview) : null, [stated, answersKey, externalReview]);
  // The 3D view's scene, rebuilt when its state (the answers, the held edits, the review's open questions) changes.
  const partPending = host.pendingEdits();
  const sceneKey = useMemo(() => options.scene && read && externalReview ? JSON.stringify(host.sceneState(read, externalReview)) : null,
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [options.scene, read, externalReview, answersKey, partPending]);
  useEffect(() => {
    if (!sceneKey || !read || !externalReview || !options.client) return;
    let current = true;
    void host.drawnScene(read, externalReview).then((built) => { if (current) setScene({ read, ...built }); }, () => {});
    return () => { current = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sceneKey, options.client]);
  return {
    stated, externalAnswers, externalReview, ready: externalAnswers !== null && externalReview !== null,
    drawn: drawnHere?.drawn ?? null, sceneSemantic: drawnHere?.semantic ?? NO_SEMANTIC,
    reviewProps, saving: state.saving, lastReport: state.lastReport, refused: state.refused, loading: state.loading, error: state.error,
    save: () => host.save(), refresh: () => host.refresh(), compose: () => host.compose(), composeAll: () => host.composeAll(),
    pending, partPending, setPending: (next) => host.setPending(next),
    answered: (...args) => host.answered(...args), heldEdits: () => host.heldEdits(), discard: () => host.discard(),
  };
}
