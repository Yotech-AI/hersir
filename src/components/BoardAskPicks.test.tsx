// HT-23 QA: another model for one request, in the shared text box (chat/Composer.tsx with `picks`, chat/ProjectPills.tsx,
// chat/RunsOnPill.tsx), drawn here as the board's box draws it (BoardAsk, which sends with sendChat as the Chat page does;
// the Chief chat's box and a Coordinator's draw the same Composer with `picks`, the last test checks they send them).
// - For each project the text names with @ (a link [website](hersir:project/SITE)), a pill under the box (HT-97: in the
//   pills on the right of the row with the @ hint, not in the box's row with + and Send), before the Chief's pill: the
//   project's name, then what its agents run on (its own line, else the agents' line of Settings → Defaults). An archived
//   project, or a key no project has, gets none. Its popover (HT-65's) opens from that row on its right edge (HT-97), with
//   "Back to the project's default" first, and offers every coding CLI, Codex too.
// - Another account, model or effort picked there: the pill in the accent colour, ending with "this request"; the message
//   goes with that pick (sendChat's picks), and the next message has none. "Back to the project's default", or picking the
//   project's own line, clears the pick before sending. A project no longer named loses its pill, and its pick isn't sent.
// There is no DOM here: BoardAsk.test.tsx's hook runtime renders the real BoardAsk, Composer, ProjectPills and RunsOnPill
// (components called as functions, their hooks kept by their place in the tree, effects run after each render). The
// Markdown editor is a stand-in that keeps its props; the api is a fake that records its calls.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";

type Inst = { slots: unknown[]; i: number };
type EffectSlot = { effect: true; deps?: unknown[]; first: boolean; cleanup?: () => void };
const h = vi.hoisted(() => ({
  cur: null as Inst | null, dirty: false, effects: [] as (() => void)[],
  /** the props each function component was last drawn with, by the component */
  drawn: new Map<unknown, Record<string, unknown>>(),
  /** HT-23: every function component drawn in the last render, with its props, in order (several pills) */
  list: [] as { type: unknown; props: Record<string, unknown> }[],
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
    h.list.push({ type: el.type, props: el.props });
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
    h.list.length = 0;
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
const editor = () => a.editor as { value: string; placeholder: string; disabled: boolean; ariaLabel: string; toolbar: boolean; pickerUp: boolean;
  className: string; onChange: (v: string) => void; onEnter?: (md: string) => void; onPasteNoText?: () => void };
const called = (name: string) => a.calls.filter(([k]) => k === name).map(([, x]) => x);
/** Types the text into the box, as the editor's onChange does. */
const type = (text: string) => { editor().onChange(text); render(); };
/** Enter in the box, as the editor's onEnter does. */
const enter = (md: string) => { editor().onEnter!(md); };
let P: typeof import("./chat/RunsOnPill");
let C: typeof import("./chat/Composer");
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
const PASTED = "/home/me/.local/share/hersir/pasted/019a-1/pasted-image-2026-12-15_10-02-03.png";
const MAC = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
const PC = { id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
const onMac = { hosts: [MAC, PC], selected: "this", switching: false, epoch: 1, went: null, error: null };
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
    chatClis: () => CLIS,
    // HT-106: the pills ask list_clis for whether you are signed in (lib/chatClis.ts)
    listClis: () => [],
    listProjects: () => PROJECTS,
    runsOnDefaults: () => ({ chief: OPUS_HIGH, coordinators: OPUS_HIGH, agents: OPUS_HIGH }),
    claudeModels: () => MODELS,
    setChiefRunsOn: () => undefined,
    sendChat: (id) => id,
    checkFiles: (paths) => ({ ok: paths as string[], failed: [] }),
    pasteClipboardImage: () => (clipboard.length ? clipboard.shift() : null),
  };
  vi.resetModules();
  vi.doMock("./MarkdownEditor", editorModule);
  vi.doMock("./chat/Composer", composerModule);
  M = await import("./BoardAsk");
});
afterEach(() => { root = () => null; render(); vi.useRealTimers(); });
/** The box's modules as BoardAsk loaded them (same module registry). */
async function shared() {
  // the real module, as the mock hands it to BoardAsk (an import of the mocked path from here would count as a load)
  C = await vi.importActual<typeof import("./chat/Composer")>("./chat/Composer");
  P = await import("./chat/RunsOnPill");
}

// ---- HT-23 ----
const E = ["low", "medium", "high", "xhigh", "max"];
const MODELS = [
  { value: "default", resolvedModel: "claude-opus-5-5", displayName: "Default (recommended)", description: "Use the default model (currently Opus 5.5)", supportsEffort: true, effortLevels: E },
  { value: "opus", resolvedModel: "claude-opus-5-5", displayName: "Opus", description: "Opus 5.5 · Best for everyday, complex tasks", supportsEffort: true, effortLevels: E },
  { value: "sonnet", resolvedModel: "claude-sonnet-5-5", displayName: "Sonnet", description: "Sonnet 5.5 · Efficient for routine tasks", supportsEffort: true, effortLevels: E },
  { value: "fable", resolvedModel: "claude-fable-5-2", displayName: "Fable", description: "Fable 5.2 · Best at long work", supportsEffort: true, effortLevels: ["low", "medium", "high"] },
];
const NO_CHAT = "the chat runs on Claude Code only";
// HT-106: with `can` (HT-100's contract: chat_clis always gives it); the pills read `can.chat`
const CAN = { chat: false, asks: false, alwaysAllow: false, textAsWritten: false, says: false, context: false, limits: false, cost: false, models: false };
const CLIS = [
  { id: "claude_code", name: "Claude Code", kind: "claude_code", can: CAN },
  { id: "cc2", name: "Claude 2", kind: "claude_code", can: CAN },
  { id: "codex", name: "Codex", kind: "codex", problem: NO_CHAT, can: { ...CAN, chat: true } },
];
const OPUS_HIGH = { cli: "claude_code", model: "opus", effort: "high" };
const SONNET_LOW = { cli: "claude_code", model: "sonnet", effort: "low" };
const OPUS_MAX_2 = { cli: "cc2", model: "opus", effort: "max" };
const PROJECTS = [
  { id: "p-site", key: "SITE", name: "website", status: "active", runsOn: null },
  { id: "p-kade", key: "KADE", name: "Kade", status: "active", runsOn: SONNET_LOW },
  { id: "p-old", key: "OLD", name: "old site", status: "archived", runsOn: null },
  // HT-97: the R&D and Cyber Security agents run on Fable 5.2 at high; a project on Opus 5.5 at xhigh
  { id: "p-lab", key: "LAB", name: "R&D", status: "active", runsOn: { cli: "claude_code", model: "claude-fable-5-2", effort: "high" } },
  { id: "p-sec", key: "SEC", name: "Cyber Security", status: "active", runsOn: { cli: "claude_code", model: "fable", effort: "high" } },
  { id: "p-big", key: "BIG", name: "Big", status: "active", runsOn: { cli: "claude_code", model: "claude-opus-5-5", effort: "xhigh" } },
];
const SITE = "[website](hersir:project/SITE)";
const KADE = "[Kade](hersir:project/KADE)";

type PillProps = { who: string; value: unknown; clis: { id: string; problem?: string | null }[]; side?: string; changed?: boolean;
  onPick: (r: unknown) => Promise<void>; byDefault?: { line: unknown; on: boolean; label?: string; title?: string; pick: () => Promise<void> } };
/** The projects' pills (RunsOnPill with a name), in the order drawn. */
const pills = () => h.list.filter((d) => d.type === P.RunsOnPill && d.props.who).map((d) => d.props as PillProps);
const pillOf = (who: string) => pills().find((p) => p.who === who);
/** What the box's bottom row shows, in order: the class of each part after + (the pills' wrap, a pill, Send). */
const row = () => findAll(tree, classed("runs-on-pill")).map((f) => `${f.props["data-who"]}${classed("changed")(f) ? " (changed)" : ""}`);
/** A pill's words on screen. */
const pillText = (who: string) => squash(textOf(findAll(tree, (f) => classed("runs-on-pill")(f) && f.props["data-who"] === who)[0]!.props.children as ReactNode));
const pillLabel = (who: string) => findAll(tree, (f) => f.type === "button" && String(f.props["aria-label"] ?? "").startsWith(`${who}: `))[0]!.props["aria-label"] as string;
async function pickOn(who: string, line: unknown) { await pillOf(who)!.onPick(line); render(); await settle(); }
async function backToDefault(who: string) { await pillOf(who)!.byDefault!.pick(); render(); await settle(); }
/** Types `text` and sends it with Enter, as the box does. */
async function sendTyped(text: string) { type(text); enter(text); await settle(); }

describe("a pill per project named with @ (HT-23)", () => {
  it("shows under the box, right of the @ hint and before the Chief's pill, the project's name then what its agents run on: its own line, else the agents' line (HT-97)", async () => {
    await show("p-kade");
    expect(pills()).toEqual([]);
    expect(findAll(tree, classed("composer-picks"))).toEqual([]);
    type(`Make the pricing page in ${SITE} and the API in ${KADE}`);
    await settle();
    expect(pills().map((p) => [p.who, p.value])).toEqual([["website", OPUS_HIGH], ["Kade", SONNET_LOW]]);
    // in the row: the two projects' pills, then the Chief's
    expect(row()).toEqual(["website", "Kade", "chief"]);
    expect(findAll(tree, classed("composer-picks"))).toHaveLength(1);
    expect(pillText("website")).toBe("website · C Opus 5.5 · High");
    expect(pillText("Kade")).toBe("Kade · C Sonnet 5.5 · Low");
    // HT-97: no side of their own any more: every pill's popover opens the same way
    expect(pills().every((p) => p.changed === false && !("side" in p))).toBe(true);
    // under the box, in the pills after the @ hint; none in the box's row with + and Send
    const foot = findAll(tree, classed("composer-foot"))[0]!;
    const groups = findAll(foot.props.children as ReactNode, (f) => classed("composer-hint")(f) || classed("composer-pills")(f)).map((f) => f.props.className);
    expect(groups).toEqual(["composer-hint", "composer-pills"]);
    const under = findAll(tree, classed("composer-pills"))[0]!;
    expect(findAll(under.props.children as ReactNode, classed("runs-on-pill")).map((f) => f.props["data-who"])).toEqual(["website", "Kade", "chief"]);
    expect(findAll(under.props.children as ReactNode, classed("composer-picks"))).toHaveLength(1);
    const boxRow = findAll(tree, classed("composer-actions"))[0]!;
    expect(findAll(boxRow.props.children as ReactNode, (f) => classed("runs-on-pill")(f) || classed("composer-picks")(f))).toEqual([]);
  });

  it("reads Fable 5.2 for a project whose agents run on Fable, and Extra high on xhigh (HT-97)", async () => {
    await show("p-kade");
    type("In [R&D](hersir:project/LAB), [Cyber Security](hersir:project/SEC) and [Big](hersir:project/BIG)");
    await settle();
    expect(pills().map((p) => p.who)).toEqual(["R&D", "Cyber Security", "Big"]);
    expect(pillText("R&D")).toBe("R&D · C Fable 5.2 · High");
    expect(pillText("Cyber Security")).toBe("Cyber Security · C Fable 5.2 · High");
    expect(pillText("Big")).toBe("Big · C Opus 5.5 · Extra high");
    expect(pillLabel("R&D")).toBe("R&D: Claude Code, Fable 5.2 · High");
    expect(pillLabel("Big")).toBe("Big: Claude Code, Opus 5.5 · Extra high");
    // picked for this request only: still Extra high, in the accent colour, with "this request"
    await pickOn("R&D", { cli: "claude_code", model: "claude-opus-5-5", effort: "xhigh" });
    expect(pillText("R&D")).toBe("R&D · C Opus 5.5 · Extra high this request");
    expect(row()).toEqual(["R&D (changed)", "Cyber Security", "Big", "chief"]);
  });

  it("shows none for an archived project or a key no project has, and one per project named twice", async () => {
    await show("p-kade");
    type(`In [old site](hersir:project/OLD), [nope](hersir:project/NOPE), ${SITE} and ${SITE} again, and [SITE-51 Pricing](hersir:task/SITE-51)`);
    await settle();
    expect(pills().map((p) => p.who)).toEqual(["website"]);
  });

  it("offers every coding CLI in its popover, Codex too, with 'Back to the project's default' first", async () => {
    await show("p-kade");
    type(`In ${SITE}`);
    await settle();
    const p = pillOf("website")!;
    expect(p.clis.map((c) => [c.id, c.problem ?? null])).toEqual([["claude_code", null], ["cc2", null], ["codex", null]]);
    expect(p.byDefault).toMatchObject({ line: OPUS_HIGH, on: true, label: "Back to the project's default" });
    // opened: the popover upward from the row under the box, on its right edge (HT-97), its first choice the default
    (findAll(tree, (f) => f.type === "button" && String(f.props["aria-label"] ?? "").startsWith("website: "))[0]!.props.onClick as () => void)();
    render();
    const pop = findAll(tree, classed("runs-on-pop"))[0]!;
    expect(classed("right")(pop)).toBe(true);
    expect(classed("up")(pop)).toBe(true);
    expect(findAll(findAll(tree, classed("composer-foot"))[0]!.props.children as ReactNode, classed("runs-on-pop"))).toEqual([pop]);
    const first = findAll(pop.props.children as ReactNode, (f) => f.type === "button")[0]!;
    expect(squash(textOf(first.props.children as ReactNode))).toBe("Back to the project's default");
    expect(first.props["aria-pressed"]).toBe(true);
  });

  it("a pick puts the pill in the accent colour, ending with 'this request', and goes with that message only", async () => {
    await show("p-kade");
    const text = `Make the pricing page in ${SITE} and the API in ${KADE}`;
    type(text);
    await settle();
    await pickOn("website", OPUS_MAX_2);
    expect(row()).toEqual(["website (changed)", "Kade", "chief"]);
    expect(pillText("website")).toBe("website · C Opus 5.5 · Max this request");
    expect(pillLabel("website")).toBe("website: Claude 2, Opus 5.5 · Max, this request");
    expect(pillOf("website")).toMatchObject({ value: OPUS_MAX_2, changed: true, byDefault: { on: false } });
    expect(pillOf("Kade")).toMatchObject({ value: SONNET_LOW, changed: false });
    enter(text);
    await settle();
    // the pick for website only: Kade's cards keep their own line
    expect(called("sendChat")).toEqual([["main", text, null, [], undefined, [{ project: "SITE", runsOn: OPUS_MAX_2 }]]]);

    // the next message has none: the same box, emptied by the send that worked (its draft cleared, as the Chief chat's box
    // is), shows website's default again when it is named again, and has no pick to send
    type(`And the FAQ in ${SITE}`);
    await settle();
    expect(pillOf("website")).toMatchObject({ value: OPUS_HIGH, changed: false });
    expect(row()).toEqual(["website", "chief"]);
    const handle = (h.drawn.get(C.Composer)!.box as { current: { picks: () => unknown[] } }).current;
    expect(handle.picks()).toEqual([]);
    // and back on the board after the chat, the next message goes without one
    await awayAndBack("p-kade");
    await sendTyped(`And the FAQ in ${SITE}`);
    expect(called("sendChat")[1]).toEqual(["main", `And the FAQ in ${SITE}`, null, []]);
  });

  it("'Back to the project's default' clears the pick before sending", async () => {
    await show("p-kade");
    type(`In ${SITE}`);
    await settle();
    await pickOn("website", SONNET_LOW);
    expect(pillOf("website")!.changed).toBe(true);
    await backToDefault("website");
    expect(row()).toEqual(["website", "chief"]);
    expect(pillOf("website")).toMatchObject({ value: OPUS_HIGH, changed: false, byDefault: { on: true } });
    enter(`In ${SITE}`);
    await settle();
    expect(called("sendChat")).toEqual([["main", `In ${SITE}`, null, []]]);
  });

  it("picking the project's own line is no pick", async () => {
    await show("p-kade");
    type(`In ${KADE}`);
    await settle();
    await pickOn("Kade", { ...SONNET_LOW });
    expect(pillOf("Kade")!.changed).toBe(false);
    enter(`In ${KADE}`);
    await settle();
    expect(called("sendChat")).toEqual([["main", `In ${KADE}`, null, []]]);
  });

  it("a project no longer named loses its pill, and its pick isn't sent", async () => {
    await show("p-kade");
    type(`In ${SITE} and ${KADE}`);
    await settle();
    await pickOn("website", OPUS_MAX_2);
    await pickOn("Kade", OPUS_HIGH);
    type(`Only ${KADE} now`);
    await settle();
    expect(pills().map((p) => p.who)).toEqual(["Kade"]);
    enter(`Only ${KADE} now`);
    await settle();
    expect(called("sendChat")).toEqual([["main", `Only ${KADE} now`, null, [], undefined, [{ project: "KADE", runsOn: OPUS_HIGH }]]]);
  });

  it("a project's pill's title says a pick holds only for the cards this request makes there; the Chief's pill keeps its own", async () => {
    await show("p-kade");
    type(`Make the pricing page in ${SITE} and the API in ${KADE}`);
    await settle();
    const titles = () => findAll(tree, classed("runs-on-pill-btn")).map((b) => b.props.title);
    const CHIEF_TITLE = "What the Chief answers on. A change applies from the next message";
    expect(titles()).toEqual([
      "What website's agents run on. A pick holds only for the cards this request makes in website",
      "What Kade's agents run on. A pick holds only for the cards this request makes in Kade",
      CHIEF_TITLE,
    ]);
    // a pick changes the pill's words and colour, not its title
    await pickOn("website", OPUS_MAX_2);
    expect(titles()[0]).toBe("What website's agents run on. A pick holds only for the cards this request makes in website");
    expect(titles()[2]).toBe(CHIEF_TITLE);
  });

  it("sends a pick from the board to the main chat it got once (HT-96), then opens the chat with its Board tab on the page's project", async () => {
    await show("p-kade");
    const text = `Make the pricing page in ${SITE}`;
    type(text);
    await settle();
    await pickOn("website", OPUS_MAX_2);
    enter(text);
    await settle();
    expect(called("sendChat")).toEqual([["main", text, null, [], undefined, [{ project: "SITE", runsOn: OPUS_MAX_2 }]]]);
    const S = await import("../lib/chatSide");
    expect({ tabs: S.sideNow("main").tabs.map(S.tabKey), current: S.sideNow("main").current, pin: S.boardPinNow("main") })
      .toEqual({ tabs: ["board:board"], current: "board:board", pin: "p-kade" });
    expect(a.went).toEqual([{ page: "chat" }]);
    // the main chat's id was asked once, for the box, not again for the send with a pick
    expect(called("mainChat")).toHaveLength(1);
    // the coding CLIs once for the Chief's pill and once for the projects' pills, not again after the pick or the send
    expect(called("chatClis")).toHaveLength(2);
  });

  it("the Chief chat's box and a Coordinator's draw it too, and send its picks", async () => {
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const src = (f: string) => fs.readFileSync(new URL(f, import.meta.url), "utf8") as string;
    const thread = src("./chat/ChatThread.tsx");
    expect(thread).toMatch(/<Composer key=\{draftKey\}[^>]*\bpicks\b/);
    expect(thread).toContain("box.current?.picks()");
    expect(thread).toMatch(/sendChat\(threadId, text, null, added, answering\?\.id, picks\)/);
    const coord = src("./chat/CoordinatorChat.tsx");
    expect(coord).toMatch(/<Composer key=\{draftKey\}[^>]*\bpicks\b/);
    expect(coord).toContain("box.current?.picks()");
    expect(coord).toMatch(/messageCoordinator\(c\.projectId, body, files, \.\.\.\(picks\.length \? \[picks\] : \[\]\)\)/);
  });
});
