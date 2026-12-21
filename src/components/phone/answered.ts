// HT-152 (W3): what was answered from Waiting for you on this phone, kept a little while across places. The list and the
// Places bar's count leave it out at once, before the computer's list is read again, and the list shows the line that says
// what was sent ("Sent to the Chief: Wait for QA.") for a few seconds. An answer that didn't take is back on the list once
// the wait is over (PENDING_MS), as a busy button gives up then.
import { useSyncExternalStore } from "react";
import { PENDING_MS } from "../../lib/usePending";

/** How long the line that says what was sent shows. */
export const NOTE_MS = 5_000;

type State = { note: string | null; gone: ReadonlySet<string> };

let state: State = { note: null, gone: new Set() };
const NONE: State = state;
const watchers = new Set<() => void>();
let noteTimer: ReturnType<typeof setTimeout> | null = null;

function put(next: State) {
  state = next;
  for (const w of [...watchers]) w();
}

/** `id` was answered here: it leaves the list and the count for PENDING_MS, and `note` shows for NOTE_MS. */
export function answered(id: string, note: string): void {
  put({ note, gone: new Set([...state.gone, id]) });
  if (noteTimer) clearTimeout(noteTimer);
  noteTimer = setTimeout(() => { noteTimer = null; put({ ...state, note: null }); }, NOTE_MS);
  setTimeout(() => {
    if (!state.gone.has(id)) return;
    const gone = new Set(state.gone);
    gone.delete(id);
    put({ ...state, gone });
  }, PENDING_MS);
}

/** The line that says what was sent, while it shows, and the ids answered here a moment ago. */
export function useAnswered(): State {
  return useSyncExternalStore(
    (w) => { watchers.add(w); return () => { watchers.delete(w); }; },
    () => state,
    () => NONE,
  );
}
