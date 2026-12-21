// HT-29 QA: the two blocks under a Chief answer (components/chat/ChatBlocks.tsx, placed by ChatMessage.tsx; Figma frames 01
// and 24, and the sheet "Pull request card · states"). Cards made: an answer that makes 24 cards shows one block, not 24
// tool cards: its head "24 cards made in shop-web" with "3 running · 3 in To do · 18 in Backlog", six rows (order, id, title,
// the agent's badge while it runs, "after …", its column now as a chip), Show all 24, "3 run at once" and Open on the board;
// a card's column follows the card after a change to the tasks; two or three cards are one line whose ids open the card.
// Pull requests: a row per pull request of the cards the answer links, asked with pullRequestsFor in the answer's order:
// title and #number, under it the card, "branch → base", the checks or QA's verdict, +lines −lines and files (HT-40), at the right the state as a chip and an arrow
// (a merged one shows Merged, also once it merges while the chat is open), at most five, then "and N more". The row opens
// the card beside the chat, its number the pull request. There is no DOM here, so the small hook runtime of
// AnswerRow.test.tsx stands in for React; the api, the side island and the opener are recorded.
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
/** A change to a table, as Hersir tells the window. */
async function changed(table: string) {
  for (const f of [...a.rowsChanged]) f(table);
  await settle();
}

// ---- the cards ----
let n = 0;
const msg = (role: string, more: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id: `m${++n}`, threadId: "c1", role, bodyMd: role === "tool" ? "Called create_task" : "", createdAt: n, authorName: "Chief", ...more });
const said = (md: string) => msg("agent", { bodyMd: md });
const made = (identifier: string, more: { column?: string; buildsOn?: string[]; project?: string } = {}) => {
  const task: Record<string, unknown> = { id: `id-${identifier}`, identifier, title: `Title of ${identifier}`, column: more.column ?? "Backlog" };
  if (more.buildsOn) task.builds_on = more.buildsOn;
  return msg("tool", { toolName: "mcp__hersir__create_task",
    tool: { input: { title: task.title, project: more.project }, result: JSON.stringify({ ok: true, done: "made", task }), isError: false } });
};
const cardsOf = (items: ChatMessage[]) => B && (items.map((m) => {
  const t = JSON.parse((m.tool as { result: string }).result).task;
  return { id: t.id, identifier: t.identifier, title: t.title, column: t.column, buildsOn: t.builds_on ?? [], project: (m.tool as { input: { project?: string } }).input.project };
}));
const known = (identifier: string, stateName: string, stateCategory: string, projectName = "shop-web") =>
  a.tasks.set(`id-${identifier}`, { id: `id-${identifier}`, identifier, title: `Title of ${identifier}`, stateName, stateCategory, projectName } as Task);
const WEB = Array.from({ length: 24 }, (_, i) => `WEB-${41 + i}`);

const pull = (identifier: string, more: Partial<PullRow> = {}): PullRow => ({
  taskId: `id-${identifier}`, identifier, title: `Pull request of ${identifier}`, url: `https://github.com/acme/shop/pull/${200 + Number(identifier.split("-")[1])}`,
  number: 200 + Number(identifier.split("-")[1]), provider: "github", branch: `hersir/${identifier.toLowerCase()}`, base: "main", state: "open",
  checks: "passed", conflicts: null, qa: "passed", additions: 10, deletions: 2, files: 3, ...more,
});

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
});
afterEach(() => {
  for (const inst of insts.values()) unmount(inst);
  vi.useRealTimers();
});

describe("cards made: an answer that makes 24 cards", () => {
  const answer = () => [said("I'll make the cards for the shop."), ...WEB.map((id, i) => made(id, { project: "shop-web", buildsOn: i === 3 ? ["WEB-52", "WEB-54"] : undefined })), said("All 24 are on the board.")];
  const group = (items: ChatMessage[]) => ({ side: "agent" as const, key: items[0]!.id, at: 0, author: "Chief", items });

  beforeEach(() => {
    WEB.forEach((id, i) => known(id, i < 6 ? "To do" : "Backlog", i < 6 ? "ready" : "backlog"));
    a.runs = WEB.slice(0, 3).map((id, i) => ({ runId: `r${i}`, taskId: `id-${id}`, agentId: "a-fe" }));
    a.agents.set("a-fe", "Frontend Agent");
  });

  it("shows one block under the answer, not 24 tool cards", async () => {
    await show(() => <M.MessageGroup g={group(answer())} />);
    expect(all("made-block")).toHaveLength(1);
    expect(all("tool-card")).toHaveLength(0);
    expect(all("chat-msg").map(text)).toEqual(["I'll make the cards for the shop.", "All 24 are on the board."]);
  });

  it("heads it '24 cards made in shop-web' with, quieter, '3 running · 3 in To do · 18 in Backlog'", async () => {
    await show(() => <B.CardsMade cards={cardsOf(answer().slice(1, 25))} />);
    const block = one("made-block")!;
    expect(block.props["aria-label"]).toBe("24 cards made in shop-web");
    expect(text(one("made-head"))).toBe("24 cards made in shop-web3 running · 3 in To do · 18 in Backlog");
    expect(text(one("made-counts"))).toBe("3 running · 3 in To do · 18 in Backlog");
  });

  it("shows six rows: order, id, title, the agent's badge while it runs, what it builds on, and its column as a chip", async () => {
    await show(() => <B.CardsMade cards={cardsOf(answer().slice(1, 25))} />);
    const rows = all("made-row");
    expect(rows).toHaveLength(6);
    expect(rows.map((r) => text(one("made-n", kids(r))))).toEqual(["1", "2", "3", "4", "5", "6"]);
    expect(rows.map((r) => text(one("id", kids(r))))).toEqual(WEB.slice(0, 6));
    expect(text(one("made-title", kids(rows[0]!)))).toBe("Title of WEB-41");
    // the first three run: the agent's badge (Avatar's span, named by its title) and a blue chip; the others have neither
    expect(rows.map((r) => all("avatar", kids(r)).map((av) => `${av.props.className} ${av.props.title}`).join())).toEqual([
      "avatar agent sm Frontend Agent", "avatar agent sm Frontend Agent", "avatar agent sm Frontend Agent", "", "", ""]);
    expect(rows.map((r) => one("badge", kids(r))!.props.className)).toEqual(["badge info", "badge info", "badge info", "badge", "badge", "badge"]);
    expect(rows.map((r) => text(one("badge", kids(r))))).toEqual(["To do", "To do", "To do", "To do", "To do", "To do"]);
    expect(rows.map((r) => text(one("made-after", kids(r))))).toEqual(["", "", "", "after WEB-52, WEB-54", "", ""]);
    expect(a.agentAsks).toEqual(["a-fe"]);
  });

  it("has a foot with Show all 24, '3 run at once' and Open on the board; Show all shows the 24 and then Show fewer", async () => {
    await show(() => <B.CardsMade cards={cardsOf(answer().slice(1, 25))} />);
    const foot = one("made-foot")!;
    expect(text(one("made-all", kids(foot)))).toBe("Show all 24");
    expect(text(one("made-at-once", kids(foot)))).toBe("3 run at once");
    const board = findAll(kids(foot), (f) => f.type === "button").find((b) => text(b) === "Open on the board")!;
    await click(board);
    expect(a.boards).toBe(1);
    await click(one("made-all")!);
    expect(all("made-row")).toHaveLength(24);
    expect(all("made-row").map((r) => text(one("id", kids(r))))).toEqual(WEB);
    expect(text(one("made-all"))).toBe("Show fewer");
    await click(one("made-all")!);
    expect(all("made-row")).toHaveLength(6);
  });

  it("opens a card beside the chat from its row", async () => {
    await show(() => <B.CardsMade cards={cardsOf(answer().slice(1, 25))} />);
    await click(all("made-row")[4]!);
    expect(a.cards).toEqual(["WEB-45"]);
  });

  it("follows a card that moves: its column and the head change after a change to the tasks", async () => {
    await show(() => <B.CardsMade cards={cardsOf(answer().slice(1, 25))} />);
    const chipOf = (i: number) => text(one("badge", kids(all("made-row")[i]!)));
    expect(chipOf(5)).toBe("To do");
    known("WEB-46", "Done", "done");
    await changed("chat_messages");
    expect(chipOf(5)).toBe("To do");
    await changed("tasks");
    expect(chipOf(5)).toBe("Done");
    expect(text(one("made-counts"))).toBe("3 running · 1 in Done · 2 in To do · 18 in Backlog");
  });

  it("asks for the cards again only after a change to the tasks", async () => {
    await show(() => <B.CardsMade cards={cardsOf(answer().slice(1, 25))} />);
    const asked = a.taskAsks.length;
    expect(asked).toBe(24);
    await changed("chat_messages");
    expect(a.taskAsks.length).toBe(asked);
    await changed("tasks");
    expect(a.taskAsks.length).toBe(asked + 24);
  });

  it("shows the column create_task said while a card isn't known, as for a card that is gone", async () => {
    a.tasks.clear();
    a.runs = [];
    await show(() => <B.CardsMade cards={cardsOf(answer().slice(1, 25))} />);
    expect(one("made-block")!.props["aria-label"]).toBe("24 cards made in shop-web");
    expect(all("made-row").map((r) => text(one("badge", kids(r))))).toEqual(Array(6).fill("Backlog"));
    expect(text(one("made-counts"))).toBe("24 in Backlog");
  });
});

describe("cards made: two or three cards", () => {
  it("are one line, '2 cards made in shop-api · API-41, API-42', whose ids open the card", async () => {
    known("API-41", "Backlog", "backlog", "shop-api");
    known("API-42", "Backlog", "backlog", "shop-api");
    await show(() => <B.CardsMade cards={cardsOf([made("API-41"), made("API-42")])} />);
    expect(all("made-block")).toHaveLength(0);
    const line = one("made-line")!;
    expect(line.props.className).toBe("tool-card ok made-line");
    expect(text(one("tc-row", kids(line)))).toBe("2 cards made in shop-api·API-41, API-42");
    await click(all("made-id")[1]!);
    expect(a.cards).toEqual(["API-42"]);
  });

  it("name the project as the Chief asked for it, else by the key, until the cards are known", async () => {
    await show(() => <B.CardsMade cards={cardsOf([made("API-41", { project: "Shop API" }), made("API-42"), made("API-43")])} />);
    expect(text(one("tc-verb"))).toBe("3 cards made in Shop API");
    insts.clear();
    await show(() => <B.CardsMade cards={cardsOf([made("API-41"), made("API-42")])} />);
    expect(text(one("tc-verb"))).toBe("2 cards made in API");
  });

  it("four cards make the block", async () => {
    await show(() => <B.CardsMade cards={cardsOf(["API-1", "API-2", "API-3", "API-4"].map((id) => made(id, { project: "shop-api" })))} />);
    expect(all("made-line")).toHaveLength(0);
    expect(one("made-block")!.props["aria-label"]).toBe("4 cards made in shop-api");
    expect(all("made-row")).toHaveLength(4);
    expect(all("made-all")).toHaveLength(0);
  });
});

describe("pull request rows", () => {
  it("are asked for the cards the answer links, in its order, and show nothing while none has a pull request", async () => {
    await show(() => <B.PullRows cards={["API-41", "API-42"]} />);
    expect(a.pullAsks).toEqual([["API-41", "API-42"]]);
    expect(tree).toBeNull();
  });

  // HT-40 (Figma frame 01): the lines and files moved from the right into the facts under the title; at the right the state's
  // chip and an arrow.
  it("show the title and #number, under it the card, 'branch → base', QA passed, +lines −lines and files, then the state as a chip and an arrow", async () => {
    a.pulls = [pull("API-12", { title: "Retry webhook deliveries with back-off", number: 212, url: "https://github.com/acme/shop/pull/212",
      branch: "hersir/retry-webhooks", additions: 182, deletions: 40, files: 6 })];
    await show(() => <B.PullRows cards={["API-12"]} />);
    const row = one("pr-row")!;
    expect(text(one("pr-title", kids(row)))).toBe("Retry webhook deliveries with back-off");
    expect(text(one("pr-num", kids(row)))).toBe("#212");
    const sub = one("pr-sub", kids(row))!;
    expect(text(sub)).toBe("API-12hersir/retry-webhooks → mainQA passed+182−406 files");
    const firstClass = (f: Found) => String(f.props.className).split(" ")[0];
    const facts = findAll(kids(sub), (f) => typeof f.props.className === "string").map(firstClass)
      .filter((c) => ["id", "pr-branch", "pr-standing", "diffstat", "pr-files"].includes(c));
    expect(facts).toEqual(["id", "pr-branch", "pr-standing", "diffstat", "pr-files"]);
    expect(text(one("diffstat", kids(sub)))).toBe("+182−40");
    expect(text(one("pr-files", kids(sub)))).toBe("6 files");
    // at the right: the chip, then the arrow, and nothing else
    const end = one("pr-end", kids(row))!;
    expect(findAll(kids(end), (f) => typeof f.props.className === "string").map(firstClass)).toEqual(["badge", "icon"]);
    expect(one("badge", kids(end))!.props.className).toBe("badge info");
    expect(text(one("badge", kids(end)))).toBe("Open");
    expect(one("pr-go", kids(end))!.props.className).toBe("icon pr-go");
    expect(one("pr-go", kids(end))!.props["aria-hidden"]).toBe(true);
    expect(one("diffstat", kids(end))).toBeUndefined();
    expect(one("pr-files", kids(end))).toBeUndefined();
  });

  it("leave out the lines and files they don't know, and keep the chip and the arrow", async () => {
    a.pulls = [pull("API-13", { additions: null, deletions: null, files: null })];
    await show(() => <B.PullRows cards={["API-13"]} />);
    const row = one("pr-row")!;
    expect(one("diffstat", kids(row))).toBeUndefined();
    expect(one("pr-files", kids(row))).toBeUndefined();
    expect(text(one("badge", kids(row)))).toBe("Open");
    expect(one("pr-go", kids(row))).toBeDefined();
  });

  it("show each state of the sheet: Open, Checks running, Checks failed, Merged, Draft (and Closed)", async () => {
    a.pulls = [pull("API-1"), pull("API-2", { checks: "running" }), pull("API-3", { checks: "failed" }), pull("API-4", { state: "merged", checks: "running" }),
      pull("API-5", { state: "draft", qa: null, checks: null })];
    await show(() => <B.PullRows cards={a.pulls.map((p) => p.identifier)} />);
    const rows = all("pr-row");
    expect(rows.map((r) => r.props.className)).toEqual(["pr-row open", "pr-row open", "pr-row open", "pr-row merged", "pr-row draft"]);
    expect(rows.map((r) => text(one("badge", kids(r))))).toEqual(["Open", "Open", "Open", "Merged", "Draft"]);
    expect(rows.map((r) => text(one("pr-standing", kids(r))))).toEqual(["QA passed", "Checks running", "Checks failed", "QA passed", ""]);
    a.pulls = [pull("API-6", { state: "closed", qa: "failed" })];
    insts.clear();
    await show(() => <B.PullRows cards={["API-6"]} />);
    expect(text(one("badge"))).toBe("Closed");
    expect(one("badge")!.props.className).toBe("badge fail");
  });

  it("show a merged pull request as Merged, in the green chip, also once it merges while the chat is open", async () => {
    a.pulls = [pull("API-12")];
    await show(() => <B.PullRows cards={["API-12"]} />);
    expect(text(one("badge"))).toBe("Open");
    a.pulls = [pull("API-12", { state: "merged" })];
    await changed("tasks");
    expect(text(one("badge"))).toBe("Merged");
    expect(one("badge")!.props.className).toBe("badge ok");
    expect(one("pr-row")!.props.className).toBe("pr-row merged");
    expect(a.pullAsks).toEqual([["API-12"], ["API-12"]]);
  });

  it("leave out the lines and files GitHub didn't give (a Bitbucket pull request)", async () => {
    a.pulls = [pull("API-7", { additions: null, deletions: null, files: null, checks: null, url: "https://bitbucket.org/acme/shop/pull-requests/7", number: 7 })];
    await show(() => <B.PullRows cards={["API-7"]} />);
    expect(all("diffstat")).toHaveLength(0);
    expect(all("pr-files")).toHaveLength(0);
    expect(text(one("pr-num"))).toBe("#7");
  });

  it("open the card beside the chat from the row and its title, and the pull request from its number", async () => {
    a.pulls = [pull("API-12", { number: 212, url: "https://github.com/acme/shop/pull/212" })];
    await show(() => <B.PullRows cards={["API-12"]} />);
    await click(one("pr-num")!);
    expect(a.opened).toEqual(["https://github.com/acme/shop/pull/212"]);
    expect(a.cards).toEqual([]);
    await click(one("pr-title")!);
    await click(one("pr-row")!);
    expect(a.cards).toEqual(["API-12", "API-12"]);
    expect(a.opened).toHaveLength(1);
  });

  it("show at most five, then 'and 2 more', which shows the rest", async () => {
    a.pulls = Array.from({ length: 7 }, (_, i) => pull(`API-${i + 1}`));
    await show(() => <B.PullRows cards={a.pulls.map((p) => p.identifier)} />);
    expect(all("pr-row")).toHaveLength(5);
    expect(text(one("pr-more"))).toBe("and 2 more");
    await click(one("pr-more")!);
    expect(all("pr-row")).toHaveLength(7);
    expect(all("pr-more")).toHaveLength(0);
  });

  it("sit under a Chief answer that links cards with task chips, asked with those cards; none without a chip", async () => {
    a.pulls = [pull("API-12", { state: "merged" })];
    const g = (items: ChatMessage[]) => ({ side: "agent" as const, key: items[0]!.id, at: 0, author: "Chief", items });
    await show(() => <M.MessageGroup g={g([said("[API-12](hersir:task/API-12) is merged and [API-14](hersir:task/API-14) waits."), said("Also [api-12](hersir:task/api-12).")])} />);
    expect(a.pullAsks).toEqual([["API-12", "API-14"]]);
    expect(text(one("badge", kids(one("pr-row")!)))).toBe("Merged");
    a.pullAsks = [];
    insts.clear();
    await show(() => <M.MessageGroup g={g([said("Nothing linked here, only API-12 in words.")])} />);
    expect(a.pullAsks).toEqual([]);
    expect(all("pr-rows")).toHaveLength(0);
  });
});

// HT-40 QA (Figma frame 01): the chat's blocks are quiet cards: --raised, a 1px --line-2 around, radius 14, rows split by a
// 1px --line. A pull request row: the icon in a 32 square (radius 8, --success on --success-soft), the title in --text with
// its number in --text-3, the branch in mono --text-3, QA's verdict with its check in --text-2, +lines in --success and
// −lines in --danger, the Open chip (--success on --success-soft, radius 999) and the arrow in --text-3. The style sheet is
// read from disk (vitest hands a .css import back empty); node:fs comes in through a computed specifier.
describe("the blocks' look (HT-40)", async () => {
  const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
  const css: string = fs.readFileSync(new URL("../../styles/components.css", import.meta.url), "utf8");
  const tokens: string = fs.readFileSync(new URL("../../styles/tokens.css", import.meta.url), "utf8");
  /** The declarations for exactly `selector` (also in a list of selectors), merged in the sheet's order. */
  const decl = (selector: string): Map<string, string> => {
    const out = new Map<string, string>();
    for (const m of css.replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      if (!(m[1] ?? "").split(",").some((s) => s.trim().replace(/\s+/g, " ") === selector)) continue;
      for (const d of (m[2] ?? "").split(";")) {
        const [k, ...v] = d.split(":");
        if (v.length) out.set((k ?? "").trim(), v.join(":").trim().replace(/\s+/g, " "));
      }
    }
    if (!out.size) throw new Error(`no ${selector} in components.css`);
    return out;
  };

  it("make each block --raised with a 1px --line-2 around it and radius 14", () => {
    expect(tokens).toMatch(/--radius-xl: 14px;/);
    for (const block of [".made-block", ".pr-rows ul", ".progress-block", ".waiting-block"]) {
      const d = decl(block);
      expect([block, d.get("border"), d.get("border-radius"), d.get("background")]).toEqual([block, "1px solid var(--line-2)", "var(--radius-xl)", "var(--raised)"]);
    }
  });

  it("split the rows by a 1px --line", () => {
    expect(decl(".pr-row + .pr-row").get("border-top")).toBe("1px solid var(--line)");
    expect(decl(".made-head").get("border-bottom")).toBe("1px solid var(--line)");
    expect(decl(".made-rows li + li").get("border-top")).toBe("1px solid var(--line)");
    expect(decl(".made-foot").get("border-top")).toBe("1px solid var(--line)");
    expect(decl(".pg-rows").get("border-top")).toBe("1px solid var(--line)");
    expect(decl(".pg-foot").get("border-top")).toBe("1px solid var(--line)");
  });

  it("give a pull request row Figma's parts in their colours", () => {
    const icon = decl(".pr-icon");
    expect([icon.get("width"), icon.get("height"), icon.get("border-radius"), icon.get("background"), icon.get("color")])
      .toEqual(["32px", "32px", "8px", "var(--success-soft)", "var(--success)"]);
    expect(decl(".pr-title").get("color")).toBe("var(--text)");
    expect(decl(".pr-num").get("color")).toBe("var(--text-3)");
    expect(decl(".pr-sub").get("color")).toBe("var(--text-3)");
    expect(decl(".pr-branch").get("font-family")).toBe("var(--font-mono)");
    expect(decl(".pr-branch").has("color")).toBe(false);
    // QA passed and its check in --text-2 (no colour of the check's own); a failed check stays red
    expect(decl(".pr-standing").get("color")).toBe("var(--text-2)");
    expect(css).not.toMatch(/\n\.pr-standing\.passed \.icon/);
    expect(decl(".pr-standing.failed").get("color")).toBe("var(--danger)");
    expect(decl(".pr-sub > .diffstat .add").get("color")).toBe("var(--success)");
    expect(decl(".pr-sub > .diffstat .del").get("color")).toBe("var(--danger)");
    const chip = decl(".pr-row.open .pr-end .badge");
    expect([chip.get("background"), chip.get("color")]).toEqual(["var(--success-soft)", "var(--success)"]);
    expect(decl(".badge").get("border-radius")).toBe("var(--radius-pill)");
    expect(tokens).toMatch(/--radius-pill: 999px;/);
    expect(decl(".pr-go").get("color")).toBe("var(--text-3)");
  });

  it("have the colours they use in the light theme too, in its own values", () => {
    const light = tokens.slice(tokens.indexOf('[data-theme="light"]'));
    const block = light.slice(0, light.indexOf("}"));
    for (const v of ["--raised", "--line", "--line-2", "--text", "--text-2", "--text-3", "--success", "--success-soft", "--danger"]) expect(block).toMatch(new RegExp(`\\n\\s*${v}:`));
  });
});
