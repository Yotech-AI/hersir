// Reads that screens share (GA-190; research docs/research/performance.md F1, P2). A screen's data hook (useData) runs its
// fetch through runFetch: the commands the fetch calls are noted, so the hook learns which tables it shows (lib/tables.ts),
// and a read already on its way with the same arguments, asked by another hook, is shared: the sidebar and the page that
// both show the cards, the team or the projects ask the backend once. Only hooks share, never a call made elsewhere (a
// read right after a write wants that write's result), and a notice about a table drops what was on its way for it.
//
// GA-421: the last answer of each hook's read in READS is kept (at most KEPT_MAX, the least recently used dropped first),
// so a page that opens again shows at once (peekFetch, from useData), while its reads are asked again in the background.
// On another computer's workspace every read crosses Hersir Cloud's relay, so a page switch waited for all of them. A
// notice about one of a kept read's tables marks it old; the kept answers are only ever those of the workspace the window
// shows (forgetKept, from lib/hosts.ts), and nothing is kept while it switches.
import { READS } from "./tables";

/** The commands the hook's fetch that runs now has called; null outside one. */
let calls: string[] | null = null;
/** Hooks' reads on their way, by command and arguments. */
const flying = new Map<string, { answer: Promise<unknown>; tables: readonly string[] }>();

/** How many answers stay kept. */
export const KEPT_MAX = 50;
type Kept = { value: unknown; tables: readonly string[]; old: boolean };
/** The kept answers by command and arguments, the least recently used first (a Map keeps its insertion order). */
const kept = new Map<string, Kept>();
/** Counts forgetKept: an answer to a read asked before the last one isn't kept. */
let era = 0;
/** The workspace is switching: nothing is kept until it has switched. */
let paused = false;
/** Counts the notices; per table, the count at its last notice. */
let notices = 0;
const lastNotice = new Map<string, number>();

const keyOf = (command: string, args: unknown) => `${command}\n${JSON.stringify(args ?? null)}`;

/** Runs a data hook's fetch, and says which commands it called before it returned (its first reads). */
export function runFetch<T>(fetch: () => Promise<T>): { answer: Promise<T>; commands: string[] } {
  const outer = calls;
  const commands: string[] = [];
  calls = commands;
  try {
    return { answer: fetch(), commands };
  } catch (e) {
    return { answer: Promise.reject(e), commands };
  } finally {
    calls = outer;
  }
}

/** Every backend call goes through here (src/api.ts). In a hook's fetch, a read the table map knows joins the same read
 *  another hook already has on its way, else it starts one the next hook can join, and its answer is kept. In peekFetch,
 *  nothing is asked: a kept read answers at once, anything else never. */
export function shared<T>(command: string, args: unknown, call: () => Promise<T>): Promise<T> {
  if (peeking) return peekRead(command, args) as Promise<T>;
  if (!calls) return call();
  calls.push(command);
  const tables = READS[command];
  if (!tables) return call();
  const key = keyOf(command, args);
  const on = flying.get(key);
  if (on) return on.answer as Promise<T>;
  const answer = call();
  flying.set(key, { answer, tables });
  const from = era;
  const asked = notices;
  const done = () => { if (flying.get(key)?.answer === answer) flying.delete(key); };
  answer.then((value) => {
    done();
    if (from !== era || paused) return;
    // a notice about one of its tables after it was asked: it may have read before that write
    const old = tables.some((t) => (lastNotice.get(t) ?? 0) > asked);
    kept.delete(key);
    kept.set(key, { value, tables, old });
    for (const k of kept.keys()) { if (kept.size <= KEPT_MAX) break; kept.delete(k); }
  }, () => {
    done();
    // a read that failed shows nothing kept the next time
    if (from === era) kept.delete(key);
  });
  return answer;
}

/** A write changed `table`: a read of it that is on its way may have read before the write, so no hook joins it now, and
 *  a kept answer of it is old (it still shows at once, until the answer asked after the mount replaces it). */
export function forgetReads(table: string) {
  for (const [key, on] of flying) if (on.tables.includes(table)) flying.delete(key);
  lastNotice.set(table, ++notices);
  for (const k of kept.values()) if (k.tables.includes(table)) k.old = true;
}

/** How many notices have come so far. A read asked now reads after each of their writes. */
export const noticesSoFar = () => notices;

/** Whether a notice about `table` came after `seen` notices (noticesSoFar() at the time): a read asked then may have read
 *  before its write. */
export const noticedAfter = (table: string, seen: number) => (lastNotice.get(table) ?? 0) > seen;

/** The window shows another workspace (another host, this computer again, or a host back after being offline), or is
 *  switching to one: no answer of the workspace before is kept or shared from now on, also none that is on its way. While
 *  `switching`, nothing is kept. */
export function forgetKept(switching = false) {
  kept.clear();
  flying.clear();
  era++;
  paused = switching;
}

/** A kept answer and whether it is old, by command and arguments as the api sends them; undefined: none. Doesn't count as
 *  a use. */
export function keptAnswer(command: string, args?: unknown): { value: unknown; old: boolean } | undefined {
  const k = kept.get(keyOf(command, args));
  return k && { value: k.value, old: k.old };
}

/** How many answers are kept now. */
export const keptCount = () => kept.size;

// ---- peekFetch: a hook's answer from kept answers alone ----

let peeking = false;

/** A kept answer as a thenable whose `then` runs at once (while peekFetch runs), so a fetch that only chains `then` and
 *  `catch` on its reads gives its answer before it returns. Outside peekFetch (an `await`, Promise.all) it never
 *  answers, so nothing after it asks the backend. */
class Now<T> {
  constructor(readonly value: T) {}
  then(ok?: ((v: T) => unknown) | null): unknown {
    if (!peeking) return NEVER;
    if (!ok) return this;
    const v = ok(this.value);
    return v instanceof Now || isThenable(v) ? v : new Now(v);
  }
  catch(): this { return this; }
  finally(f?: (() => void) | null): unknown {
    if (!peeking) return NEVER;
    f?.();
    return this;
  }
}

const NEVER: Promise<never> = new Promise(() => {});
const isThenable = (v: unknown): v is PromiseLike<unknown> =>
  (typeof v === "object" || typeof v === "function") && v !== null && typeof (v as { then?: unknown }).then === "function";

function peekRead(command: string, args: unknown): unknown {
  if (!READS[command]) return NEVER;
  const key = keyOf(command, args);
  const k = kept.get(key);
  if (!k) return NEVER;
  // a use: it is the most recently used now
  kept.delete(key);
  kept.set(key, k);
  return new Now(k.value);
}

/** What a data hook's fetch would answer now from the kept answers alone, without asking the backend: `{ value }` when
 *  every read it makes is kept and it only chains `then` and `catch` on them; null otherwise (a read not kept, a command
 *  the map doesn't know, Promise.resolve, Promise.all, an `await`). */
export function peekFetch<T>(fetch: () => Promise<T>): { value: T } | null {
  if (kept.size === 0) return null;
  const outer = peeking;
  peeking = true;
  try {
    const r: unknown = fetch();
    if (r instanceof Now) return { value: r.value as T };
    // a promise answers later, or is refused (a host that can't be reached): the hook asks for itself
    if (r instanceof Promise) r.catch(() => {});
    return null;
  } catch {
    return null;
  } finally {
    peeking = outer;
  }
}
