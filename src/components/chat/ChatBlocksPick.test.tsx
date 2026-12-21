// HT-23 QA: the line under the answer for cards made from a request on another model (components/chat/ChatBlocks.tsx,
// CardsMade, placed by ChatMessage.tsx). One card made with a pick is a line of its own: "SITE-51 made in website ·
// Pricing page with three plans · Opus 5.5 · High, this card only", its id opening the card beside the chat. Two or three
// end their line with "…, these cards only"; a block of more says it in its quieter head. A card made without a pick shows
// as before (one card: a tool card; two or three: the line without a pick), also when it comes in the same answer as one
// with a pick. The hook runtime is ChatBlocks.test.tsx's (no DOM); the model names come from Claude Code's list (mocked
// useModels), the api, the side island and the opener are recorded.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import type { ChatMessage, LiveRun, PullRow, Task } from "../../types";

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
  // no provider here: a context gives its default (ChatMessage's MessageActions: none, so no Reply or Edit)
  const useContext = ((ctx: { _currentValue?: unknown }) => (h.cur ? ctx._currentValue : R.useContext(ctx as never))) as typeof R.useContext;
  const hooks = { useState, useRef, useMemo, useCallback, useEffect, useLayoutEffect: useEffect, useSyncExternalStore, useContext };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});
vi.mock("react-dom", async (orig) => ({ ...(await orig<object>()), createPortal: (children: ReactNode) => children }));

// The api, faked: the cards as they are now, the live runs, the agents, the settings and the pull request rows; who asked
const a = vi.hoisted(() => ({
  tasks: new Map<string, Task>(), runs: [] as LiveRun[], agents: new Map<string, string>(), pulls: [] as PullRow[],
  taskAsks: [] as string[], pullAsks: [] as string[][], agentAsks: [] as string[],
  rowsChanged: new Set<(table: string) => void>(), opened: [] as string[], cards: [] as string[], boards: 0,
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const k of Object.keys(real)) if (typeof real[k] === "function") out[k] = () => new Promise(() => {});
  return {
    ...out,
    getTask: (id: string) => {
      a.taskAsks.push(id);
      const t = a.tasks.get(id);
      return t ? Promise.resolve({ ...t }) : Promise.reject("Not found");
    },
    getAgent: (id: string) => { a.agentAsks.push(id); return a.agents.has(id) ? Promise.resolve({ id, name: a.agents.get(id) }) : Promise.reject("gone"); },
    getSettings: () => Promise.resolve({ maxConcurrentRuns: 3 }),
    liveRuns: () => Promise.resolve([...a.runs]),
    onRunsChanged: () => Promise.resolve(() => {}),
    onRowsChanged: (f: (table: string) => void) => { a.rowsChanged.add(f); return Promise.resolve(() => { a.rowsChanged.delete(f); }); },
    pullRequestsFor: (ids: string[]) => { a.pullAsks.push(ids); return Promise.resolve(a.pulls.map((r) => ({ ...r }))); },
  };
});
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (u: string) => { a.opened.push(u); return Promise.resolve(); } }));
vi.mock("../../lib/chatSide", async (orig) => ({
  ...(await orig<object>()),
  openCardTab: (id: string) => { a.cards.push(id); },
  openBoardTab: () => { a.boards++; },
}));
// the window is shown: a change to the cards asks at once
vi.mock("../../lib/windowFocus", async (orig) => ({ ...(await orig<object>()), whenShown: (fn: () => void) => ({ run: fn, stop: () => {} }) }));
// the Chief's text as it is (react-markdown needs no DOM, but its parts aren't what these tests are about), no row of buttons
vi.mock("../MarkdownView", () => ({ MarkdownView: ({ md }: { md: string }) => <div className="md">{md}</div>, LinkedText: ({ text }: { text: string }) => <>{text}</> }));
vi.mock("./AnswerRow", () => ({ AnswerRow: () => null, FileLinksIn: ({ children }: { children: React.ReactNode }) => children }));
// Diffstat's count, as lib/changes.ts has it (that module loads CodeMirror's merge view, which needs a DOM)
vi.mock("../../lib/changes", () => ({ count: (n: number) => n.toLocaleString("en-GB") }));

const store = new Map<string, string>();
vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, String(v)); }, removeItem: (k: string) => { store.delete(k); } });
vi.stubGlobal("window", Object.assign(new EventTarget(), { innerWidth: 1280, innerHeight: 720 }));
vi.stubGlobal("document", { body: {}, addEventListener: () => {}, removeEventListener: () => {} });

let B: typeof import("./ChatBlocks");
let M: typeof import("./ChatMessage");

// ---- the hook runtime (AnswerRow.test.tsx's) ----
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
  await settle();
}


// Claude Code's model list, as the fixtures have it: "opus" is Opus 5.5 today
const listed = vi.hoisted(() => ({ models: [] as unknown[] }));
vi.mock("../../lib/modelList", () => ({ useModels: (_cli: string, on: boolean) => (on ? listed.models : null) }));
const E = ["low", "medium", "high", "xhigh", "max"];
listed.models = [
  { value: "default", resolvedModel: "claude-opus-5-5", displayName: "Default (recommended)", description: "Use the default model (currently Opus 5.5)", supportsEffort: true, effortLevels: E },
  { value: "opus", resolvedModel: "claude-opus-5-5", displayName: "Opus", description: "Opus 5.5 · Best for everyday, complex tasks", supportsEffort: true, effortLevels: E },
];

// ---- the cards ----
const OPUS_HIGH = { cli: "claude_code", model: "opus", effort: "high" };
let n = 0;
const msg = (role: string, more: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id: `m${++n}`, threadId: "c1", role, bodyMd: role === "tool" ? "Called create_task" : "", createdAt: n, authorName: "SITE Coordinator", ...more });
const said = (md: string) => msg("agent", { bodyMd: md });
/** A create_task row as `task_done` answers it, with the card's own pick when it has one. */
const made = (identifier: string, title: string, runsOn?: unknown, project = "website") => {
  const task: Record<string, unknown> = { id: `id-${identifier}`, identifier, title, column: "Backlog", ...(runsOn ? { runs_on: runsOn } : {}) };
  return msg("tool", { toolName: "mcp__hersir__create_task",
    tool: { input: { title, project }, result: JSON.stringify({ ok: true, done: "created", task }), isError: false } });
};
const known = (identifier: string, title: string, projectName = "website") =>
  a.tasks.set(`id-${identifier}`, { id: `id-${identifier}`, identifier, title, stateName: "Backlog", stateCategory: "backlog", projectName } as Task);
const group = (items: ChatMessage[]) => ({ side: "agent" as const, key: items[0]!.id, at: 0, author: "SITE Coordinator", items });
let L: typeof import("../../lib/chatBlocks");
const cardsOf = (items: ChatMessage[]) => items.map((m) => L.madeCard(m)!);

beforeEach(async () => {
  vi.useFakeTimers();
  vi.resetModules();
  insts.clear();
  h.effects.length = 0;
  tree = null;
  a.tasks.clear(); a.runs = []; a.agents.clear(); a.pulls = [];
  a.taskAsks = []; a.pullAsks = []; a.agentAsks = []; a.rowsChanged.clear(); a.opened = []; a.cards = []; a.boards = 0;
  B = await import("./ChatBlocks");
  M = await import("./ChatMessage");
  L = await import("../../lib/chatBlocks");
});
afterEach(() => {
  for (const inst of insts.values()) unmount(inst);
  vi.useRealTimers();
});

describe("one card made with a pick (HT-23)", () => {
  it("is the line 'SITE-51 made in website · Pricing page with three plans · Opus 5.5 · High, this card only'", async () => {
    known("SITE-51", "Pricing page with three plans");
    await show(() => <B.CardsMade cards={cardsOf([made("SITE-51", "Pricing page with three plans", OPUS_HIGH)])} />);
    const line = one("made-line")!;
    expect(line.props.className).toBe("tool-card ok made-line");
    expect(text(one("tc-row", kids(line)))).toBe("SITE-51 made in website·Pricing page with three plans·Opus 5.5 · High, this card only");
    expect(text(one("made-pick"))).toBe("Opus 5.5 · High, this card only");
    // its id opens the card beside the chat
    expect(all("made-id").map(text)).toEqual(["SITE-51"]);
    await click(one("made-id")!);
    expect(a.cards).toEqual(["SITE-51"]);
  });

  it("names the project and the title as the Chief gave them until the card is known", async () => {
    await show(() => <B.CardsMade cards={cardsOf([made("SITE-51", "Pricing page with three plans", OPUS_HIGH)])} />);
    expect(text(one("tc-row"))).toBe("SITE-51 made in website·Pricing page with three plans·Opus 5.5 · High, this card only");
  });

  it("shows under the answer as that line, not as a tool card", async () => {
    known("SITE-51", "Pricing page with three plans");
    await show(() => <M.MessageGroup g={group([said("Made SITE-51."), made("SITE-51", "Pricing page with three plans", OPUS_HIGH)])} />);
    expect(all("made-line")).toHaveLength(1);
    expect(text(one("made-pick"))).toBe("Opus 5.5 · High, this card only");
  });
});

describe("more cards made with a pick", () => {
  it("two or three: one line ending '…, these cards only'", async () => {
    await show(() => <B.CardsMade cards={cardsOf([made("SITE-51", "Pricing page", OPUS_HIGH), made("SITE-52", "FAQ", OPUS_HIGH)])} />);
    expect(text(one("tc-row"))).toBe("2 cards made in website·SITE-51, SITE-52·Opus 5.5 · High, these cards only");
  });

  it("four or more: the block's quieter head says it", async () => {
    const ids = ["SITE-1", "SITE-2", "SITE-3", "SITE-4"];
    await show(() => <B.CardsMade cards={cardsOf(ids.map((id) => made(id, `Title of ${id}`, OPUS_HIGH)))} />);
    expect(all("made-line")).toHaveLength(0);
    expect(one("made-block")!.props["aria-label"]).toBe("4 cards made in website");
    expect(all("made-pick").map(text)).toEqual(["Opus 5.5 · High, these cards only"]);
  });
});

describe("cards made without a pick", () => {
  it("show as before: no pick on the line", async () => {
    await show(() => <B.CardsMade cards={cardsOf([made("WEB-7", "Checkout", undefined, "shop"), made("WEB-8", "Cart", undefined, "shop")])} />);
    expect(text(one("tc-row"))).toBe("2 cards made in shop·WEB-7, WEB-8");
    expect(all("made-pick")).toHaveLength(0);
  });

  it("another project's card in the same answer stays a tool card, without the pick", async () => {
    // drawn while the answer is written: a written one folds its steps into one line (ChatFigmaLook.test.tsx)
    known("SITE-51", "Pricing page with three plans");
    await show(() => <M.MessageGroup g={group([said("Made both."), made("SITE-51", "Pricing page with three plans", OPUS_HIGH),
      made("WEB-7", "Checkout", undefined, "shop")])} live={<i />} />);
    expect(all("made-line")).toHaveLength(1);
    expect(all("made-pick").map(text)).toEqual(["Opus 5.5 · High, this card only"]);
    expect(all("tool-card").filter((f) => !cls("made-line")(f))).toHaveLength(1);
  });
});
