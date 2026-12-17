// HT-85: what is typed in a chat's text box, and the files added there, wait in it until they are sent: also when you go
// to another page and after a restart. One draft per box (`key`): the Chief chat's box uses its thread's id (a chat that
// doesn't exist yet `new:<workspace id>`), HT-71 a Coordinator's its thread's id, HT-78 the board's `board`. Kept in
// memory and on this computer in localStorage (hersir.chat.drafts, one entry per key). A draft keeps the paths it had: a
// picked file where it is, a pasted image in <data dir>/pasted/, a `remote:` path on another computer's workspace.
// localStorage is read inside try/catch: the tests run in Node.

export const DRAFTS_KEY = "hersir.chat.drafts";

/** A box's draft: its text, the files added (paths), which of those were pasted from the clipboard, and when it was saved. */
export type Draft = { text: string; files: string[]; pasted: string[]; at: number };

/** The drafts saved since the page started (null: the ones kept in localStorage aren't read yet). */
let memory: Map<string, Draft> | null = null;
/** The keys saved or cleared since the page started: their draft in memory is this run's own. */
const ours = new Set<string>();

const strings = (v: unknown): v is string[] => Array.isArray(v) && v.every((s) => typeof s === "string");

/** A draft as kept; anything else (a broken value) is none. */
function draftOf(v: unknown): Draft | null {
  if (!v || typeof v !== "object") return null;
  const d = v as Partial<Draft>;
  if (typeof d.text !== "string" || !strings(d.files)) return null;
  const files = [...new Set(d.files)];
  const pasted = strings(d.pasted) ? d.pasted.filter((p) => files.includes(p)) : [];
  if (!d.text && files.length === 0) return null;
  return { text: d.text, files, pasted, at: typeof d.at === "number" ? d.at : 0 };
}

/** The drafts in what localStorage keeps; nothing kept, or something unreadable, is none. */
export function draftsOf(kept: string | null): Map<string, Draft> {
  const out = new Map<string, Draft>();
  try {
    const all: unknown = JSON.parse(kept ?? "{}");
    if (!all || typeof all !== "object" || Array.isArray(all)) return out;
    for (const [k, v] of Object.entries(all as Record<string, unknown>)) {
      const d = draftOf(v);
      if (d) out.set(k, d);
    }
  } catch { /* unreadable: none */ }
  return out;
}

function read(): string | null { try { return localStorage.getItem(DRAFTS_KEY); } catch { return null; } }

function all(): Map<string, Draft> {
  if (!memory) memory = draftsOf(read());
  return memory;
}

function write() {
  const m = all();
  try {
    if (m.size === 0) localStorage.removeItem(DRAFTS_KEY);
    else localStorage.setItem(DRAFTS_KEY, JSON.stringify(Object.fromEntries(m)));
  } catch { /* private mode, or full: memory still has it */ }
}

/** The draft of the box `key`, if it has one. */
export function readDraft(key: string): Draft | null {
  const d = all().get(key);
  return d ? { ...d, files: [...d.files], pasted: [...d.pasted] } : null;
}

/** Keeps what the box `key` holds. No text and no files: its draft goes. `pasted` keeps only the paths in `files`. */
export function saveDraft(key: string, d: { text: string; files: string[]; pasted: string[] }): void {
  ours.add(key);
  const files = [...new Set(d.files)];
  if (!d.text && files.length === 0) {
    if (all().delete(key)) write();
    return;
  }
  all().set(key, { text: d.text, files, pasted: [...new Set(d.pasted)].filter((p) => files.includes(p)), at: Date.now() });
  write();
}

/** The boxes drawn now, by key: told when their draft is cleared. */
const cleared = new Map<string, Set<() => void>>();

/** The box `key` was sent (or emptied): its draft goes, and a box drawn for `key` empties too. That box may not be the one
 *  the message was sent from: a send still on its way when you went to another page ends after the box went, and may end
 *  after it was drawn again. */
export function clearDraft(key: string): void {
  ours.add(key);
  if (all().delete(key)) write();
  for (const f of [...(cleared.get(key) ?? [])]) f();
}

/** Calls `f` when the draft of `key` is cleared; gives what stops that. */
export function onDraftCleared(key: string, f: () => void): () => void {
  let fs = cleared.get(key);
  if (!fs) cleared.set(key, (fs = new Set()));
  fs.add(f);
  return () => {
    fs.delete(f);
    if (fs.size === 0 && cleared.get(key) === fs) cleared.delete(key);
  };
}

/** Whether the draft of `key` was saved since the page started. Not (it was kept from before a restart): its files are
 *  checked again before they come back, as one may have gone meanwhile. */
export function savedThisRun(key: string): boolean {
  return ours.has(key);
}

/** Tests: as at the page's start (a restart): what localStorage keeps is read again. */
export function resetDrafts() {
  memory = null;
  ours.clear();
}
