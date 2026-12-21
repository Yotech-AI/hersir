// HT-150: a new session with the computer the window shows (lib/hosts.ts: its epoch, a host chosen or the shown host
// reachable again). The web app's chat isn't drawn again then, so it keeps its list, its place and its draft; instead its
// reads ask the computer again (lib/useData.ts): what they read before may be old, or was refused while the computer
// couldn't be asked (it connected, slept, or the phone was offline).

type Heard = () => void;
const heard = new Set<Heard>();

/** Calls `fn` at each new session with the shown computer; returns how to stop. */
export function onNewSession(fn: Heard): () => void {
  heard.add(fn);
  return () => { heard.delete(fn); };
}

/** lib/hosts.ts, once the store has its new epoch. */
export function newSession(): void {
  for (const f of [...heard]) f();
}
