// HT-30 QA: a project's progress as a block under the Chief's answer (components/chat/ProgressBlock.tsx, placed by
// ChatMessage.tsx; Figma frame 27). A show_progress call that ended well shows as the block, not as a tool card: its head
// "shop-web", "working · 4 h 12 min", the CLI's badge, "Claude 2", "Opus 5.5 · High"; a strip with a part per column, as
// wide as its share (its parts add up to the project's open and done cards), with the legend Done 9, Review 1, Testing 2,
// In progress 3, To do 3, Backlog 6; a row per running card (agent, id, title, newest step, time) that opens the card
// beside the chat; the foot "3.4M tokens today · QA sent 2 cards back · nothing waits for you" and Open on the board, which
// opens the board on that project. The block of an old answer keeps the numbers of its moment and says "then" beside its
// time, also once an answer on screen gets older than ten minutes. A call still running or refused stays a tool card.
// There is no DOM here, so the small hook runtime of ChatBlocks.test.tsx (AnswerRow.test.tsx's) stands in for React; the
// side island's openers are recorded.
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
  // no provider here: a context gives its default (ChatMessage's MessageActions: none, so no Reply or Edit)
  const useContext = ((ctx: { _currentValue?: unknown }) => (h.cur ? ctx._currentValue : R.useContext(ctx as never))) as typeof R.useContext;
  const hooks = { useState, useRef, useMemo, useCallback, useEffect, useLayoutEffect: useEffect, useSyncExternalStore, useContext };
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
let P: typeof import("./ProgressBlock");
let L: typeof import("../../lib/chatProgress");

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

// ---- frame 27 ----
const NOW = new Date("2026-12-12T14:30:00Z").getTime();
const FRAME = {
  project: { id: "p-web", key: "SHOP", name: "shop-web", color: "#2f9e6e" },
  state: "working", minutes: 252, cli: { kind: "claude_code", name: "Claude 2" }, model: "claude-opus-5-5", effort: "high",
  columns: [
    { name: "Done", category: "done", cards: 9 }, { name: "Review", category: "review", cards: 1 }, { name: "Testing", category: "testing", cards: 2 },
    { name: "In progress", category: "in_progress", cards: 3 }, { name: "To do", category: "ready", cards: 3 }, { name: "Backlog", category: "backlog", cards: 6 },
  ],
  open: 15, done: 9, running_count: 3,
  running: [
    { task: "SHOP-41", title: "Shipping options", column: "In progress", agent: "Frontend Agent", role: "frontend", step: "Edit: src/checkout/Shipping.tsx", minutes: 12 },
    { task: "SHOP-44", title: "Carrier rates", column: "In progress", agent: "Backend Agent", role: "backend", step: null, minutes: 75 },
    { task: "SHOP-38", title: "Coupons", column: "Testing", agent: "QA Agent", role: "qa", step: "Bash: npm test", minutes: 3 },
  ],
  tokens_today: 3_400_000, sent_back_today: 2, waiting: 0,
};

let n = 0;
const said = (md: string, at: number): ChatMessage => ({ id: `m${++n}`, threadId: "main", role: "agent", bodyMd: md, createdAt: at, authorName: "Chief" });
const progress = (result: Record<string, unknown>, at: number, more: Partial<ChatMessage> = {}): ChatMessage => ({
  id: `m${++n}`, threadId: "main", role: "tool", bodyMd: "Called show_progress", createdAt: at, authorName: "Chief", toolName: "mcp__hersir__show_progress",
  tool: { input: { project: "shop-web" }, result: JSON.stringify({ at, ...result }), isError: false }, ...more,
});
const group = (items: ChatMessage[]) => ({ side: "agent" as const, key: items[0]!.id, at: items[0]!.createdAt, author: "Chief", items });
const answer = (at: number, result: Record<string, unknown> = FRAME) =>
  group([said("I'll look at shop-web.", at), progress(result, at), said("Checkout is close: three cards run, QA sent two back today.", at)]);

beforeEach(async () => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
  vi.resetModules();
  insts.clear();
  h.effects.length = 0;
  tree = null;
  a.cards = []; a.boards = 0; a.boardsOn = [];
  M = await import("./ChatMessage");
  P = await import("./ProgressBlock");
  L = await import("../../lib/chatProgress");
});
afterEach(() => {
  for (const inst of insts.values()) unmount(inst);
  vi.useRealTimers();
});

describe("a show_progress call under the Chief's answer", () => {
  it("shows as one progress block between the answer's texts, not as a tool card", async () => {
    await show(() => <M.MessageGroup g={answer(NOW)} />);
    expect(all("progress-block")).toHaveLength(1);
    expect(all("tool-card")).toHaveLength(0);
    expect(all("chat-msg").map(text)).toEqual(["I'll look at shop-web.", "Checkout is close: three cards run, QA sent two back today."]);
    expect(one("progress-block")!.props["aria-label"]).toBe("Progress of shop-web");
  });

  it("heads it 'shop-web', 'working · 4 h 12 min', the CLI's badge, 'Claude 2', 'Opus 5.5 · High'", async () => {
    await show(() => <M.MessageGroup g={answer(NOW)} />);
    expect(text(one("pg-name"))).toBe("shop-web");
    expect(text(one("pg-state"))).toBe("working · 4 h 12 min");
    expect(one("pg-state")!.props.title).toBeUndefined();
    expect([text(one("pg-cli")), text(one("pg-account")), text(one("pg-model"))]).toEqual(["C", "Claude 2", "Opus 5.5 · High"]);
    expect((one("pg-project-dot")!.props.style as { background?: string }).background).toBe("#2f9e6e");
  });

  it("draws a strip with a part per column as wide as its share: the parts add up to the project's open and done cards", async () => {
    await show(() => <M.MessageGroup g={answer(NOW)} />);
    const parts = all("pg-part");
    const grow = parts.map((p) => (p.props.style as { flexGrow: number }).flexGrow);
    expect(grow).toEqual([9, 1, 2, 3, 3, 6]);
    expect(grow.reduce((s, x) => s + x, 0)).toBe(FRAME.open + FRAME.done);
    expect(parts.map((p) => (p.props.className as string).split(" ")[1])).toEqual(["st-done", "st-review", "st-testing", "st-in_progress", "st-ready", "st-backlog"]);
    expect(one("pg-strip")!.props["aria-label"]).toBe("Done 9, Review 1, Testing 2, In progress 3, To do 3, Backlog 6 of 24 cards");
    const legend = findAll(one("pg-legend")!.props.children as ReactNode, (f) => f.type === "li");
    expect(legend.map(text)).toEqual(["Done9", "Review1", "Testing2", "In progress3", "To do3", "Backlog6"]);
  });

  it("lists the running cards: the agent's badge, id and title, the newest step (else its column) and the time", async () => {
    await show(() => <M.MessageGroup g={answer(NOW)} />);
    const rows = all("pg-row");
    expect(rows.map((r) => [text(one("id", kids(r))), text(one("pg-title", kids(r))), text(one("pg-step", kids(r))), text(one("pg-time", kids(r)))])).toEqual([
      ["SHOP-41", "Shipping options", "Edit: src/checkout/Shipping.tsx", "12 min"],
      ["SHOP-44", "Carrier rates", "In progress", "1 h 15 min"],
      ["SHOP-38", "Coupons", "Bash: npm test", "3 min"],
    ]);
    // the agent's badge: an agent's avatar named after it
    expect(rows.map((r) => [one("avatar", kids(r))!.props.title, one("avatar", kids(r))!.props.className])).toEqual([
      ["Frontend Agent", "avatar agent sm"], ["Backend Agent", "avatar agent sm"], ["QA Agent", "avatar agent sm"]]);
    expect(all("pg-more")).toHaveLength(0);
    // a row opens its card beside the chat
    await click(rows[1]!);
    expect(a.cards).toEqual(["SHOP-44"]);
  });

  it("says how many more run than it lists", async () => {
    await show(() => <M.MessageGroup g={answer(NOW, { ...FRAME, running_count: 9 })} />);
    expect(text(one("pg-more"))).toBe("and 6 more running");
  });

  it("ends with '3.4M tokens today · QA sent 2 cards back · nothing waits for you' and Open on the board, on that project", async () => {
    await show(() => <M.MessageGroup g={answer(NOW)} />);
    expect(text(one("pg-foot-text"))).toBe("3.4M tokens today · QA sent 2 cards back · nothing waits for you");
    const open = findAll(one("pg-foot")!.props.children as ReactNode, (f) => f.type === "button")[0]!;
    expect(textOf(kids(open))).toBe("Open on the board");
    await click(open);
    expect(a.boardsOn).toEqual([["main", "p-web"]]);
    expect(a.boards).toBe(0);
  });

  it("a result from before the project's id was in it opens the chat's board", async () => {
    await show(() => <M.MessageGroup g={answer(NOW, { ...FRAME, project: { key: "SHOP", name: "shop-web" } })} />);
    await click(findAll(one("pg-foot")!.props.children as ReactNode, (f) => f.type === "button")[0]!);
    expect([a.boards, a.boardsOn]).toEqual([1, []]);
  });

  it("an idle project: 'idle', no CLI or model, no rows; a project without cards says so", async () => {
    await show(() => <M.MessageGroup g={answer(NOW, { ...FRAME, state: "idle", minutes: null, cli: null, model: null, effort: null, running: [], running_count: 0 })} />);
    expect(text(one("pg-state"))).toBe("idle");
    expect([all("pg-runs-on"), all("pg-rows"), all("pg-empty")].map((x) => x.length)).toEqual([0, 0, 0]);
    await show(() => <M.MessageGroup g={answer(NOW, { ...FRAME, state: "idle", minutes: null, columns: [], open: 0, done: 0, running: [], running_count: 0 })} />);
    expect(all("pg-strip")).toHaveLength(0);
    expect(text(one("pg-empty"))).toBe("No cards yet");
  });
});

describe("an old answer's block: the numbers of that moment, with 'then'", () => {
  it("an answer of an hour ago shows its own numbers with 'then' beside the time", async () => {
    const hourAgo = NOW - 60 * 60_000;
    await show(() => <M.MessageGroup g={answer(hourAgo)} />);
    expect(text(one("pg-state"))).toBe("working · 4 h 12 min then");
    const at = new Date(hourAgo).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
    expect(one("pg-state")!.props.title).toBe(`As it was at ${at}`);
    // its numbers are those it saved, not today's
    expect(all("pg-part").map((p) => (p.props.style as { flexGrow: number }).flexGrow)).toEqual([9, 1, 2, 3, 3, 6]);
    expect(text(one("pg-foot-text"))).toBe("3.4M tokens today · QA sent 2 cards back · nothing waits for you");
  });

  it("an idle one of yesterday reads 'idle then'", async () => {
    await show(() => <M.MessageGroup g={answer(NOW - 24 * 60 * 60_000, { ...FRAME, state: "idle", minutes: null, running: [], running_count: 0 })} />);
    expect(text(one("pg-state"))).toBe("idle then");
  });

  it("a new answer gets 'then' once it is older than ten minutes, while it is on screen", async () => {
    await show(() => <M.MessageGroup g={answer(NOW)} />);
    expect(text(one("pg-state"))).toBe("working · 4 h 12 min");
    await vi.advanceTimersByTimeAsync(9 * 60_000);
    render();
    expect(text(one("pg-state"))).toBe("working · 4 h 12 min");
    await vi.advanceTimersByTimeAsync(L.THEN_AFTER_MS);
    render();
    await settle();
    expect(text(one("pg-state"))).toBe("working · 4 h 12 min then");
  });

  it("the block alone: the numbers come only from the saved result", async () => {
    const p = L.progressOf(progress(FRAME, NOW - 30 * 60_000))!;
    await show(() => <P.ProgressBlock p={p} />);
    expect([text(one("pg-name")), text(one("pg-state")), text(one("pg-foot-text"))])
      .toEqual(["shop-web", "working · 4 h 12 min then", "3.4M tokens today · QA sent 2 cards back · nothing waits for you"]);
  });
});

describe("a call that didn't end well stays a tool card", () => {
  it("still running: 'Looked at the progress of shop-web', running", async () => {
    // drawn while the answer is written: a written one folds its steps into one line (ChatFigmaLook.test.tsx)
    await show(() => <M.MessageGroup g={group([progress(FRAME, NOW, { tool: { input: { project: "shop-web" } } })])} live={<i />} />);
    expect(all("progress-block")).toHaveLength(0);
    const card = one("tool-card")!;
    expect([card.props.className, text(one("tc-verb", kids(card))), text(one("tc-label", kids(card)))]).toEqual(["tool-card running", "Looked at the progress of", "shop-web"]);
  });

  it("refused: 'Couldn't look at the progress of nowhere'", async () => {
    await show(() => <M.MessageGroup g={group([progress(FRAME, NOW, { tool: { input: { project: "nowhere" }, result: "No project matches nowhere", isError: true } })])} />);
    expect(all("progress-block")).toHaveLength(0);
    expect([text(one("tc-verb")), text(one("tc-label"))]).toEqual(["Couldn't look at the progress of", "nowhere"]);
  });

  it("another server's show_progress is its tool card", async () => {
    // drawn while the answer is written: a written one folds its steps into one line (ChatFigmaLook.test.tsx)
    await show(() => <M.MessageGroup g={group([progress(FRAME, NOW, { toolName: "mcp__otus__show_progress" })])} live={<i />} />);
    expect([all("progress-block").length, all("tool-card").length]).toEqual([0, 1]);
  });
});
