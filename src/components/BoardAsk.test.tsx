// HT-31 QA: the Chief's text box at the bottom of the Tasks page (components/BoardAsk.tsx, Figma frame 23). Only with a
// Chief and not in the web app; + (links a project or a card, as @ does), the text with the placeholder "Ask the Chief about
// the board. @ names a project or a card", and Send. Enter sends the message to the main chat (mainChat, then sendChat on
// its id), once: a second Enter or a click on Send while it is on its way sends nothing. Then the main chat's Board tab
// opens on the project the page was on (the real lib/chatSide.ts; null for all projects) and the chat opens (#/chat). A
// send that fails says why, and the message can go again. With the Chief paused the box is greyed out and says so. The
// Markdown editor is a stub that keeps its props; the small hook runtime of ChatBoard.test.tsx stands in for React.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";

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

type Lead = { name: string; status: string } | null;
type Pending<T> = { promise: Promise<T>; resolve: (v: T) => void; reject: (e: unknown) => void };
const pending = <T,>(): Pending<T> => {
  let resolve!: (v: T) => void, reject!: (e: unknown) => void;
  const promise = new Promise<T>((y, n) => { resolve = y; reject = n; });
  return { promise, resolve, reject };
};
const a = vi.hoisted(() => ({
  lead: null as unknown, web: false, went: [] as unknown[], mains: 0, sends: [] as unknown[][], links: 0, focused: 0,
  mainAnswer: null as null | (() => Promise<unknown>), sendAnswer: null as null | (() => Promise<string>),
  editor: null as null | Record<string, unknown>,
  // the Markdown editor's code: how often it was loaded, and what its load waits for (null: nothing)
  loads: 0, gate: null as null | Promise<void>,
}));
vi.mock("../api", () => ({
  chatAgent: () => Promise.resolve(a.lead),
  mainChat: () => { a.mains += 1; return a.mainAnswer ? a.mainAnswer() : Promise.resolve({ id: "main" }); },
  sendChat: (...x: unknown[]) => { a.sends.push(x); return a.sendAnswer ? a.sendAnswer() : Promise.resolve(x[0] as string); },
}));
vi.mock("../lib/useData", async () => {
  const R = await import("react");
  return {
    onWrites: () => () => {},
    useData: <T,>(fetch: () => Promise<T>, deps: unknown[] = []) => {
      const [data, setData] = R.useState<T | null>(null);
      R.useEffect(() => { let on = true; fetch().then((d) => { if (on) setData(d); }); return () => { on = false; }; }, deps); // eslint-disable-line react-hooks/exhaustive-deps
      return { data, error: null, reload: () => {}, setData };
    },
  };
});
vi.mock("../lib/webApp", () => ({ isWebApp: () => a.web }));
vi.mock("../lib/terminals", async (orig) => ({ ...(await orig<object>()), terminalsNow: () => [], watchTerminals: () => () => {} }));
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: (r: unknown) => { a.went.push(r); } }));
// The Markdown editor's module, which BoardAsk loads with import(). Registered with vi.doMock in beforeEach, after
// vi.resetModules, so each test's first import loads it afresh (a.loads) and can be held (a.gate): vi.mock's result
// outlives vi.resetModules.
const editorModule = async () => {
  a.loads += 1;
  await a.gate;
  return { MarkdownEditor: (p: Record<string, unknown>) => {
    a.editor = p;
    const handle = p.handle as { current: unknown } | undefined;
    if (handle) handle.current = { focus: () => { a.focused += 1; }, clear: () => {}, startLink: () => { a.links += 1; }, goto: () => {} };
    return null;
  } };
};

let M: typeof import("./BoardAsk");
let S: typeof import("../lib/chatSide");

// ---- the hook runtime (ChatBoard.test.tsx's) ----
let root: () => ReactNode = () => null;
const insts = new Map<string, Inst>();
const unmount = (inst: Inst) => { for (const x of inst.slots) if ((x as EffectSlot)?.effect) (x as EffectSlot).cleanup?.(); };
function expand(node: ReactNode, path: string, seen: Set<string>): ReactNode {
  if (Array.isArray(node)) return node.map((n, i) => expand(n, `${path}.${(n as { key?: string | null })?.key ?? i}`, seen));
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
const one = (pred: (f: Found) => boolean) => findAll(tree, pred)[0];
const button = (label: string) => one((x) => x.type === "button" && x.props["aria-label"] === label);
const editor = () => a.editor as { placeholder: string; disabled: boolean; ariaLabel: string; toolbar: boolean; pickerUp: boolean;
  onChange: (v: string) => void; onEnter: (md: string) => void };
const alertText = () => { const f = one((x) => x.props.role === "alert"); return f ? textOf(f.props.children as ReactNode) : null; };
async function show(projectId: string | null = "p-kade") {
  root = () => <M.BoardAsk projectId={projectId} />;
  render();
  await settle();
}
/** Types the text into the box, as the editor's onChange does. */
const type = (text: string) => { editor().onChange(text); render(); };
const board = (chat: string) => ({ tabs: S.sideNow(chat).tabs.map(S.tabKey), current: S.sideNow(chat).current, open: S.sideNow(chat).open, pin: S.boardPinNow(chat) });
const CHIEF: Lead = { name: "Chief", status: "active" };

beforeEach(async () => {
  vi.useFakeTimers();
  for (const [k, inst] of insts) { unmount(inst); insts.delete(k); }
  h.effects.length = 0;
  Object.assign(a, { lead: CHIEF, web: false, went: [], mains: 0, sends: [], links: 0, focused: 0, mainAnswer: null, sendAnswer: null, editor: null,
    loads: 0, gate: null });
  vi.resetModules();
  vi.doMock("./MarkdownEditor", editorModule);
  M = await import("./BoardAsk");
  S = await import("../lib/chatSide");
});
afterEach(() => { root = () => null; render(); vi.useRealTimers(); });

describe("the box", () => {
  it("is there with a Chief: +, the text with the placeholder, and Send (greyed out while empty)", async () => {
    await show();
    expect(one((x) => x.props.className === "board-ask")).toBeDefined();
    expect(M.BOARD_ASK_PLACEHOLDER).toBe("Ask the Chief about the board. @ names a project or a card");
    expect(editor()).toMatchObject({ placeholder: "Ask the Chief about the board. @ names a project or a card", ariaLabel: "Message the Chief",
      toolbar: false, pickerUp: true, disabled: false });
    expect(button("Link a project or a card")?.props.disabled).toBe(false);
    expect(button("Send")?.props.disabled).toBe(true);
    type("What waits?");
    expect(button("Send")?.props.disabled).toBe(false);
  });

  // HT-40 (Figma frames 01 and 23): the chat's box, one row in it: + (36, no line), the text, a round Send in the accent;
  // with its own placeholder and no row of tips under it.
  it("is the chat's box: one row of +, the text and a round Send, and no row under it", async () => {
    await show();
    const box = one((x) => typeof x.props.className === "string" && x.props.className.split(" ").includes("board-ask-box"))!;
    expect(box.props.className).toBe("composer-box board-ask-box");
    const row = [box.props.children as ReactNode].flat().find((c) => (c as ReactElement<{ className?: string }> | null)?.props?.className === "composer-input") as ReactElement<{ children: ReactNode }>;
    expect(row).toBeDefined();
    const buttons = findAll(row.props.children, (x) => x.type === "button").map((x) => [x.props["aria-label"], x.props.className]);
    expect(buttons).toEqual([["Link a project or a card", "btn ghost icon-only composer-plus"], ["Send", "btn primary icon-only composer-send"]]);
    // the text between them: the Markdown editor in the composer's place (its stub draws nothing here)
    const kids = (row.props.children as ReactNode[]).flat();
    expect(kids).toHaveLength(3);
    expect(editor()).toMatchObject({ className: "composer-editor", placeholder: "Ask the Chief about the board. @ names a project or a card" });
    expect(findAll(tree, (x) => typeof x.props.className === "string" && /composer-foot|composer-hint|runs-on/.test(x.props.className))).toEqual([]);
  });

  it("isn't there without a Chief, nor in the web app", async () => {
    a.lead = null;
    await show();
    expect(tree).toBeNull();
    a.lead = CHIEF;
    a.web = true;
    vi.resetModules();
    M = await import("./BoardAsk");
    for (const [k, inst] of insts) { unmount(inst); insts.delete(k); }
    await show();
    expect(tree).toBeNull();
  });

  it("+ starts a link, as @ does", async () => {
    await show();
    (button("Link a project or a card")!.props.onClick as () => void)();
    expect(a.links).toBe(1);
  });

  it("with the Chief paused is greyed out, says so, and sends nothing", async () => {
    a.lead = { name: "Chief", status: "paused" };
    await show();
    expect(editor()).toMatchObject({ placeholder: "Chief is paused, so it can't answer", disabled: true });
    expect(button("Link a project or a card")?.props.disabled).toBe(true);
    expect(button("Send")?.props.disabled).toBe(true);
    expect(one((x) => typeof x.props.className === "string" && x.props.className.includes("board-ask-box"))?.props.className).toContain("disabled");
    editor().onEnter("What waits?");
    await settle();
    expect([a.mains, a.sends.length, a.went.length]).toEqual([0, 0, 0]);
  });
});

describe("sending", () => {
  it("Enter sends the text to the main chat, once, then opens the chat with its Board tab on the page's project", async () => {
    await show("p-kade");
    type("  What waits on Kade?  ");
    editor().onEnter("  What waits on Kade?  ");
    await settle();
    expect(a.mains).toBe(1);
    expect(a.sends).toEqual([["main", "What waits on Kade?"]]);
    expect(board("main")).toEqual({ tabs: ["board:board"], current: "board:board", open: true, pin: "p-kade" });
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("from all projects opens the team's board (the pin is null)", async () => {
    await show(null);
    editor().onEnter("Anything stuck?");
    await settle();
    expect(a.sends).toEqual([["main", "Anything stuck?"]]);
    expect(board("main").pin).toBeNull();
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("opens the Board tab in the chat sendChat answers with", async () => {
    a.sendAnswer = () => Promise.resolve("c7");
    await show("p-gfw");
    editor().onEnter("Hi");
    await settle();
    expect(board("c7").pin).toBe("p-gfw");
    expect(board("main").tabs).toEqual([]);
  });

  it("an empty message, or only spaces, sends nothing", async () => {
    await show();
    editor().onEnter("   ");
    (button("Send")!.props.onClick as () => void)();
    await settle();
    expect([a.mains, a.sends.length, a.went.length]).toEqual([0, 0, 0]);
  });

  it("Enter twice fast sends one message", async () => {
    const main = pending<unknown>();
    a.mainAnswer = () => main.promise;
    await show();
    editor().onEnter("Once");
    editor().onEnter("Once");
    main.resolve({ id: "main" });
    await settle();
    expect(a.mains).toBe(1);
    expect(a.sends).toEqual([["main", "Once"]]);
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("Enter, then a click on Send while it is on its way, sends one message; the box is busy meanwhile", async () => {
    const sent = pending<string>();
    a.sendAnswer = () => sent.promise;
    await show();
    type("Once");
    editor().onEnter("Once");
    await settle();
    expect(editor().disabled).toBe(true);
    expect(button("Send")?.props.disabled).toBe(true);
    expect(button("Send")?.props["aria-busy"]).toBe(true);
    (button("Send")!.props.onClick as () => void)();
    editor().onEnter("Once");
    sent.resolve("main");
    await settle();
    expect(a.sends).toEqual([["main", "Once"]]);
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("a click on Send sends what is typed", async () => {
    await show();
    type("From the button");
    (button("Send")!.props.onClick as () => void)();
    await settle();
    expect(a.sends).toEqual([["main", "From the button"]]);
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("a send that fails says why, stays on the page with no Board tab, and the message can go again", async () => {
    a.sendAnswer = () => Promise.reject(new Error("The Chief can't be reached"));
    await show();
    type("Try");
    editor().onEnter("Try");
    await settle();
    expect(alertText()).toBe("Couldn't send it: The Chief can't be reached");
    expect(a.went).toEqual([]);
    expect(board("main").tabs).toEqual([]);
    expect(editor().disabled).toBe(false);
    a.sendAnswer = null;
    editor().onEnter("Try");
    await settle();
    expect(a.sends).toHaveLength(2);
    expect(alertText()).toBeNull();
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("when the main chat can't be had, nothing is sent and it says why", async () => {
    a.mainAnswer = () => Promise.reject(new Error("no database"));
    await show();
    editor().onEnter("Hello");
    await settle();
    expect(a.sends).toEqual([]);
    expect(alertText()).toBe("Couldn't send it: no database");
    expect(a.went).toEqual([]);
  });
});

// HT-31 QA, second round: the Markdown editor (and CodeMirror with it) loads with import() when the box is first drawn, so
// the Tasks page, which is in the start, doesn't bring it in (GA-190, src/startChunks.test.ts checks the build). Until its
// code is in, the box is + and Send around an empty slot.
describe("the Markdown editor, loaded with import()", () => {
  const slot = () => one((x) => x.type === "div" && x.props.className === "composer-editor");

  it("until its code is in, the box is + and Send around an empty slot; then the editor is there with the placeholder", async () => {
    const gate = pending<void>();
    a.gate = gate.promise;
    await show();
    expect(a.loads).toBe(1);
    expect(a.editor).toBeNull();
    expect(slot()?.props.children).toBeUndefined();
    expect(button("Link a project or a card")?.props.disabled).toBe(false);
    expect(button("Send")?.props.disabled).toBe(true);
    (button("Send")!.props.onClick as () => void)();
    await settle();
    expect([a.mains, a.sends.length, a.went.length]).toEqual([0, 0, 0]);
    gate.resolve();
    await settle();
    expect(slot()).toBeUndefined();
    expect(editor()).toMatchObject({ placeholder: M.BOARD_ASK_PLACEHOLDER, ariaLabel: "Message the Chief", disabled: false });
    expect(a.loads).toBe(1);
  });

  it("isn't loaded in the web app, where the box isn't drawn", async () => {
    a.web = true;
    await show();
    expect(tree).toBeNull();
    expect(a.loads).toBe(0);
  });

  it("a load that fails leaves the empty slot, and the box drawn next loads it again", async () => {
    const gate = pending<void>();
    a.gate = gate.promise;
    await show();
    gate.reject(new Error("The file couldn't be read"));
    await settle();
    expect(a.loads).toBe(1);
    expect(a.editor).toBeNull();
    expect(slot()).toBeDefined();
    // back on the board later
    root = () => null;
    render();
    a.gate = null;
    await show();
    expect(a.loads).toBe(2);
    expect(slot()).toBeUndefined();
    expect(editor().placeholder).toBe(M.BOARD_ASK_PLACEHOLDER);
  });
});
