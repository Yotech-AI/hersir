// HT-73 QA: a summary of the boards in the chat (components/chat/BoardSummaryBlock.tsx, placed by ChatMessage.tsx). Under the
// Chief's line "What moved on the boards since 13:45." one block per project, in the look of the cards made block (HT-29):
// the head with the project's dot, name and counts ("2 running · 1 waits for you · 1 on hold · 3 finished"); a numbered row
// per card with its id and title, the agent's badge while it runs, and a chip (its column, "Waits for you" or "On hold"); a
// row opens its card beside the chat; the first 6 rows, then Show all N, and Show fewer once open; the foot with the
// summary's time, "then" once it is ten minutes old, and Open on the board for that project's board; "and N more projects"
// under the blocks. The summary is a group of its own, with no answer row. There is no DOM here, so the hook runtime of
// ProgressBlock.test.tsx (ChatBlocks.test.tsx's) stands in for React; the side island's openers are recorded.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import type { ChatMessage } from "../../types";

type Inst = { slots: unknown[]; i: number };
type EffectSlot = { effect: true; deps?: unknown[]; first: boolean; cleanup?: () => void };
const h = vi.hoisted(() => ({ cur: null as Inst | null, dirty: false, effects: [] as (() => void)[] }));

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
  const useRef = ((init: unknown) => (h.cur ? slot(() => ({ current: init })) : R.useRef(init))) as typeof R.useRef;
  const useMemo = ((f: () => unknown, deps: unknown[]) => {
    if (!h.cur) return R.useMemo(f, deps);
    const s = slot(() => ({ deps: undefined as unknown[] | undefined, v: undefined as unknown }));
    if (changed(deps, s.deps)) { s.v = f(); s.deps = deps; }
    return s.v;
  }) as typeof R.useMemo;
  const useCallback = ((f: unknown, deps: unknown[]) => (h.cur ? useMemo(() => f, deps) : R.useCallback(f as () => void, deps))) as typeof R.useCallback;
  const useEffect = ((f: () => void | (() => void), deps?: unknown[]) => {
    if (!h.cur) return R.useEffect(f, deps);
    const s = slot<EffectSlot>(() => ({ effect: true, first: true }));
    if (s.first || changed(deps, s.deps)) {
      s.first = false;
      s.deps = deps;
      h.effects.push(() => { s.cleanup?.(); const c = f(); s.cleanup = typeof c === "function" ? c : undefined; });
    }
  }) as typeof R.useEffect;
  const useSyncExternalStore = ((subscribe: (f: () => void) => () => void, snapshot: () => unknown) => {
    if (!h.cur) return snapshot();
    const s = slot(() => ({ effect: true, first: true, sub: undefined as unknown, cleanup: undefined as (() => void) | undefined }));
    if (s.sub !== subscribe) { s.cleanup?.(); s.sub = subscribe; s.cleanup = subscribe(() => { h.dirty = true; }); }
    return snapshot();
  }) as typeof R.useSyncExternalStore;
  const hooks = { useState, useRef, useMemo, useCallback, useEffect, useLayoutEffect: useEffect, useSyncExternalStore };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});
vi.mock("react-dom", async (orig) => ({ ...(await orig<object>()), createPortal: (children: ReactNode) => children }));

// The api answers nothing (the answers here link no cards); the side island's openers are recorded
const a = vi.hoisted(() => ({ cards: [] as string[], boards: 0, boardsOn: [] as [string, string | null][] }));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const k of Object.keys(real)) if (typeof real[k] === "function") out[k] = () => new Promise(() => {});
  return { ...out, onRowsChanged: () => Promise.resolve(() => {}), onRunsChanged: () => Promise.resolve(() => {}) };
});
vi.mock("../../lib/chatSide", async (orig) => ({
  ...(await orig<object>()),
  chatNow: () => "main",
  openCardTab: (id: string) => { a.cards.push(id); },
  openBoardTab: () => { a.boards++; },
  openBoardOn: (key: string, project: string | null) => { a.boardsOn.push([key, project]); },
}));
vi.mock("../../lib/windowFocus", async (orig) => ({ ...(await orig<object>()), whenShown: (fn: () => void) => ({ run: fn, stop: () => {} }) }));
// the Chief's text as it is, no row of buttons
vi.mock("../MarkdownView", () => ({ MarkdownView: ({ md }: { md: string }) => <div className="md">{md}</div>, LinkedText: ({ text }: { text: string }) => <>{text}</> }));
vi.mock("./AnswerRow", () => ({ AnswerRow: () => null, FileLinksIn: ({ children }: { children: React.ReactNode }) => children }));
vi.mock("../../lib/changes", () => ({ count: (n: number) => n.toLocaleString("en-GB") }));

const store = new Map<string, string>();
vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, String(v)); }, removeItem: (k: string) => { store.delete(k); } });
// the window's timers are the (fake) timers of the test
vi.stubGlobal("window", Object.assign(new EventTarget(), { innerWidth: 1280, innerHeight: 720,
  setTimeout: (f: () => void, ms?: number) => setTimeout(f, ms), clearTimeout: (t: ReturnType<typeof setTimeout>) => clearTimeout(t) }));
vi.stubGlobal("document", { body: {}, addEventListener: () => {}, removeEventListener: () => {} });

let M: typeof import("./ChatMessage");
let C: typeof import("../../lib/chat");

// ---- the hook runtime (ChatBlocks.test.tsx's) ----
let root: () => ReactNode = () => null;
const insts = new Map<string, Inst>();
const unmount = (inst: Inst) => { for (const x of inst.slots) if ((x as EffectSlot)?.effect) (x as EffectSlot).cleanup?.(); };
const MEMO = Symbol.for("react.memo");
function expand(node: ReactNode, path: string, seen: Set<string>): ReactNode {
  if (Array.isArray(node)) return node.map((n, i) => expand(n, `${path}.${(n as { key?: string | null })?.key ?? i}`, seen));
  if (!node || typeof node !== "object" || !("props" in node)) return node;
  const el = node as ReactElement<Record<string, unknown>>;
  const memo = el.type as unknown as { $$typeof?: symbol; type?: unknown };
  const type = typeof el.type === "object" && memo?.$$typeof === MEMO ? memo.type : el.type;
  if (typeof type === "function") {
    const key = `${path}>${type.name}${el.key !== null ? `#${el.key}` : ""}`;
    seen.add(key);
    let inst = insts.get(key);
    if (!inst) insts.set(key, (inst = { slots: [], i: 0 }));
    inst.i = 0;
    h.cur = inst;
    let out: ReactNode;
    try { out = (type as (p: unknown) => ReactNode)(el.props); } finally { h.cur = null; }
    return expand(out, key, seen);
  }
  return { ...el, props: { ...el.props, children: expand(el.props.children as ReactNode, `${path}>${String(el.type)}`, seen) } } as ReactNode;
}
let tree: ReactNode = null;
function render() {
  for (let n = 0; n < 40; n++) {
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
const kids = (f: Found) => f.props.children as ReactNode;
const cls = (c: string) => (f: Found) => typeof f.props.className === "string" && (f.props.className as string).split(" ").includes(c);
const all = (c: string, within: ReactNode = tree) => findAll(within, cls(c));
const one = (c: string, within: ReactNode = tree) => all(c, within)[0];
const text = (f?: Found) => (f ? textOf(kids(f)) : "");
const click = async (f: Found) => {
  (f.props.onClick as (e: unknown) => void)({ preventDefault: () => {}, stopPropagation: () => {} });
  render();
  await settle();
};
async function show(node: () => ReactNode) {
  root = node;
  render();
  await settle();
}

const NOW = new Date("2026-12-12T14:30:00Z").getTime();
const hhmm = (ms: number) => new Date(ms).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
const r = (n: number, group: string, column: string, agent: string | null = null, key = "HT") =>
  ({ taskId: `t-${key}-${n}`, identifier: `${key}-${n}`, title: `Card ${n} of ${key}`, group, column, agent });
const HT = { id: "p-ht", key: "HT", name: "Hersir trimmed", color: "#4f8cff", rows: [
  r(1, "running", "In progress", "Backend Agent"), r(2, "running", "Testing", "QA Agent"), r(3, "waiting", "Review"), r(4, "held", "To do"),
  r(5, "finished", "Deploy"), r(6, "finished", "Done"), r(7, "finished", "Done"), r(8, "finished", "Done")] };
const GA = { id: "p-ga", key: "GA", name: "Gizai", color: null, rows: [r(1, "held", "Backlog", null, "GA")] };

let n = 0;
const summary = (at: number, meta: Record<string, unknown> = {}): ChatMessage => ({
  id: `s${++n}`, threadId: "main", role: "agent", bodyMd: `What moved on the boards since ${hhmm(at - 45 * 60_000)}.`, createdAt: at, authorName: "Chief",
  meta: { kind: "board_summary", since: at - 45 * 60_000, projects: [HT, GA], ...meta } as ChatMessage["meta"],
});
const groupOf = (m: ChatMessage) => C.groupMessages([m])[0]!;
const blocks = () => all("summary-block");
const head = (b: Found) => [text(findAll(kids(one("made-head", kids(b))!), (f) => f.type === "b")[0]), text(one("made-counts", kids(b)))];
const rowsOf = (b: Found) => all("made-row", kids(b));
const buttons = (b: Found) => findAll(kids(one("made-foot", kids(b))!), (f) => f.type === "button");

beforeEach(async () => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
  vi.resetModules();
  insts.clear();
  h.effects.length = 0;
  tree = null;
  a.cards = []; a.boards = 0; a.boardsOn = [];
  M = await import("./ChatMessage");
  C = await import("../../lib/chat");
});
afterEach(() => {
  for (const inst of insts.values()) unmount(inst);
  vi.useRealTimers();
});

describe("a summary of the boards in the chat", () => {
  it("is the Chief's line and under it one block per project, the most rows first, with no answer row or tool card", async () => {
    const g = groupOf(summary(NOW));
    expect(g.summary).toBe(true);
    await show(() => <M.MessageGroup g={g} />);
    expect(all("md").map(text)).toEqual([`What moved on the boards since ${hhmm(NOW - 45 * 60_000)}.`]);
    expect(blocks().map((b) => b.props["aria-label"])).toEqual(["What moved in Hersir trimmed", "What moved in Gizai"]);
    expect(blocks().every((b) => (b.props.className as string).split(" ").includes("made-block")), "in the look of the cards made block").toBe(true);
    expect([all("tool-card").length, all("answer-foot").length, all("summary-more").length]).toEqual([0, 0, 0]);
  });

  it("heads each block with the project's dot, name and, quieter, its counts, leaving out the parts that are 0", async () => {
    await show(() => <M.MessageGroup g={groupOf(summary(NOW))} />);
    const [ht, ga] = blocks();
    expect(head(ht!)).toEqual(["Hersir trimmed", "2 running · 1 waits for you · 1 on hold · 4 finished"]);
    expect(head(ga!)).toEqual(["Gizai", "1 on hold"]);
    expect((one("summary-dot", kids(ht!))!.props.style as { background?: string }).background).toBe("#4f8cff");
    expect(one("summary-dot", kids(ga!))!.props.style).toBeUndefined();
  });

  it("numbers the rows: id, title, the agent's badge for a running card, and a chip of the column, Waits for you or On hold", async () => {
    await show(() => <M.MessageGroup g={groupOf(summary(NOW))} />);
    const rows = rowsOf(blocks()[0]!);
    expect(rows).toHaveLength(6);
    expect(rows.map((x) => [text(one("made-n", kids(x))), text(one("id", kids(x))), text(one("made-title", kids(x))), text(one("badge", kids(x)))])).toEqual([
      ["1", "HT-1", "Card 1 of HT", "In progress"], ["2", "HT-2", "Card 2 of HT", "Testing"], ["3", "HT-3", "Card 3 of HT", "Waits for you"],
      ["4", "HT-4", "Card 4 of HT", "On hold"], ["5", "HT-5", "Card 5 of HT", "Deploy"], ["6", "HT-6", "Card 6 of HT", "Done"]]);
    expect(rows.map((x) => one("badge", kids(x))!.props.className)).toEqual(["badge info", "badge info", "badge needs", "badge warn", "badge", "badge"]);
    // the agent's badge only on a running card
    expect(rows.map((x) => one("avatar", kids(x))?.props.title ?? null)).toEqual(["Backend Agent", "QA Agent", null, null, null, null]);
    expect(rows.map((x) => one("avatar", kids(x))?.props.className ?? null).slice(0, 2)).toEqual(["avatar agent sm", "avatar agent sm"]);
  });

  it("a row opens its card beside the chat", async () => {
    await show(() => <M.MessageGroup g={groupOf(summary(NOW))} />);
    await click(rowsOf(blocks()[0]!)[2]!);
    expect(a.cards).toEqual(["HT-3"]);
    await click(rowsOf(blocks()[1]!)[0]!);
    expect(a.cards).toEqual(["HT-3", "GA-1"]);
  });

  it("shows the first 6 rows, then Show all 8; Show fewer once open; a block of fewer rows has neither", async () => {
    await show(() => <M.MessageGroup g={groupOf(summary(NOW))} />);
    const all8 = buttons(blocks()[0]!)[0]!;
    expect([textOf(kids(all8)), all8.props["aria-expanded"]]).toEqual(["Show all 8", false]);
    await click(all8);
    expect(rowsOf(blocks()[0]!).map((x) => text(one("made-n", kids(x))))).toEqual(["1", "2", "3", "4", "5", "6", "7", "8"]);
    const fewer = buttons(blocks()[0]!)[0]!;
    expect([textOf(kids(fewer)), fewer.props["aria-expanded"]]).toEqual(["Show fewer", true]);
    await click(fewer);
    expect(rowsOf(blocks()[0]!)).toHaveLength(6);
    // Gizai's one row: only Open on the board
    expect(buttons(blocks()[1]!).map((b) => textOf(kids(b)))).toEqual(["Open on the board"]);
  });

  it("ends each block with Open on the board, for that project's board", async () => {
    await show(() => <M.MessageGroup g={groupOf(summary(NOW))} />);
    const open = buttons(blocks()[1]!).find((b) => textOf(kids(b)) === "Open on the board")!;
    await click(open);
    expect(a.boardsOn).toEqual([["main", "p-ga"]]);
    await click(buttons(blocks()[0]!).find((b) => textOf(kids(b)) === "Open on the board")!);
    expect(a.boardsOn).toEqual([["main", "p-ga"], ["main", "p-ht"]]);
    expect(a.boards).toBe(0);
  });

  it("names the projects it left out under the blocks: and 2 more projects: AB, CD", async () => {
    await show(() => <M.MessageGroup g={groupOf(summary(NOW, { more: ["AB", "CD"] }))} />);
    expect(all("summary-more").map(text)).toEqual(["and 2 more projects: AB, CD"]);
  });

  it("a summary without rows shows the Chief's line alone", async () => {
    await show(() => <M.MessageGroup g={groupOf(summary(NOW, { projects: [] }))} />);
    expect(all("md").map(text)).toEqual([`What moved on the boards since ${hhmm(NOW - 45 * 60_000)}.`]);
    expect(blocks()).toHaveLength(0);
  });
});

describe("the boards as they were then", () => {
  it("a new summary's foot shows its time; once it is ten minutes old, 'then' beside it, while it is on screen", async () => {
    await show(() => <M.MessageGroup g={groupOf(summary(NOW))} />);
    const at = () => one("made-at-once", kids(blocks()[0]!))!;
    expect([text(at()), at().props.title]).toEqual([hhmm(NOW), undefined]);
    await vi.advanceTimersByTimeAsync(9 * 60_000);
    render();
    expect(text(at())).toBe(hhmm(NOW));
    await vi.advanceTimersByTimeAsync(2 * 60_000);
    render();
    await settle();
    expect([text(at()), at().props.title]).toEqual([`${hhmm(NOW)} then`, `As it was at ${hhmm(NOW)}`]);
    // every block of the summary says it
    expect(text(one("made-at-once", kids(blocks()[1]!)))).toBe(`${hhmm(NOW)} then`);
  });

  it("an hour-old summary says 'then' at once and keeps the rows it was saved with", async () => {
    const old = NOW - 60 * 60_000;
    await show(() => <M.MessageGroup g={groupOf(summary(old))} />);
    expect(text(one("made-at-once", kids(blocks()[0]!)))).toBe(`${hhmm(old)} then`);
    expect(head(blocks()[0]!)[1]).toBe("2 running · 1 waits for you · 1 on hold · 4 finished");
  });
});
