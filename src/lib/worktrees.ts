// HT-116: Settings → Data's card worktrees: the texts, the sums per project and the removal's progress line.
import { formatBytes } from "./format";
import type { OldWorktree, WorktreeRemoval } from "../types";

/** The list's hint (Settings → Data → Card worktrees). */
export const WORKTREES_HINT = "Hersir removes a finished card's worktree by itself; uncommitted work stays.";
/** HT-166: above the card worktrees list when a project has Rust code and sccache isn't on the PATH the runs use
 *  (`sccacheHint`). No button: sccache is installed with your own package manager. */
export const SCCACHE_HINT = "Install sccache to share Rust builds between cards.";
/** Remove an idle card's worktree after (days). */
export const IDLE_HINT = "0 to 365; 14 by default. Cards in Backlog, To do or Review. 0 keeps them.";
/** Worktrees per project. */
export const CAP_HINT = "1 to 100; 10 by default. At the cap a new card replaces a finished one.";
/** Under the confirm of Remove: what goes and what stays. HT-162: a copied file (.env) that differs from the main
 *  checkout's is saved first, in Hersir's data folder (worktree-leftovers), and the card's activity says where. HT-168:
 *  the agents' scratch files (test output, screenshots: `worktree::SCRATCH`) go too, and don't count as uncommitted. */
export const REMOVE_NOTE =
  "Its folder is deleted, ignored files and agents' scratch files too; a .env that differs from your checkout's is saved first. Committed work stays on its branch, and a branch with commits main doesn't have is kept. One with uncommitted changes, or commits that aren't pushed, stays.";

/** HT-168: how many of its files Remove anyway's question names; it says how many more. */
export const NAMED_FILES = 5;

/** "a", "a and b", "a, b and c". */
const and = (parts: string[]) => parts.length < 2 ? parts.join("") : `${parts.slice(0, -1).join(", ")} and ${parts[parts.length - 1]}`;

/** HT-168: Remove anyway's question for a worktree with uncommitted changes and every commit pushed: it names the files
 *  that keep it (the first `NAMED_FILES`, then "and N more"), which go into git's stash, where you can get them back. */
export function anywayLine(w: OldWorktree): string {
  const named = w.changes.slice(0, NAMED_FILES).map((f) => f.path);
  const more = w.uncommitted - named.length;
  const files = more > 0 ? `${named.join(", ")} and ${more} more` : and(named);
  const one = w.uncommitted === 1;
  return `${w.identifier} has ${plural(w.uncommitted, "uncommitted change")}: ${files}. Remove it anyway? ${one ? "It goes" : "They go"} into git's stash first, as "${w.identifier} leftover, removed in Settings", so you can get ${one ? "it" : "them"} back. Agents' scratch files are deleted.`;
}

/** HT-168: why a worktree whose branch has commits that aren't pushed stays: there is no Remove anyway for it. */
export function staysLine(w: OldWorktree): string {
  const n = w.unpushed ?? 0;
  return `${w.identifier} stays: its branch has ${n === 1 ? "1 commit that isn't pushed" : `${n} commits that aren't pushed`}. Push ${n === 1 ? "it" : "them"}, then remove it.`;
}

/** One project's worktrees in the list, in the list's order. */
export type ProjectWorktrees = { key: string; name: string; worktrees: OldWorktree[]; bytes: number; overCap: boolean };

/** The list by project (in the order the first of each comes), with each project's disk use and whether it has more
 *  worktrees than `cap` (Settings → Data → Worktrees per project). */
export function byProject(list: OldWorktree[], cap?: number): ProjectWorktrees[] {
  const out: ProjectWorktrees[] = [];
  for (const w of list) {
    const key = w.projectKey ?? w.projectName;
    let p = out.find((x) => x.key === key);
    if (!p) { p = { key, name: w.projectName, worktrees: [], bytes: 0, overCap: false }; out.push(p); }
    p.worktrees.push(w);
    p.bytes += w.bytes;
  }
  for (const p of out) p.overCap = cap != null && p.worktrees.length > cap;
  return out;
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** "3 worktrees · 12.4 GB". */
export const projectLine = (n: number, bytes: number) => `${plural(n, "worktree")} · ${formatBytes(bytes)}`;

/** "Over its cap of 10: no finished worktree could go." */
export const overCapLine = (cap: number) => `Over its cap of ${cap}: no finished worktree could go.`;

/** The removal as it goes, and when it ended: "Removed 12 of 95 · 34 GB freed". "Removed" counts only the worktrees
 *  that went, while it runs too, so the number never drops when it ends; one that stayed is in "2 kept" at the end.
 *  HT-162: after Stop, "· stopping after GA-12" while it finishes that one, and "· stopped" at the end; the worktrees it
 *  didn't get to are neither removed nor kept. */
export function progressLine(j: WorktreeRemoval): string {
  const line = `Removed ${j.removed} of ${j.total} · ${formatBytes(j.freed)} freed`;
  if (j.running && j.stopped) return j.current ? `${line} · stopping after ${j.current}` : `${line} · stopping`;
  if (j.running) return j.current ? `${line} · now ${j.current}` : line;
  const kept = j.done - j.removed;
  const end = kept > 0 ? `${line} · ${kept} kept` : line;
  return j.stopped ? `${end} · stopped` : end;
}

/** What a row says after its column: uncommitted changes, commits only this computer has, an agent working in it. */
export function rowFacts(w: OldWorktree): string[] {
  const out: string[] = [];
  if (w.uncommitted > 0) out.push(`${plural(w.uncommitted, "uncommitted change")}`);
  if ((w.unpushed ?? 0) > 0) out.push(`${plural(w.unpushed ?? 0, "commit")} not pushed`);
  if (w.live) out.push("an agent is working in it");
  return out;
}
