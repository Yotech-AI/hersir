// HT-31 QA, HT-78 QA: the Chief's text box at the bottom of the Tasks page, under the board and the list
// (components/BoardAsk.tsx, Figma frame 23). HT-78: it is the Chief chat's own box, the shared Composer
// (components/chat/Composer.tsx), which BoardAsk loads with import() together with the pill (chat/RunsOnPill.tsx) when the
// box is first drawn: taller while empty, the text across its width, at its foot + (Add files, Link an item) on the left,
// the pill with what the Chief answers on and a round Send on the right, and under it only the @ hint. No Stop: the answer
// shows on the Chat page. What stays the board's own: its placeholder ("Ask the Chief about the board. @ names a project or
// a card"); a send goes to the main chat (mainChat, then sendChat on its id, with the files added), once, then the main
// chat's Board tab opens on the project the page was on (the real lib/chatSide.ts; null for all projects) and the chat
// opens (#/chat); a send that fails says why and stays on the board; with the Chief paused the box is greyed out and says
// so; no box without a Chief, nor in the web app. HT-85: what is typed and added waits in the draft `board`, one for every
// project's board and list and apart from the Chief chat's (whose key is the main chat's id); a send that worked clears it.
// There is no DOM here: a small hook runtime (ChatDraft.test.tsx's) renders the real BoardAsk, Composer and RunsOnPill
// (components called as functions, their hooks kept by their place in the tree, effects run after each render). The
// Markdown editor is a stand-in that keeps its props, registered afresh for each test so its loads can be counted and held;
// the api is a fake that records its calls.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";

type Inst = { slots: unknown[]; i: number };
type EffectSlot = { effect: true; deps?: unknown[]; first: boolean; cleanup?: () => void };
const h = vi.hoisted(() => ({
  cur: null as Inst | null, dirty: false, effects: [] as (() => void)[],
  /** the props each function component was last drawn with, by the component */
  drawn: new Map<unknown, Record<string, unknown>>(),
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
  // the handle is made again on each render; as in React, the ref goes back to null when the component goes
  const useImperativeHandle = ((ref: unknown, make: () => unknown) => {
    if (!h.cur) return R.useImperativeHandle(ref as never, make as never);
    const s = slot<EffectSlot & { mine?: unknown }>(() => ({ effect: true, first: false }));
    if (ref && typeof ref === "object") {
      const r = ref as { current: unknown };
      r.current = s.mine = make();
      s.cleanup = () => { if (r.current === s.mine) r.current = null; };
    }
  }) as typeof R.useImperativeHandle;
  const useSyncExternalStore = ((subscribe: never, snapshot: () => unknown, server?: () => unknown) => (h.cur ? snapshot() : R.useSyncExternalStore(subscribe, snapshot, server))) as typeof R.useSyncExternalStore;
  const hooks = { useState, useRef, useMemo, useCallback, useEffect, useLayoutEffect: useEffect, useImperativeHandle, useSyncExternalStore };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});

type Pending<T> = { promise: Promise<T>; resolve: (v: T) => void; reject: (e: unknown) => void };
const pending = <T,>(): Pending<T> => {
  let resolve!: (v: T) => void, reject!: (e: unknown) => void;
  const promise = new Promise<T>((y, n) => { resolve = y; reject = n; });
  return { promise, resolve, reject };
};
const a = vi.hoisted(() => ({
  lead: null as unknown, web: false, ws: null as unknown, went: [] as unknown[], links: 0,
  /** the api's calls, and what each answers (none: it never answers) */
  calls: [] as [string, unknown[]][], answers: {} as Record<string, (...x: unknown[]) => unknown>,
  /** what + → Add files picks */
  picked: [] as string[],
  editor: null as null | Record<string, unknown>,
  /** how often the Markdown editor's code was loaded */
  loads: 0,
  /** the box's code (chat/Composer.tsx): how often it was loaded, and what its load waits for (null: nothing) */
  boxLoads: 0, gate: null as null | Promise<void>,
}));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...x: unknown[]) => {
      a.calls.push([k, x]);
      const answer = a.answers[k];
      return answer ? Promise.resolve().then(() => answer(...x)) : new Promise(() => {});
    };
  }
  return out;
});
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
vi.mock("../lib/hosts", async (orig) => {
  const real = await orig<typeof import("../lib/hosts")>();
  return { ...real, useWorkspace: () => real.workspaceOf(a.ws as Parameters<typeof real.workspaceOf>[0]) };
});
vi.mock("../lib/terminals", async (orig) => ({ ...(await orig<object>()), terminalsNow: () => [], watchTerminals: () => () => {} }));
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: (r: unknown) => { a.went.push(r); } }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: () => { a.calls.push(["open", []]); return Promise.resolve([...a.picked]); } }));
vi.stubGlobal("window", { devicePixelRatio: 1, addEventListener: () => {}, removeEventListener: () => {} });
// the page's localStorage, where the drafts are kept (hersir.chat.drafts)
const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, v); },
  removeItem: (k: string) => { store.delete(k); },
});
// The Markdown editor's module, which the shared Composer imports, and the Composer's, which BoardAsk loads with import().
// Registered with vi.doMock in beforeEach, after vi.resetModules, so each test's first import loads them afresh (a.loads,
// a.boxLoads) and the box's can be held or fail (a.gate): vi.mock's result outlives vi.resetModules. (The gate is on the
// Composer's module itself: the module runner keeps a module whose import failed as failed, so a load that failed again
// is only seen on the module BoardAsk imports.)
const composerModule = async (orig: () => Promise<unknown>) => {
  a.boxLoads += 1;
  await a.gate;
  return orig();
};
const editorModule = async () => {
  a.loads += 1;
  return { MarkdownEditor: (p: Record<string, unknown>) => {
    a.editor = p;
    const handle = p.handle as { current: unknown } | undefined;
    if (handle) handle.current = { focus: () => {}, clear: () => {}, startLink: () => { a.links += 1; }, goto: () => {} };
    return null;
  } };
};

let M: typeof import("./BoardAsk");
let S: typeof import("../lib/chatSide");
let D: typeof import("../lib/drafts");

// ---- the hook runtime ----
let root: () => ReactNode = () => null;
const insts = new Map<string, Inst>();
const unmount = (inst: Inst) => { for (const x of inst.slots) if ((x as EffectSlot)?.effect) (x as EffectSlot).cleanup?.(); };
const keyOf = (n: unknown) => (n && typeof n === "object" && "key" in n ? (n as { key: string | null }).key : null);
function expand(node: ReactNode, path: string, seen: Set<string>): ReactNode {
  if (Array.isArray(node)) return node.map((n, i) => expand(n, `${path}.${keyOf(n) ?? i}`, seen));
  if (!node || typeof node !== "object" || !("props" in node)) return node;
  const el = node as ReactElement<Record<string, unknown>>;
  if (typeof el.type === "function") {
    const key = `${path}>${el.type.name}${el.key != null ? `#${el.key}` : ""}`;
    seen.add(key);
    h.drawn.set(el.type, el.props);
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
    h.drawn.clear();
    const seen = new Set<string>();
    tree = expand(root(), "", seen);
    for (const [k, inst] of insts) if (!seen.has(k)) { unmount(inst); insts.delete(k); }
    for (const f of h.effects.splice(0)) f();
    if (!h.dirty) return;
  }
  throw new Error("the render never settled");
}
async function settle() { for (let i = 0; i < 6; i++) { await vi.advanceTimersByTimeAsync(0); render(); } }

// ---- finding things on screen ----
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
  if (typeof node === "string" || typeof node === "number") return ` ${node} `;
  if (Array.isArray(node)) return node.map(textOf).join("");
  if (node && typeof node === "object" && "props" in node) return textOf((node as ReactElement<{ children?: ReactNode }>).props.children);
  return "";
}
const squash = (s: string) => s.replace(/\s+/g, " ").trim();
const classed = (cls: string) => (x: Found) => typeof x.props.className === "string" && x.props.className.split(" ").includes(cls);
const one = (pred: (f: Found) => boolean) => findAll(tree, pred)[0];
const buttons = (label: string) => findAll(tree, (x) => x.type === "button" && x.props["aria-label"] === label);
const button = (label: string) => {
  const all = buttons(label);
  if (all.length > 1) throw new Error(`${all.length} buttons labelled ${label}`);
  return all[0];
};
const click = (label: string) => (button(label)!.props.onClick as () => void)();
const editor = () => a.editor as { value: string; placeholder: string; disabled: boolean; ariaLabel: string; toolbar: boolean; pickerUp: boolean;
  className: string; onChange: (v: string) => void; onEnter?: (md: string) => void; onPasteNoText?: () => void };
/** The red banner's text (a send that failed), or null. */
const alertText = () => { const f = one((x) => x.props.className === "chat-banner bad"); return f ? squash(textOf(f.props.children as ReactNode)) : null; };
/** The warning banner's text (files not added), or null. */
const warnText = () => { const f = one((x) => x.props.className === "chat-banner warn"); return f ? squash(textOf(f.props.children as ReactNode)) : null; };
/** The chips of the files added: each one's name and what is under it. */
const chips = () => findAll(tree, (f) => f.type === "span" && f.props.className === "fname").map((f) => {
  const [b, under] = f.props.children as ReactElement<{ children: ReactNode }>[];
  return [squash(textOf(b.props.children)), squash(textOf(under.props.children))];
});
const called = (name: string) => a.calls.filter(([k]) => k === name).map(([, x]) => x);
/** Types the text into the box, as the editor's onChange does. */
const type = (text: string) => { editor().onChange(text); render(); };
/** Enter in the box, as the editor's onEnter does. */
const enter = (md: string) => { editor().onEnter!(md); };
/** + opens its menu: the names of what is in it. */
const openPlus = () => {
  (one((f) => f.type === "span" && f.props["aria-haspopup"] === "menu")!.props.onClick as () => void)();
  render();
  return findAll(tree, (f) => f.type === "button" && f.props.role === "menuitem").map((f) => squash(textOf(f.props.children as ReactNode)));
};
const menuItem = (name: string) => (findAll(tree, (f) => f.type === "button" && f.props.role === "menuitem" && squash(textOf(f.props.children as ReactNode)) === name)[0]!
  .props.onClick as () => void)();
/** + → Add files, which picks `paths`. */
async function addFiles(...paths: string[]) {
  a.picked = paths;
  openPlus();
  menuItem("Add files");
  await settle();
}
/** The pill's props (RunsOnPill). */
const pill = () => h.drawn.get(P.RunsOnPill) as { who: string; value: unknown; onPick: (r: unknown) => Promise<void> } | undefined;
let P: typeof import("./chat/RunsOnPill");
let C: typeof import("./chat/Composer");
const board = (chat: string) => ({ tabs: S.sideNow(chat).tabs.map(S.tabKey), current: S.sideNow(chat).current, open: S.sideNow(chat).open, pin: S.boardPinNow(chat) });
/** What is on screen: the Tasks page with its box (on `project`), or another page (`shown` false). */
const ui = { project: "p-kade" as string | null, shown: true };
async function show(projectId: string | null = "p-kade") {
  ui.project = projectId;
  ui.shown = true;
  root = () => (ui.shown ? <M.BoardAsk projectId={ui.project} /> : null);
  render();
  await settle();
  if (a.lead && !a.web && !a.gate) await boxIn();
}
const realTimeout = globalThis.setTimeout;
/** Waits until the box's code is in and the box is drawn: in real time, as the module runner's loads aren't timers (a
 *  first load, or one on a busy computer, takes longer than a few ticks). */
async function boxIn() {
  const drawn = () => findAll(tree, classed("composer-box")).some((x) => !classed("board-ask-wait")(x));
  for (let i = 0; i < 400 && !drawn(); i++) {
    await new Promise((r) => realTimeout(r, 5));
    await settle();
  }
  await shared();
  expect(drawn()).toBe(true);
}
/** Another page, then back to the board (on `projectId`). */
async function awayAndBack(projectId: string | null = ui.project) {
  ui.shown = false;
  render();
  expect(insts.size).toBe(0);
  await show(projectId);
}

const CHIEF = { name: "Chief", status: "active", adapter: "claude_code", model: "opus", effort: "high" };
const SPEC = "/home/me/Downloads/spec.pdf";
const PASTED = "/home/me/.local/share/hersir/pasted/019a-1/pasted-image-2026-12-15_10-02-03.png";
const PLACEHOLDER = "Ask the Chief about the board. @ names a project or a card";
const MAC = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
const PC = { id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
const onMac = { hosts: [MAC, PC], selected: "this", switching: false, epoch: 1, went: null, error: null };
const onPc = { ...onMac, selected: "pc" };
const SPEC_THERE = "remote:01a22d4e-5046-760c-84b9-4fa1eae28790/spec.pdf";
let clipboard: (string | null)[] = [];

beforeEach(async () => {
  vi.useFakeTimers();
  for (const [k, inst] of insts) { unmount(inst); insts.delete(k); }
  h.effects.length = 0;
  store.clear();
  clipboard = [PASTED];
  Object.assign(a, { lead: CHIEF, web: false, ws: onMac, went: [], links: 0, calls: [], picked: [], editor: null, loads: 0, boxLoads: 0, gate: null });
  a.answers = {
    chatAgent: () => a.lead,
    mainChat: () => ({ id: "main" }),
    threadRunsOn: () => null,
    chatClis: () => [],
    setChiefRunsOn: () => undefined,
    sendChat: (id) => id,
    checkFiles: (paths) => ({ ok: paths as string[], failed: [] }),
    pasteClipboardImage: () => (clipboard.length ? clipboard.shift() : null),
  };
  vi.resetModules();
  vi.doMock("./MarkdownEditor", editorModule);
  vi.doMock("./chat/Composer", composerModule);
  M = await import("./BoardAsk");
  S = await import("../lib/chatSide");
  D = await import("../lib/drafts");
});
afterEach(() => { root = () => null; render(); vi.useRealTimers(); });
/** The box's modules as BoardAsk loaded them (same module registry). */
async function shared() {
  // the real module, as the mock hands it to BoardAsk (an import of the mocked path from here would count as a load)
  C = await vi.importActual<typeof import("./chat/Composer")>("./chat/Composer");
  P = await import("./chat/RunsOnPill");
}

describe("the box: the Chief chat's (HT-78)", () => {
  it("is the shared Composer, the component the Chief chat and a Coordinator's conversation draw, with the Chief's pill", async () => {
    await show();
    await shared();
    expect(h.drawn.has(C.Composer)).toBe(true);
    expect(h.drawn.get(C.Composer)).toMatchObject({ draftKey: "board", working: false, disabled: false, autoFocus: false });
    // no Stop: the answer shows on the Chat page
    expect(h.drawn.get(C.Composer)!.onStop).toBeUndefined();
    expect(h.drawn.has(P.RunsOnPill)).toBe(true);
    // the Chief chat (ChatThread) and a Coordinator's (CoordinatorChat) draw that same Composer
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const src = (f: string) => fs.readFileSync(new URL(f, import.meta.url), "utf8") as string;
    for (const f of ["./chat/ChatThread.tsx", "./chat/CoordinatorChat.tsx"]) {
      expect(src(f)).toMatch(/import \{[^}]*\bComposer\b[^}]*\} from "\.\/Composer";/);
      expect(src(f)).toContain("<Composer ");
    }
    // no composer of the board's own: no editor, no row of +, the text and Send, no file check of its own
    const board = src("./BoardAsk.tsx");
    expect(board).toContain("<Box.Composer ");
    expect(board).not.toMatch(/<MarkdownEditor|<Markdown |composer-input|composer-plus|composer-send|composer-hint|board-ask-box/);
    expect(board).not.toMatch(/checkFiles\(|keepUploads\(|pasteClipboardImage|pickFiles/);
    expect(board).toContain('import { useFileCheck } from "../lib/fileCheck";');
    // the Chief chat's file check (Composer's useFileCheck) is that one: shared, not copied
    expect(C.useFileCheck).toBe((await import("../lib/fileCheck")).useFileCheck);
  });

  it("taller while empty: the text across its width, at its foot + on the left and a round Send on the right; the pill under the box (HT-97)", async () => {
    await show();
    const box = one(classed("composer-box"))!;
    expect(box.props.className).toBe("composer-box composer-tall");
    expect(editor()).toMatchObject({ className: "composer-editor", placeholder: PLACEHOLDER, ariaLabel: "Message the Chief", toolbar: false,
      pickerUp: true, disabled: false });
    // the row at the box's foot: + and Send, no pill; no Stop
    const row = one(classed("composer-actions"))!;
    expect(row.props.className).toBe("composer-input composer-actions");
    const inRow = findAll(row.props.children as ReactNode, (x) => x.type === "button").map((x) => x.props.className as string);
    expect(inRow).toEqual(["btn ghost icon-only composer-plus", "btn primary icon-only composer-send"]);
    expect(findAll(box.props.children as ReactNode, classed("runs-on-pill"))).toEqual([]);
    // HT-97: the Chief's pill is under the box, in the pills on the right of the row with the @ hint
    const pills = one(classed("composer-pills"))!;
    expect(findAll(pills.props.children as ReactNode, classed("runs-on-pill")).map((x) => x.props["data-who"])).toEqual(["chief"]);
    expect(findAll(tree, classed("runs-on-pill"))).toHaveLength(1);
    expect(findAll(tree, (x) => squash(textOf(x.props.children as ReactNode)) === "Stop" && x.type !== "span")).toEqual([]);
    // the text above the row, in the box
    expect(findAll(box.props.children as ReactNode, classed("composer-actions"))).toHaveLength(1);
    // Send is greyed out while empty
    expect(button("Send")!.props.disabled).toBe(true);
    type("What waits?");
    expect(button("Send")!.props.disabled).toBe(false);
  });

  it("under the box the @ hint, “@ links a task, project, client or agent”, on the left and the Chief's pill on the right (HT-97)", async () => {
    await show();
    const col = one((x) => x.props.className === "board-ask-col")!;
    // what the column holds after the box: the hint's row, nothing else
    const kids = findAll(col.props.children as ReactNode, (x) => x.type === "div" && typeof x.props.className === "string"
      && /^(composer-box|composer-foot|chat-banner)/.test(x.props.className as string)).map((x) => x.props.className);
    expect(kids).toEqual(["composer-box composer-tall", "composer-foot"]);
    const foot = one(classed("composer-foot"))!;
    // the hint first, then the pills
    const under = findAll(foot.props.children as ReactNode, (x) => x.type === "div" && typeof x.props.className === "string"
      && /^composer-(hint|pills)$/.test(x.props.className as string)).map((x) => x.props.className);
    expect(under).toEqual(["composer-hint", "composer-pills"]);
    expect(squash(textOf(one(classed("composer-hint"))!.props.children as ReactNode))).toBe("@ links a task, project, client or agent");
    expect(squash(textOf(foot.props.children as ReactNode))).toBe("@ links a task, project, client or agent C Opus · High");
    expect(findAll(tree, classed("composer-hint"))).toHaveLength(1);
  });

  it("+ has Add files and Link an item; Link an item starts a link, as @ does", async () => {
    await show();
    expect(button("Add files or link an item")!.props.disabled).toBe(false);
    expect(openPlus()).toEqual(["Add files", "Link an item"]);
    menuItem("Link an item");
    expect(a.links).toBe(1);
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

  it("with the Chief paused is greyed out, says so, and sends nothing", async () => {
    a.lead = { ...CHIEF, status: "paused" };
    await show();
    expect(editor()).toMatchObject({ placeholder: "Chief is paused, so it can't answer", disabled: true });
    expect(button("Add files or link an item")!.props.disabled).toBe(true);
    expect(button("Send")!.props.disabled).toBe(true);
    expect(one(classed("composer-box"))!.props.className).toBe("composer-box composer-tall disabled");
    // + doesn't open
    (one((f) => f.type === "span" && f.props["aria-haspopup"] === "menu")!.props.onClick as () => void)();
    render();
    expect(findAll(tree, (f) => f.props.role === "menuitem")).toEqual([]);
    enter("What waits?");
    click("Send");
    await settle();
    expect([called("sendChat").length, a.went.length]).toEqual([0, 0]);
  });
});

describe("the pill: what the Chief answers on (HT-65 on the board)", () => {
  const SONNET = { cli: "claude_code", model: "sonnet", effort: "medium" };
  it("shows the main chat's line (thread_runs_on of the main chat), as the Chief chat's pill does", async () => {
    a.answers.threadRunsOn = () => SONNET;
    await show();
    await shared();
    expect(called("threadRunsOn")).toEqual([["main"]]);
    expect(pill()).toMatchObject({ who: "", value: SONNET });
    const text = one(classed("runs-on-pill-text"))!;
    expect(squash(textOf(text.props.children as ReactNode))).toMatch(/^Sonnet.* · Medium$/);
  });

  it("without the main chat's line, the Chief's own line", async () => {
    a.answers.threadRunsOn = () => { throw new Error("no such chat"); };
    await show();
    await shared();
    expect(pill()!.value).toEqual({ cli: "claude_code", model: "opus", effort: "high" });
  });

  it("a pick calls setChiefRunsOn, the call the Chief chat's pill makes, and the pill shows the pick", async () => {
    a.answers.threadRunsOn = () => SONNET;
    await show();
    await shared();
    const pick = { cli: "claude_code", model: "haiku", effort: "low" };
    await pill()!.onPick(pick);
    await settle();
    expect(called("setChiefRunsOn")).toEqual([[pick]]);
    expect(pill()!.value).toEqual(pick);
    // the Chief chat's pill (ChatThread) sets the same line with the same call
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const thread = fs.readFileSync(new URL("./chat/ChatThread.tsx", import.meta.url), "utf8") as string;
    expect(thread).toMatch(/const pickLine = async \(r: RunsOn\) => \{\s*await setChiefRunsOn\(r\);/);
  });
});

describe("sending", () => {
  it("Enter sends the text to the main chat, once, then opens the chat with its Board tab on the page's project", async () => {
    await show("p-kade");
    type("  What waits on Kade?  ");
    enter("  What waits on Kade?  ");
    await settle();
    expect(called("sendChat")).toEqual([["main", "What waits on Kade?", null, []]]);
    expect(board("main")).toEqual({ tabs: ["board:board"], current: "board:board", open: true, pin: "p-kade" });
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("from all projects opens the team's board (the pin is null)", async () => {
    await show(null);
    enter("Anything stuck?");
    await settle();
    expect(called("sendChat")).toEqual([["main", "Anything stuck?", null, []]]);
    expect(board("main").pin).toBeNull();
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("opens the Board tab in the chat sendChat answers with", async () => {
    a.answers.sendChat = () => "c7";
    await show("p-gfw");
    enter("Hi");
    await settle();
    expect(board("c7").pin).toBe("p-gfw");
    expect(board("main").tabs).toEqual([]);
  });

  it("an empty message, or only spaces, sends nothing", async () => {
    await show();
    enter("   ");
    click("Send");
    await settle();
    expect([called("sendChat").length, a.went.length]).toEqual([0, 0]);
  });

  it("Enter twice fast sends one message", async () => {
    const main = pending<unknown>();
    await show();
    a.answers.mainChat = () => main.promise;
    enter("Once");
    enter("Once");
    main.resolve({ id: "main" });
    await settle();
    expect(called("sendChat")).toEqual([["main", "Once", null, []]]);
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("Enter, then a click on Send while it is on its way, sends one message; Send is greyed out meanwhile", async () => {
    const sent = pending<string>();
    a.answers.sendChat = () => sent.promise;
    await show();
    type("Once");
    enter("Once");
    await settle();
    expect(button("Send")!.props.disabled).toBe(true);
    click("Send");
    enter("Once");
    sent.resolve("main");
    await settle();
    expect(called("sendChat")).toEqual([["main", "Once", null, []]]);
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("a click on Send sends what is typed", async () => {
    await show();
    type("From the button");
    click("Send");
    await settle();
    expect(called("sendChat")).toEqual([["main", "From the button", null, []]]);
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("a send that fails says why, stays on the board with no Board tab, keeps the text and the file, and can go again", async () => {
    a.answers.sendChat = () => { throw new Error("The Chief can't be reached"); };
    await show();
    type("Try");
    await addFiles(SPEC);
    click("Send");
    await settle();
    expect(alertText()).toBe("Couldn't send it: The Chief can't be reached");
    expect(a.went).toEqual([]);
    expect(board("main").tabs).toEqual([]);
    expect(editor()).toMatchObject({ value: "Try", disabled: false });
    expect(chips().map(([n]) => n)).toEqual(["spec.pdf"]);
    expect(D.readDraft("board")).toMatchObject({ text: "Try", files: [SPEC] });
    a.answers.sendChat = (id) => id;
    click("Send");
    await settle();
    expect(called("sendChat")).toEqual([["main", "Try", null, [SPEC]], ["main", "Try", null, [SPEC]]]);
    expect(alertText()).toBeNull();
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  // HT-96: the main chat's id is asked once, when the board opens (it never changes, HT-6); a send asks it again only when
  // that ask failed
  it("when the main chat can't be had, nothing is sent and it says why", async () => {
    a.answers.mainChat = () => { throw new Error("no database"); };
    await show();
    expect(called("mainChat")).toHaveLength(1);
    enter("Hello");
    await settle();
    expect(called("mainChat")).toHaveLength(2);
    expect(called("sendChat")).toEqual([]);
    expect(alertText()).toBe("Couldn't send it: no database");
    expect(a.went).toEqual([]);
  });

  it("HT-96: the main chat is asked once when the board opens, not again for each send", async () => {
    a.answers.sendChat = () => { throw new Error("The Chief can't be reached"); };
    await show();
    expect(called("mainChat")).toHaveLength(1);
    enter("One");
    await settle();
    a.answers.sendChat = (id) => id;
    enter("Two");
    await settle();
    expect(called("mainChat")).toHaveLength(1);
    expect(called("sendChat").map(([id, text]) => [id, text])).toEqual([["main", "One"], ["main", "Two"]]);
    expect(a.went).toEqual([{ page: "chat" }]);
    // another page and back: the board opens again and asks once more
    await awayAndBack();
    expect(called("mainChat")).toHaveLength(2);
  });
});

describe("files: + → Add files, and a pasted image", () => {
  it("+ → Add files adds the file, and the message reaches the main chat once, with it", async () => {
    await show("p-kade");
    await addFiles(SPEC);
    expect(called("checkFiles")).toEqual([[[SPEC]]]);
    expect(chips().map(([n]) => n)).toEqual(["spec.pdf"]);
    type("Here is the spec");
    click("Send");
    await settle();
    expect(called("sendChat")).toEqual([["main", "Here is the spec", null, [SPEC]]]);
    expect(board("main").pin).toBe("p-kade");
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("a file goes on its own too, with no text", async () => {
    await show();
    await addFiles(SPEC);
    expect(button("Send")!.props.disabled).toBe(false);
    click("Send");
    await settle();
    expect(called("sendChat")).toEqual([["main", "", null, [SPEC]]]);
    expect(a.went).toEqual([{ page: "chat" }]);
  });

  it("a pasted image is added as a file, says so, and goes with the message", async () => {
    await show();
    editor().onPasteNoText!();
    await settle();
    expect(called("pasteClipboardImage")).toHaveLength(1);
    expect(chips()).toEqual([["pasted-image-2026-12-15_10-02-03.png", "Pasted from the clipboard"]]);
    enter("The error");
    await settle();
    expect(called("sendChat")).toEqual([["main", "The error", null, [PASTED]]]);
  });

  it("a folder is refused with why; the other files of the pick are added", async () => {
    a.answers.checkFiles = () => ({ ok: [SPEC], failed: ["Downloads is a folder"] });
    await show();
    await addFiles(SPEC, "/home/me/Downloads");
    expect(chips().map(([n]) => n)).toEqual(["spec.pdf"]);
    expect(warnText()).toBe("Not added: Downloads is a folder");
    click("Close");
    render();
    expect(warnText()).toBeNull();
    click("Send");
    await settle();
    expect(called("sendChat")).toEqual([["main", "", null, [SPEC]]]);
  });

  it("on another computer's workspace the file goes up there and is sent by its path there (GA-374)", async () => {
    a.ws = onPc;
    a.answers.checkFiles = () => ({ ok: [SPEC_THERE], failed: [] });
    await show();
    await addFiles(SPEC);
    click("Send");
    await settle();
    expect(called("sendChat")).toEqual([["main", "", null, [SPEC_THERE]]]);
  });
});

describe("the draft `board` (HT-85)", () => {
  it("text and files typed under the board are still there after another page and back", async () => {
    await show("p-kade");
    type("About Kade");
    await addFiles(SPEC);
    await awayAndBack();
    expect(editor().value).toBe("About Kade");
    expect(chips().map(([n]) => n)).toEqual(["spec.pdf"]);
    expect(called("checkFiles")).toHaveLength(1);
    expect(D.readDraft(M.BOARD_DRAFT)).toMatchObject({ text: "About Kade", files: [SPEC] });
    expect(M.BOARD_DRAFT).toBe("board");
  });

  it("one draft under every project's board and the list: another project's board shows it too", async () => {
    await show("p-kade");
    type("For any board");
    await awayAndBack("p-gfw");
    expect(editor().value).toBe("For any board");
    await awayAndBack(null);
    expect(editor().value).toBe("For any board");
  });

  it("they don't show in the Chief chat's box, and the Chief chat's draft doesn't show here", async () => {
    D.saveDraft("main", { text: "For the chat", files: [], pasted: [] });
    await show();
    expect(editor().value).toBe("");
    type("For the board");
    await addFiles(SPEC);
    await awayAndBack();
    // the Chief chat's box takes the draft of its thread's id (ChatThread: draftKey = threadId): the main chat's
    expect(D.readDraft("main")).toMatchObject({ text: "For the chat", files: [] });
    expect(D.readDraft("board")).toMatchObject({ text: "For the board", files: [SPEC] });
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const thread = fs.readFileSync(new URL("./chat/ChatThread.tsx", import.meta.url), "utf8") as string;
    expect(thread).toContain("const draftKey = threadId ?? `new:${ws.shown?.id ?? \"\"}`;");
  });

  it("a send that worked clears them: the box empties, and is empty when you come back", async () => {
    await show();
    type("Send this");
    await addFiles(SPEC);
    click("Send");
    await settle();
    expect(called("sendChat")).toEqual([["main", "Send this", null, [SPEC]]]);
    expect(D.readDraft("board")).toBeNull();
    expect(editor().value).toBe("");
    expect(chips()).toEqual([]);
    await awayAndBack();
    expect(editor().value).toBe("");
    expect(chips()).toEqual([]);
    expect(D.readDraft("board")).toBeNull();
  });
});

// HT-31 QA, second round; HT-78: the box's code (the shared Composer, which holds the Markdown editor and with it
// CodeMirror, and the pill) loads with import() when the box is first drawn, so the Tasks page, which is in the start,
// doesn't bring it in (GA-190, src/startChunks.test.ts checks the build). Until its code is in, an empty box of the empty
// box's height holds its place, so the board doesn't move.
describe("the box's code, loaded with import()", () => {
  const wait = () => one(classed("board-ask-wait"));

  it("isn't loaded by BoardAsk's own module: only types come from the Composer and the Markdown editor", async () => {
    expect([a.boxLoads, a.loads]).toEqual([0, 0]);
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const board = fs.readFileSync(new URL("./BoardAsk.tsx", import.meta.url), "utf8") as string;
    const imports = board.match(/^import [^;]*;$/gm)!;
    for (const i of imports.filter((x) => /MarkdownEditor|chat\/Composer|chat\/RunsOnPill/.test(x))) expect(i).toMatch(/^import type /);
    expect(board).toContain('import("./chat/Composer")');
    expect(board).toContain('import("./chat/RunsOnPill")');
  });

  it("until its code is in, the empty box holds its place with nothing to send; then the box is there with the placeholder", async () => {
    const gate = pending<void>();
    a.gate = gate.promise;
    await show();
    expect([a.boxLoads, a.loads]).toEqual([1, 0]);
    expect(a.editor).toBeNull();
    expect(wait()?.props).toMatchObject({ className: "composer-box composer-tall board-ask-wait", "aria-hidden": "true" });
    expect(buttons("Send")).toEqual([]);
    expect(called("sendChat")).toEqual([]);
    gate.resolve();
    a.gate = null;
    await boxIn();
    expect(wait()).toBeUndefined();
    expect(editor()).toMatchObject({ placeholder: PLACEHOLDER, ariaLabel: "Message the Chief", disabled: false });
    expect(button("Send")).toBeDefined();
    expect([a.boxLoads, a.loads]).toEqual([1, 1]);
  });

  it("isn't loaded in the web app, where the box isn't drawn", async () => {
    a.web = true;
    await show();
    expect(tree).toBeNull();
    expect([a.boxLoads, a.loads]).toEqual([0, 0]);
  });

  it("a load that fails leaves the empty box, and the box drawn next loads it again", async () => {
    const gate = pending<void>();
    a.gate = gate.promise;
    await show();
    gate.reject(new Error("The file couldn't be read"));
    await settle();
    expect(a.boxLoads).toBe(1);
    expect(a.editor).toBeNull();
    expect(wait()).toBeDefined();
    // back on the board later
    root = () => null;
    render();
    a.gate = null;
    await show();
    expect(a.boxLoads).toBe(2);
    expect(wait()).toBeUndefined();
    expect(editor().placeholder).toBe(PLACEHOLDER);
  });

  it("the empty box's place has the box's height (112 at 16px) and the hint's row (34)", async () => {
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const css = (fs.readFileSync(new URL("../styles/app.css", import.meta.url), "utf8") as string).replace(/\/\*[\s\S]*?\*\//g, "");
    const rule = /\n\.board-ask-wait \{([^}]*)\}/.exec(css)![1]!;
    expect(rule).toContain("height: calc(3em + 64px);");
    expect(rule).toContain("margin-bottom: 34px;");
    // the box it stands in for: 3em of text, and the box's padding, gap and row (8 + 6 + 4 + 36 + 8 + 2 = 64)
    const comp = (fs.readFileSync(new URL("../styles/components.css", import.meta.url), "utf8") as string).replace(/\/\*[\s\S]*?\*\//g, "");
    expect(comp).toMatch(/\n\.composer-tall \.composer-editor \.cm-content \{ min-height: calc\(3em \+ 6px\);/);
    expect(comp).toMatch(/\n\.composer-foot \{[^}]*height: 28px;[^}]*margin-top: 6px;/);
  });
});

// The board's own room: centred under the board and the list, at most 760 wide; no cap of its own on the text (HT-78
// drops HT-40's 120px: it grows as in the Chief chat, to 200px, with no scroll bar).
describe("the board's room for the box", () => {
  it("is centred, at most 760 wide, and has no editor rule of its own", async () => {
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const dir = new URL("../styles/", import.meta.url);
    const all = (fs.readdirSync(dir) as string[]).filter((f) => f.endsWith(".css"))
      .map((f) => (fs.readFileSync(new URL(f, dir), "utf8") as string).replace(/\/\*[\s\S]*?\*\//g, "")).join("\n");
    expect(all).toMatch(/\n\.board-ask \{[^}]*display: flex;[^}]*justify-content: center;/);
    expect(all).toMatch(/\n\.board-ask-col \{ width: min\(760px, 100%\); \}/);
    // no selector with the board's box restyles the shared box, its editor or its row
    const selectors = [...all.matchAll(/([^{}]+)\{[^{}]*\}/g)].map((m) => m[1]!.trim()).filter((s) => s.includes("board-ask"));
    for (const s of selectors) expect(s).not.toMatch(/composer|\.cm-|md-editor|runs-on/);
    expect(all).not.toContain("board-ask-box");
  });
});
