// GA-138 QA, HT-116 QA: Settings → Data → every card's worktree, by project, with the disk use per project and in total,
// and a note on a project over its cap. A worktree with uncommitted changes lists them under its row (each file's path
// and whether it is new, changed or deleted; at most 10, then "and N more"). Its Remove asks to Remove anyway. Remove runs in the background (HT-116): the progress shows ("Removed 2 of 4 ·
// 3.0 MB freed"), you can leave the page meanwhile, and it ends with what stayed and why.
// HT-168 QA: a row lists only the files that keep its worktree (the backend leaves out agents' scratch and mode changes).
// Remove anyway's question names those files (the first 5, then "and N more") and says they go into git's stash; a
// worktree with commits that aren't pushed says it stays, with OK and no Remove anyway.
// HT-162 QA: while it runs, Stop ends it after the worktree it is on; the line says "stopping after GA-121", and at the end
// how many went and "stopped". The worktrees it didn't get to stay listed and aren't counted as kept.
// HT-166 QA: when `sccacheHint` answers true, one plain muted line "Install sccache to share Rust builds between cards."
// shows above the list (no button), also while it counts and beside an error; false or a refusal shows nothing.
// There is no DOM here, so a small hook runtime stands in for React (as in EditorFoldersSetting.test.tsx), with a fake
// backend.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Fragment, type ReactElement, type ReactNode } from "react";
import type { OldWorktree, RemovedWorktree, UncommittedFile, WorktreeRemoval } from "../types";

type Inst = { slots: unknown[]; i: number };
type EffectSlot = { effect: true; deps?: unknown[]; first: boolean; cleanup?: () => void };
const h = vi.hoisted(() => ({
  cur: null as Inst | null,
  dirty: false,
  effects: [] as (() => void)[],
  list: [] as OldWorktree[],
  /** How often the page read the list. */
  listed: 0,
  /** Each removal the page started: the cards and whether it was Remove anyway. */
  started: [] as { ids: string[]; anyway: boolean }[],
  /** The removal as `worktreeRemoval` answers it. */
  job: null as WorktreeRemoval | null,
  /** A refusal of `startWorktreeRemoval` ("Hersir is removing worktrees already"). */
  refuse: null as string | null,
  /** What the removal answers for one card; by default the backend's rules (`removing`). */
  answer: null as null | ((w: OldWorktree, anyway: boolean) => RemovedWorktree),
  /** How often Stop was sent (HT-162). */
  cancelled: 0,
  /** HT-166: what `sccacheHint` answers (an Error: it refuses), and how often it was asked. */
  sccache: false as boolean | Error,
  sccacheAsked: 0,
  /** HT-166: `listOldWorktrees` never answers (still counting), or refuses with this text. */
  listHangs: false,
  listError: null as string | null,
}));

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const slot = <T,>(make: () => T): T => {
    const c = h.cur!;
    if (c.i === c.slots.length) c.slots.push(make());
    return c.slots[c.i++] as T;
  };
  const changed = (deps?: unknown[], prev?: unknown[]) => !deps || !prev || deps.length !== prev.length || deps.some((d, i) => !Object.is(d, prev[i]));
  const useState = ((init: unknown) => {
    if (!h.cur) return R.useState(init);
    const box = slot(() => {
      const b = { v: typeof init === "function" ? (init as () => unknown)() : init, set: (x: unknown) => {
        const v = typeof x === "function" ? (x as (p: unknown) => unknown)(b.v) : x;
        if (!Object.is(v, b.v)) { b.v = v; h.dirty = true; }
      } };
      return b;
    });
    return [box.v, box.set];
  }) as typeof R.useState;
  const useEffect = ((f: () => void | (() => void), deps?: unknown[]) => {
    if (!h.cur) return R.useEffect(f, deps);
    const s = slot<EffectSlot>(() => ({ effect: true, first: true }));
    if (s.first || changed(deps, s.deps)) {
      s.first = false;
      s.deps = deps;
      h.effects.push(() => { s.cleanup?.(); const c = f(); s.cleanup = typeof c === "function" ? c : undefined; });
    }
  }) as typeof R.useEffect;
  const hooks = { useState, useEffect };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});

// The backend: a removal starts in the background and returns at once; `worktreeRemoval` says how far it got. The test
// ends it with `end()`: Remove removes a worktree without uncommitted changes or unpushed commits and keeps the others
// (never by force); Remove anyway stashes and removes, unless the test says otherwise (`h.answer`).
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const k of Object.keys(real)) if (typeof real[k] === "function") out[k] = () => new Promise(() => {});
  return {
    ...out,
    listOldWorktrees: async () => {
      h.listed++;
      if (h.listHangs) return new Promise(() => {});
      if (h.listError) throw new Error(h.listError);
      return structuredClone(h.list);
    },
    // HT-166: whether a project has Rust code and sccache is missing
    sccacheHint: async () => { h.sccacheAsked++; if (h.sccache instanceof Error) throw h.sccache; return h.sccache; },
    startWorktreeRemoval: async (ids: string[], anyway: boolean): Promise<WorktreeRemoval> => {
      if (h.refuse) throw new Error(h.refuse);
      h.started.push({ ids, anyway });
      h.job = { running: true, total: ids.length, done: 0, removed: 0, freed: 0, current: null, results: [], anyway };
      return structuredClone(h.job);
    },
    worktreeRemoval: async () => structuredClone(h.job),
    // HT-162: Stop marks a running removal; it ends after the worktree it is on (`advance`)
    cancelWorktreeRemoval: async (): Promise<WorktreeRemoval | null> => {
      h.cancelled++;
      if (h.job?.running) h.job.stopped = true;
      return structuredClone(h.job);
    },
  };
});

const { OldWorktrees } = await import("./OldWorktrees");

// ---- the hook runtime ----
let root: () => ReactNode = () => null;
const insts = new Map<string, Inst>();
const unmount = (inst: Inst) => { for (const s of inst.slots) if ((s as EffectSlot)?.effect) (s as EffectSlot).cleanup?.(); };
const keyOf = (n: unknown) => (n && typeof n === "object" && "key" in n ? (n as { key: string | null }).key : null);
function expand(node: ReactNode, path: string, seen: Set<string>): ReactNode {
  if (Array.isArray(node)) return node.map((n, i) => expand(n, `${path}.${keyOf(n) ?? i}`, seen));
  if (!node || typeof node !== "object" || !("props" in node)) return node;
  const el = node as ReactElement<Record<string, unknown>>;
  if (typeof el.type === "function") {
    const key = `${path}>${el.type.name}${el.key !== null ? `#${el.key}` : ""}`;
    seen.add(key);
    let inst = insts.get(key);
    if (!inst) insts.set(key, (inst = { slots: [], i: 0 }));
    inst.i = 0;
    h.cur = inst;
    let out: ReactNode;
    try { out = (el.type as (p: unknown) => ReactNode)(el.props); } finally { h.cur = null; }
    return expand(out, key, seen);
  }
  return { ...el, props: { ...el.props, children: expand(el.props.children as ReactNode, `${path}>${String(el.type)}`, seen) } } as ReactNode;
}
let tree: ReactNode = null;
function render() {
  for (let n = 0; n < 30; n++) {
    h.dirty = false;
    const seen = new Set<string>();
    tree = expand(root(), "", seen);
    for (const [k, inst] of insts) if (!seen.has(k)) { unmount(inst); insts.delete(k); }
    for (const f of h.effects.splice(0)) f();
    if (!h.dirty) return;
  }
  throw new Error("the render never settled");
}
async function settle() { for (let i = 0; i < 4; i++) { await vi.advanceTimersByTimeAsync(0); render(); } }

type Found = { type: unknown; props: Record<string, unknown> };
function findAll(node: ReactNode, pred: (f: Found) => boolean, out: Found[] = []): Found[] {
  if (Array.isArray(node)) node.forEach((n) => findAll(n, pred, out));
  else if (node && typeof node === "object" && "props" in node) {
    const el = node as ReactElement<Record<string, unknown>>;
    const f = { type: el.type, props: el.props };
    if (pred(f)) out.push(f);
    findAll(el.props.children as ReactNode, pred, out);
  }
  return out;
}
function textOf(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return `${node}`;
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (node && typeof node === "object" && "props" in node) return textOf((node as ReactElement<{ children?: ReactNode }>).props.children);
  return "";
}
type Button = { onClick: () => unknown; disabled?: boolean; children: ReactNode };
function buttons(pred: (b: Found) => boolean) { return findAll(tree, (f) => f.type === "button" && pred(f)).map((f) => f.props as unknown as Button); }
/** A button of the question at the bottom (Keep, Remove, Remove anyway). */
function button(name: string) {
  const all = findAll(tree, (f) => f.props.role === "alertdialog")
    .flatMap((d) => findAll(d.props.children as ReactNode, (f) => f.type === "button" && textOf(f.props.children as ReactNode).trim() === name));
  if (all.length !== 1) throw new Error(`${all.length} buttons called ${name}`);
  return all[0]!.props as unknown as Button;
}
/** A row's own Remove, by the worktree's folder (its title). */
function removeOf(w: OldWorktree) {
  const all = buttons((f) => f.props.title === w.path);
  if (all.length !== 1) throw new Error(`${all.length} Remove buttons for ${w.identifier}`);
  return all[0]!;
}
async function press(b: Button) { await b.onClick(); await settle(); }
const dialog = () => findAll(tree, (f) => f.props.role === "alertdialog").map((f) => ({ label: f.props["aria-label"], text: textOf(findAll(f.props.children as ReactNode, (n) => n.type === "span")[0]?.props.children as ReactNode) }));
/** What shows under each row: its files ("deleted old.txt"), "and N more", and why it stayed. */
function under(identifier: string) {
  const rows = findAll(tree, (f) => f.type === "section").flatMap((sec) => findAll(sec.props.children as ReactNode, (f) => f.type === "li"));
  const row = rows.filter((f) => findAll(f.props.children as ReactNode, (n) => n.type === "b" && textOf(n.props.children as ReactNode) === identifier).length > 0)[0];
  if (!row) return null;
  const lists = findAll(row.props.children as ReactNode, (f) => f.type === "ul");
  const files = lists.flatMap((l) => findAll(l.props.children as ReactNode, (f) => f.type === "li").map((li) => {
    const kids = findAll(li.props.children as ReactNode, (n) => n.type === "span");
    return kids.length ? kids.map((k) => `${k.props.className}: ${textOf(k.props.children as ReactNode)}`).join(" | ") : `${li.props.className}: ${textOf(li.props.children as ReactNode)}`;
  }));
  const label = lists[0]?.props["aria-label"] ?? null;
  const warn = findAll(row.props.children as ReactNode, (f) => f.type === "span" && f.props.className === "warn").map((f) => textOf(f.props.children as ReactNode));
  return { label, files, warn, line: textOf(row.props.children as ReactNode) };
}
const message = () => findAll(tree, (f) => f.props.className === "hint").map((f) => textOf(f.props.children as ReactNode)).join("");

const file = (path: string, change: UncommittedFile["change"]): UncommittedFile => ({ path, change });
const worktree = (n: number, files: UncommittedFile[], more = 0, extra: Partial<OldWorktree> = {}): OldWorktree => ({
  taskId: `t-${n}`, identifier: `GA-${n}`, title: `Card ${n}`, category: "done", projectName: "Gizai", branch: `gizai/ga-${n}-card`,
  path: `/home/you/.local/share/gizai/worktrees/GA/GA-${n}`, bytes: 1024 * 1024, uncommitted: files.length + more, changes: files, live: false,
  column: "Done", projectKey: "GA", finished: true, unpushed: 0, ...extra,
});
const ONE = [file("src/lib.rs", "changed")];
const MB = 1024 * 1024;

/** What the backend does with one card's worktree: Remove keeps one with uncommitted changes or unpushed commits;
 *  Remove anyway stashes the changes and removes it. */
function removing(w: OldWorktree, anyway: boolean): RemovedWorktree {
  if (h.answer) return h.answer(w, anyway);
  if (!anyway && w.uncommitted > 0) return { taskId: w.taskId, identifier: w.identifier, removed: false, note: "kept its worktree: it has uncommitted changes", bytes: 0 };
  if (!anyway && (w.unpushed ?? 0) > 0) return { taskId: w.taskId, identifier: w.identifier, removed: false, note: `kept its worktree: branch ${w.branch} has ${w.unpushed} commits that are on neither main nor a remote`, bytes: 0 };
  const stash = anyway && w.uncommitted > 0 ? `put its ${w.uncommitted} uncommitted change in git's stash as "${w.identifier} leftover, removed in Settings", ` : "";
  return { taskId: w.taskId, identifier: w.identifier, removed: true, note: `${stash}removed its worktree and deleted branch ${w.branch}`, bytes: w.bytes };
}

/** The removal gets through `n` more of its cards (all by default), as its thread does, and the page's next poll sees it. */
async function advance(n = Infinity) {
  const j = h.job!;
  const ids = h.started.at(-1)!.ids;
  for (const id of ids.slice(j.done, Math.min(ids.length, j.done + n))) {
    const w = h.list.find((x) => x.taskId === id);
    const r = w ? removing(w, j.anyway) : { taskId: id, identifier: id, removed: false, note: "has no worktree", bytes: 0 };
    j.done++;
    j.results.push(r);
    if (r.removed) { j.removed++; j.freed += r.bytes ?? 0; h.list = h.list.filter((x) => x.taskId !== id); }
    // HT-162: after Stop it ends with the worktree it was on
    if (j.stopped) break;
  }
  j.current = j.done < ids.length && !j.stopped ? h.list.find((x) => x.taskId === ids[j.done])?.identifier ?? null : null;
  if (j.done === ids.length || j.stopped) j.running = false;
  // Stop during the last one stopped nothing
  if (j.done === ids.length) j.stopped = false;
  await vi.advanceTimersByTimeAsync(1000);
  await settle();
}

async function show(list: OldWorktree[], cap?: number) {
  h.list = structuredClone(list);
  root = () => <OldWorktrees cap={cap} />;
  render();
  await settle();
}

/** The progress line, and the worktrees that stayed after the removal ended (with why). */
const progress = () => findAll(tree, (f) => f.props.className === "ow-progress")
  .map((f) => textOf(findAll(f.props.children as ReactNode, (n) => n.type === "span")[0]?.props.children as ReactNode)).join("");
const stayed = () => findAll(tree, (f) => f.type === "ul" && f.props["aria-label"] === "Worktrees that stayed")
  .flatMap((u) => findAll(u.props.children as ReactNode, (f) => f.type === "li").map((li) => textOf(li.props.children as ReactNode)));
const bar = () => findAll(tree, (f) => f.type === "progress").map((f) => ({ max: f.props.max, value: f.props.value }));

beforeEach(() => {
  vi.useFakeTimers();
  for (const [k, inst] of insts) { unmount(inst); insts.delete(k); }
  h.effects.length = 0; h.started.length = 0; h.job = null; h.refuse = null; h.answer = null; h.listed = 0; h.cancelled = 0;
  h.sccache = false; h.sccacheAsked = 0; h.listHangs = false; h.listError = null;
});
afterEach(() => { root = () => null; render(); vi.useRealTimers(); });

describe("Settings → Data: a worktree's uncommitted files (GA-138)", () => {
  it("lists them under the row, each with new, changed or deleted, at most 10 and then and N more", async () => {
    const ten = [file("old.txt", "deleted"), file("readme.md", "changed"), file("drafts/", "new"),
      ...Array.from({ length: 7 }, (_, i) => file(`new-0${i + 1}.md`, "new"))];
    await show([worktree(122, ten, 4), worktree(120, [])]);
    const u = under("GA-122")!;
    expect(u.label).toBe("GA-122's uncommitted changes");
    expect(u.files).toEqual([
      "ow-change deleted: deleted | ow-path mono: old.txt", "ow-change changed: changed | ow-path mono: readme.md",
      "ow-change new: new | ow-path mono: drafts/",
      ...Array.from({ length: 7 }, (_, i) => `ow-change new: new | ow-path mono: new-0${i + 1}.md`),
      "faint: and 4 more",
    ]);
    expect(u.line).toContain("GA-122 Card 122 · Done · 14 uncommitted changes");
    expect(under("GA-120")!.files).toEqual([]);
    expect(under("GA-120")!.line).not.toContain("uncommitted");
  });

  it("shows no more than 10 files even when it is given more, and no and N more when all are shown", async () => {
    const twelve = Array.from({ length: 12 }, (_, i) => file(`f${String(i + 1).padStart(2, "0")}.rs`, "changed"));
    await show([worktree(1, twelve), worktree(2, [file("a.md", "new"), file("b.md", "deleted")])]);
    expect(under("GA-1")!.files).toHaveLength(11);
    expect(under("GA-1")!.files.at(-2)).toBe("ow-change changed: changed | ow-path mono: f10.rs");
    expect(under("GA-1")!.files.at(-1)).toBe("faint: and 2 more");
    expect(under("GA-2")!.files).toEqual(["ow-change new: new | ow-path mono: a.md", "ow-change deleted: deleted | ow-path mono: b.md"]);
  });
});

describe("Settings → Data: every card's worktree by project, with the disk use (HT-116)", () => {
  it("lists cards in any column under their project, with the disk use per project and in total", async () => {
    await show([
      worktree(1, [], 0, { bytes: 3 * MB }),
      worktree(2, [], 0, { column: "Work", category: "in_progress", finished: false, bytes: 2 * MB }),
      worktree(3, [], 0, { projectKey: "KADE", projectName: "Kade", column: "Review", category: "review", finished: false, bytes: 5 * MB }),
      worktree(4, [], 0, { column: "Archived", bytes: MB, unpushed: 2 }),
    ]);
    const total = findAll(tree, (f) => f.props.className === "ow-total").map((f) => textOf(f.props.children as ReactNode));
    expect(total).toEqual(["All projects: 4 worktrees · 11 MB"]);
    const sections = findAll(tree, (f) => f.type === "section");
    expect(sections.map((s) => s.props["aria-label"])).toEqual(["Gizai's worktrees", "Kade's worktrees"]);
    const heads = sections.map((s) => textOf(findAll(s.props.children as ReactNode, (f) => f.props.className === "ow-row ow-head")[0]!.props.children as ReactNode));
    expect(heads).toEqual(["Gizai3 worktrees · 6.0 MB", "Kade1 worktree · 5.0 MB"]);
    expect(under("GA-2")!.line).toContain("GA-2 Card 2 · Work");
    expect(under("GA-3")!.line).toContain("GA-3 Card 3 · Review");
    expect(under("GA-4")!.line).toContain("GA-4 Card 4 · Archived · 2 commits not pushed");
  });

  it("says a project is over its cap only when it has more worktrees than the cap", async () => {
    const gizai = [1, 2, 3].map((n) => worktree(n, []));
    const kade = [4, 5].map((n) => worktree(n, [], 0, { projectKey: "KADE", projectName: "Kade" }));
    await show([...gizai, ...kade], 2);
    const notes = (key: string) => findAll(tree, (f) => f.type === "section" && f.props["aria-label"] === key)
      .flatMap((s) => findAll(s.props.children as ReactNode, (f) => f.props.role === "note").map((f) => textOf(f.props.children as ReactNode)));
    expect(notes("Gizai's worktrees")).toEqual(["Over its cap of 2: no finished worktree could go."]);
    expect(notes("Kade's worktrees"), "at the cap is not over it").toEqual([]);
    await show([...gizai, ...kade]);
    expect(findAll(tree, (f) => f.props.role === "note")).toEqual([]);
  });

  it("says when no card has a worktree", async () => {
    await show([]);
    expect(textOf(tree)).toBe("No card has a worktree.");
  });
});

describe("Settings → Data: Remove anyway (GA-138, HT-116)", () => {
  it("asks first for a worktree with 1 uncommitted change, with Keep and Remove anyway, and Keep changes nothing", async () => {
    const w = worktree(122, ONE);
    await show([w, worktree(120, [])]);
    await press(removeOf(w));
    expect(dialog()).toEqual([{ label: "Remove a worktree with work only here",
      text: "GA-122 has 1 uncommitted change: src/lib.rs. Remove it anyway? It goes into git's stash first, as \"GA-122 leftover, removed in Settings\", so you can get it back. Agents' scratch files are deleted." }]);
    expect(button("Keep")).toBeTruthy();
    expect(button("Remove anyway")).toBeTruthy();
    await press(button("Keep"));
    expect(dialog()).toEqual([]);
    expect(h.started).toEqual([]);
    expect(under("GA-122")).not.toBeNull();
  });

  // HT-168: the question names the files that go into the stash, the first 5 and then "and N more"
  it("names the files for more than one, the first 5 and then and N more", async () => {
    const three = worktree(121, [file("a.rs", "changed"), file("b.rs", "new"), file("c.rs", "deleted")]);
    const many = worktree(126, ["1.md", "2.md", "3.md", "4.md", "5.md", "6.md", "7.md", "8.md", "9.md", "10.md"].map((f) => file(f, "new")), 4);
    const five = worktree(127, ["a", "b", "c", "d", "e"].map((f) => file(f, "new")));
    await show([three, many, five]);
    await press(removeOf(three));
    expect(dialog()).toEqual([{ label: "Remove a worktree with work only here",
      text: "GA-121 has 3 uncommitted changes: a.rs, b.rs and c.rs. Remove it anyway? They go into git's stash first, as \"GA-121 leftover, removed in Settings\", so you can get them back. Agents' scratch files are deleted." }]);
    expect(button("Remove anyway")).toBeTruthy();
    await press(removeOf(many));
    expect(dialog()[0]!.text.split("?")[0]).toBe("GA-126 has 14 uncommitted changes: 1.md, 2.md, 3.md, 4.md, 5.md and 9 more. Remove it anyway");
    await press(removeOf(five));
    expect(dialog()[0]!.text.split("?")[0], "all 5 named: no and N more").toBe("GA-127 has 5 uncommitted changes: a, b, c, d and e. Remove it anyway");
  });

  // HT-168: no override for commits that aren't pushed: Remove says why the worktree stays, with no Remove anyway
  it("with commits that aren't pushed it says the worktree stays, with OK and no Remove anyway, with or without changes", async () => {
    const w = worktree(121, [file("a.rs", "changed"), file("b.rs", "new"), file("c.rs", "deleted")], 0, { unpushed: 2 });
    const clean = worktree(125, [], 0, { unpushed: 1 });
    await show([w, clean]);
    await press(removeOf(w));
    expect(dialog()).toEqual([{ label: "A worktree that stays", text: "GA-121 stays: its branch has 2 commits that aren't pushed. Push them, then remove it." }]);
    expect(() => button("Remove anyway")).toThrow();
    expect(() => button("Remove")).toThrow();
    await press(button("OK"));
    expect(dialog()).toEqual([]);
    await press(removeOf(clean));
    expect(dialog()).toEqual([{ label: "A worktree that stays", text: "GA-125 stays: its branch has 1 commit that isn't pushed. Push it, then remove it." }]);
    expect(h.started).toEqual([]);
    expect(under("GA-121")!.line).toContain("2 commits not pushed");
  });

  it("Remove anyway starts a removal in the background with anyway, then the row is gone and nothing stayed", async () => {
    const w = worktree(122, ONE);
    await show([w, worktree(120, [])]);
    await press(removeOf(w));
    await press(button("Remove anyway"));
    expect(h.started).toEqual([{ ids: ["t-122"], anyway: true }]);
    expect(dialog()).toEqual([]);
    expect(progress()).toBe("Removed 0 of 1 · 0 B freed");
    await advance();
    expect(progress()).toBe("Removed 1 of 1 · 1.0 MB freed.");
    expect(under("GA-122")).toBeNull();
    expect(under("GA-120")).not.toBeNull();
    expect(stayed()).toEqual([]);
  });

  it("when the stash fails the worktree stays, and the result says why", async () => {
    const w = worktree(122, ONE);
    h.answer = (x) => ({ taskId: x.taskId, identifier: x.identifier, removed: false, bytes: 0,
      note: "kept its worktree: git couldn't put its uncommitted change in the stash, so nothing was removed (Cannot save the current status)" });
    await show([w]);
    await press(removeOf(w));
    await press(button("Remove anyway"));
    await advance();
    expect(progress()).toBe("Removed 0 of 1 · 0 B freed · 1 kept.");
    expect(stayed()).toEqual(["GA-122 kept its worktree: git couldn't put its uncommitted change in the stash, so nothing was removed (Cannot save the current status)."]);
    expect(under("GA-122")!.files, "its change is still listed").toEqual(["ow-change changed: changed | ow-path mono: src/lib.rs"]);
  });

  it("a worktree an agent is working in can't be removed, with or without changes", async () => {
    const live = worktree(130, ONE, 0, { live: true });
    await show([live, worktree(120, [])]);
    expect(removeOf(live).disabled).toBe(true);
    expect(under("GA-130")!.line).toContain("· 1 uncommitted change · an agent is working in it");
    expect(buttons((f) => textOf(f.props.children as ReactNode).startsWith("Remove all")), "one removable worktree: no Remove all").toEqual([]);
  });
});

describe("Settings → Data: Remove in the background (HT-116)", () => {
  it("a worktree without uncommitted changes asks the plain question and is removed by the plain Remove", async () => {
    const w = worktree(120, []);
    await show([w, worktree(122, ONE)]);
    await press(removeOf(w));
    expect(dialog()).toEqual([{ label: "Remove worktrees", text: "Remove GA-120's worktree (1.0 MB)? Its folder is deleted, ignored files and agents' scratch files too; a .env that differs from your checkout's is saved first. Committed work stays on its branch, and a branch with commits main doesn't have is kept. One with uncommitted changes, or commits that aren't pushed, stays." }]);
    await press(button("Remove"));
    expect(h.started).toEqual([{ ids: ["t-120"], anyway: false }]);
    await advance();
    expect(under("GA-120")).toBeNull();
    expect(progress()).toBe("Removed 1 of 1 · 1.0 MB freed.");
  });

  it("Remove all finished takes only finished cards no agent works in, shows progress as it goes, and ends with a result per worktree", async () => {
    await show([worktree(120, []), worktree(122, ONE), worktree(123, [], 0, { bytes: 2 * MB }), worktree(124, [], 0, { unpushed: 1 }),
      worktree(130, [], 0, { live: true }), worktree(131, [], 0, { column: "Work", category: "in_progress", finished: false })]);
    const all = buttons((f) => textOf(f.props.children as ReactNode).startsWith("Remove all"));
    expect(all.map((b) => textOf(b.children))).toEqual(["Remove all finished (4, 5.0 MB)"]);
    await press(all[0]!);
    expect(dialog()[0]!.text.split("?")[0]).toBe("Remove 4 worktrees (5.0 MB)");
    await press(button("Remove"));
    expect(h.started, "never anyway: nothing is stashed").toEqual([{ ids: ["t-120", "t-122", "t-123", "t-124"], anyway: false }]);
    // every button waits while it runs
    expect(removeOf(worktree(123, [])).disabled).toBe(true);
    await advance(1);
    expect(progress()).toBe("Removed 1 of 4 · 1.0 MB freed · now GA-122");
    expect(bar()).toEqual([{ max: 4, value: 1 }]);
    await advance(1);
    // GA-122 stayed: "Removed" counts the removed ones, so the number never drops when it ends
    expect.soft(progress(), "a kept worktree isn't counted as removed").toBe("Removed 1 of 4 · 1.0 MB freed · now GA-123");
    const listedBefore = h.listed;
    await advance();
    expect.soft(progress(), "2 kept, not 2 kepts").toBe("Removed 2 of 4 · 3.0 MB freed · 2 kept.");
    expect(bar()).toEqual([]);
    expect(h.listed, "the list is read again once it ended").toBeGreaterThan(listedBefore);
    expect(stayed()).toEqual(["GA-122 kept its worktree: it has uncommitted changes.",
      "GA-124 kept its worktree: branch gizai/ga-124-card has 1 commits that are on neither main nor a remote."]);
    expect(under("GA-120")).toBeNull();
    expect(under("GA-123")).toBeNull();
    expect(under("GA-122")!.files).toEqual(["ow-change changed: changed | ow-path mono: src/lib.rs"]);
    expect(under("GA-130")).not.toBeNull();
    expect(removeOf(worktree(122, ONE)).disabled, "the buttons work again").toBe(false);
  });

  it("one that took too long is a result of its own and the rest go on", async () => {
    h.answer = (w) => w.taskId === "t-121"
      ? { taskId: w.taskId, identifier: w.identifier, removed: false, bytes: 0, note: "kept its worktree (it took longer than 5 minutes, so Hersir stopped it)" }
      : { taskId: w.taskId, identifier: w.identifier, removed: true, bytes: w.bytes, note: `removed its worktree and deleted branch ${w.branch}` };
    await show([worktree(120, []), worktree(121, []), worktree(122, [])]);
    await press(buttons((f) => textOf(f.props.children as ReactNode).startsWith("Remove all"))[0]!);
    await press(button("Remove"));
    await advance();
    expect(progress()).toBe("Removed 2 of 3 · 2.0 MB freed · 1 kept.");
    expect(stayed()).toEqual(["GA-121 kept its worktree (it took longer than 5 minutes, so Hersir stopped it)."]);
  });

  it("you can leave the page while it runs: back on it, the progress shows again and goes on", async () => {
    await show([worktree(120, []), worktree(121, [])]);
    await press(buttons((f) => textOf(f.props.children as ReactNode).startsWith("Remove all"))[0]!);
    await press(button("Remove"));
    await advance(1);
    // away from Settings → Data
    root = () => null;
    render();
    await vi.advanceTimersByTimeAsync(5000);
    // back
    root = () => <OldWorktrees />;
    render();
    await settle();
    expect(progress()).toBe("Removed 1 of 2 · 1.0 MB freed · now GA-121");
    await advance();
    expect(progress()).toBe("Removed 2 of 2 · 2.0 MB freed.");
    expect(under("GA-121")).toBeNull();
  });

  it("a refused start says why and removes nothing", async () => {
    h.refuse = "Hersir is removing worktrees already";
    const w = worktree(120, []);
    await show([w]);
    await press(removeOf(w));
    await press(button("Remove"));
    expect(message()).toBe("Error: Hersir is removing worktrees already");
    expect(under("GA-120")).not.toBeNull();
  });

  it("a clean row's Remove while Remove anyway is asked asks the plain question instead, and the other way round", async () => {
    const [left, clean] = [worktree(122, ONE), worktree(120, [])];
    await show([left, clean]);
    await press(removeOf(left));
    expect(dialog().map((d) => d.label)).toEqual(["Remove a worktree with work only here"]);
    await press(removeOf(clean));
    expect(dialog().map((d) => d.text.split("?")[0])).toEqual(["Remove GA-120's worktree (1.0 MB)"]);
    await press(removeOf(left));
    expect(dialog().map((d) => d.text.split(":")[0])).toEqual(["GA-122 has 1 uncommitted change"]);
    expect(h.started).toEqual([]);
  });
});

describe("Settings → Data: Stop on a removal (HT-162)", () => {
  const stopButton = () => buttons((f) => textOf(f.props.children as ReactNode).trim() === "Stop");
  const removeAll = async () => {
    await press(buttons((f) => textOf(f.props.children as ReactNode).startsWith("Remove all"))[0]!);
    await press(button("Remove"));
  };

  it("Stop shows only while it runs, ends it after the worktree it is on, and the end line says how many went and stopped", async () => {
    await show([worktree(120, []), worktree(121, []), worktree(122, [], 0, { bytes: 2 * MB }), worktree(123, [])]);
    expect(stopButton(), "no Stop before a removal").toEqual([]);
    await removeAll();
    await advance(1);
    expect(progress()).toBe("Removed 1 of 4 · 1.0 MB freed · now GA-121");
    expect(stopButton().map((b) => b.disabled)).toEqual([false]);
    await press(stopButton()[0]!);
    expect(h.cancelled).toBe(1);
    expect(progress(), "it finishes the one it is on").toBe("Removed 1 of 4 · 1.0 MB freed · stopping after GA-121");
    expect(stopButton().map((b) => b.disabled), "Stop can't be pressed twice").toEqual([true]);
    expect(bar()).toEqual([{ max: 4, value: 1 }]);
    await advance();
    expect(progress()).toBe("Removed 2 of 4 · 2.0 MB freed · stopped.");
    expect(stopButton(), "no Stop once it ended").toEqual([]);
    expect(bar()).toEqual([]);
    expect(stayed(), "the ones it didn't get to aren't kept ones").toEqual([]);
    expect(under("GA-120")).toBeNull();
    expect(under("GA-121")).toBeNull();
    expect(under("GA-122"), "the rest stay listed").not.toBeNull();
    expect(under("GA-123")).not.toBeNull();
  });

  it("after Stop a worktree that stayed is counted as kept, and the ones it didn't get to are not", async () => {
    await show([worktree(120, []), worktree(121, [], 0, { unpushed: 1 }), worktree(122, []), worktree(123, [])]);
    await removeAll();
    await advance(1);
    await press(stopButton()[0]!);
    await advance();
    expect(progress()).toBe("Removed 1 of 4 · 1.0 MB freed · 1 kept · stopped.");
    expect(stayed()).toEqual(["GA-121 kept its worktree: branch gizai/ga-121-card has 1 commits that are on neither main nor a remote."]);
    expect(under("GA-122")).not.toBeNull();
  });

  it("Stop during the last worktree stops nothing: the end line is the usual one", async () => {
    await show([worktree(120, []), worktree(121, [])]);
    await removeAll();
    await advance(1);
    await press(stopButton()[0]!);
    expect(progress()).toBe("Removed 1 of 2 · 1.0 MB freed · stopping after GA-121");
    await advance();
    expect(progress()).toBe("Removed 2 of 2 · 2.0 MB freed.");
  });
});

describe("progressLine with Stop (HT-162)", async () => {
  const { progressLine } = await import("../lib/worktrees");
  const job = (j: Partial<WorktreeRemoval>): WorktreeRemoval =>
    ({ running: true, total: 5, done: 2, removed: 2, freed: 2 * MB, current: "GA-3", results: [], anyway: false, ...j });

  it("says what it does after Stop while it runs and at the end", () => {
    expect(progressLine(job({}))).toBe("Removed 2 of 5 · 2.0 MB freed · now GA-3");
    expect(progressLine(job({ stopped: true }))).toBe("Removed 2 of 5 · 2.0 MB freed · stopping after GA-3");
    expect(progressLine(job({ stopped: true, current: null }))).toBe("Removed 2 of 5 · 2.0 MB freed · stopping");
    expect(progressLine(job({ running: false, current: null, done: 3, removed: 2, stopped: true }))).toBe("Removed 2 of 5 · 2.0 MB freed · 1 kept · stopped");
    expect(progressLine(job({ running: false, current: null, done: 2, removed: 2, stopped: true }))).toBe("Removed 2 of 5 · 2.0 MB freed · stopped");
    // without Stop the kept ones are the ones it got to that stayed (an older backend without `stopped` too)
    expect(progressLine(job({ running: false, current: null, done: 5, removed: 3 }))).toBe("Removed 3 of 5 · 2.0 MB freed · 2 kept");
  });
});

describe("Settings → Data: the hint to install sccache (HT-166)", () => {
  const LINE = "Install sccache to share Rust builds between cards.";
  /** The notes in the section: their class and text. */
  const notes = () => findAll(tree, (f) => f.props.role === "note").map((f) => ({ cls: f.props.className, text: textOf(f.props.children as ReactNode), type: f.type }));
  /** The top-level pieces the section renders, in order: their class (or type) and text. */
  const pieces = () => {
    const top = findAll(tree, (f) => f.props.className === "old-worktrees")[0];
    // arrays and fragments (<>…</>) are no pieces of their own: their children are
    const flat = (n: ReactNode): ReactElement<Record<string, unknown>>[] => {
      if (Array.isArray(n)) return n.flatMap(flat);
      if (!n || typeof n !== "object" || !("props" in n)) return [];
      const el = n as ReactElement<Record<string, unknown>>;
      return el.type === Fragment ? flat(el.props.children as ReactNode) : [el];
    };
    return flat(top ? (top.props.children as ReactNode) : tree)
      .map((el) => `${String(el.props.className ?? el.type)}: ${textOf(el.props.children as ReactNode)}`);
  };

  it("a project with Rust code and no sccache: one muted line above the list, with no button", async () => {
    h.sccache = true;
    await show([worktree(120, []), worktree(121, ONE)]);
    expect(notes()).toEqual([{ cls: "faint", text: LINE, type: "span" }]);
    const p = pieces();
    expect(p[0]).toBe(`faint: ${LINE}`);
    expect(p[1]).toMatch(/^ow-total: All projects:/);
    // nothing in it to press, and the rows' Remove buttons are the only ones about worktrees
    const note = findAll(tree, (f) => f.props.role === "note")[0]!;
    expect(findAll(note.props.children as ReactNode, (f) => f.type === "button" || f.type === "a")).toEqual([]);
    expect(h.sccacheAsked).toBe(1);
  });

  it("false (sccache is installed, or no Rust project): no line", async () => {
    h.sccache = false;
    await show([worktree(120, [])]);
    expect(notes()).toEqual([]);
    expect(JSON.stringify(tree)).not.toContain("sccache");
  });

  it("a refusal shows no line, and the list shows as usual", async () => {
    h.sccache = new Error("sccache_hint is only on this computer");
    await show([worktree(120, [])]);
    expect(notes()).toEqual([]);
    expect(under("GA-120")).not.toBeNull();
  });

  it("shows with no worktree, while it counts disk use, and beside an error", async () => {
    h.sccache = true;
    await show([]);
    expect(pieces()).toEqual([`faint: ${LINE}`, "faint: No card has a worktree."]);

    for (const [k, inst] of insts) { unmount(inst); insts.delete(k); }
    h.listHangs = true;
    await show([]);
    expect(pieces()).toEqual([`faint: ${LINE}`, "faint: Counting disk use…"]);

    for (const [k, inst] of insts) { unmount(inst); insts.delete(k); }
    h.listHangs = false; h.listError = "git is missing";
    await show([]);
    expect(pieces()).toEqual([`faint: ${LINE}`, "warn: Error: git is missing"]);
  });

  it("is asked once when the section opens, not again after a removal", async () => {
    h.sccache = true;
    await show([worktree(120, []), worktree(121, [])]);
    await press(removeOf(h.list[0]!));
    await press(button("Remove"));
    await advance();
    expect(h.listed).toBeGreaterThan(1);
    expect(h.sccacheAsked).toBe(1);
    expect(notes().map((n) => n.text)).toEqual([LINE]);
  });
});
