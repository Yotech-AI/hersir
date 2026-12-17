// HT-26: the steps of runs, for the Projects tab beside the chat (components/chat/ChatProjects.tsx): what a run did so far
// (run_events, read once) and each step since, as it comes (the run-events notice). A step that came while Hersir watched
// has its time; those read from the run's log have none, as the log keeps no times. Kept while Hersir runs.
import { useEffect, useSyncExternalStore } from "react";
import { onRunEvent, runEvents } from "../api";
import { stepOf, type Step } from "./chatProjects";

/** At most this many steps per run. */
const KEEP = 300;

type Kept = { steps: Step[]; seqs: number[]; seq: number };
const runs = new Map<string, Kept>();
const asked = new Set<string>();
const subs = new Set<() => void>();
let version = 0;
let listening = false;

function changed() {
  version += 1;
  subs.forEach((f) => f());
}

function add(runId: string, seq: number, step: Step | null) {
  const was = runs.get(runId) ?? { steps: [], seqs: [], seq: -1 };
  if (seq <= was.seq) return;
  if (!step) { runs.set(runId, { ...was, seq }); return; }
  runs.set(runId, { steps: [...was.steps, step].slice(-KEEP), seqs: [...was.seqs, seq].slice(-KEEP), seq });
}

function listen() {
  if (listening) return;
  listening = true;
  onRunEvent(({ runId, seq, event }) => {
    // only runs someone looks at: the others are read from their log when asked
    if (!asked.has(runId)) return;
    add(runId, seq, stepOf(event, Date.now()));
    changed();
  }).catch(() => { listening = false; });
}

/** Reads the run's steps so far, once, and keeps its new ones as they come. */
export function watchRun(runId: string) {
  listen();
  if (asked.has(runId)) return;
  asked.add(runId);
  runEvents(runId).then((list) => {
    const was = runs.get(runId);
    const fresh: Kept = { steps: [], seqs: [], seq: -1 };
    for (const e of list) {
      const s = stepOf(e.event, null);
      if (s) { fresh.steps.push(s); fresh.seqs.push(e.seq); }
      fresh.seq = e.seq;
    }
    // the steps that came live while the log was read, and aren't in what was read, stay with their times
    const later = was ? was.seqs.map((q, i) => [q, i] as const).filter(([q]) => q > fresh.seq) : [];
    runs.set(runId, {
      steps: [...fresh.steps, ...later.map(([, i]) => was!.steps[i])].slice(-KEEP),
      seqs: [...fresh.seqs, ...later.map(([q]) => q)].slice(-KEEP),
      seq: Math.max(fresh.seq, was?.seq ?? -1),
    });
    changed();
  }, () => { asked.delete(runId); });
}

/** A run's steps so far (none while they are read). */
export const stepsOf = (runId: string | null | undefined): Step[] => (runId ? runs.get(runId)?.steps ?? NONE : NONE);
const NONE: Step[] = [];

const subscribe = (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; };
const snap = () => version;

/** Watches these runs and draws again when a step comes. Returns a number that changes then. */
export function useRunSteps(runIds: readonly string[]): number {
  const key = runIds.join(" ");
  useEffect(() => { for (const id of runIds) watchRun(id); }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  return useSyncExternalStore(subscribe, snap, snap);
}
