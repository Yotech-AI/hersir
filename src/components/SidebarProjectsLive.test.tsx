// HT-79 QA: the sidebar's Projects follows its Coordinators without a reload. A Coordinator that starts, starts waiting for
// you or stops moves its project and changes its dot by itself: lib/coordinators' useCoordinators (the real one) reads
// `coordinators` again on the chat's notice (onChatChanged), and the rows follow (lib/sidebar's projectRows). The sidebar runs
// in a small hook runtime (as in SidebarBehind.test.tsx): components are called as functions, keep their hooks by their place
// in the tree, and effects run after each render. useData keeps what it last read and reads again only on its reload, as the
// real one does between notices, so a row can only move when something asks again.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import type { CoordinatorState, Project } from "../types";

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
  const useSyncExternalStore = ((subscribe: never, snapshot: () => unknown) => (h.cur ? snapshot() : R.useSyncExternalStore(subscribe, snapshot))) as typeof R.useSyncExternalStore;
  const hooks = { useState, useRef, useMemo, useCallback, useEffect, useLayoutEffect: useEffect, useSyncExternalStore };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});

const state = vi.hoisted(() => ({
  /** What the backend answers now, per read. */
  data: {} as Record<string, unknown>,
  /** The reads asked again (a useData reload), by name. */
  reads: [] as string[],
  /** The chat's notice: who listens now. */
  chatChanged: new Set<() => void>(),
}));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const k of Object.keys(real)) if (typeof real[k] === "function") out[k] = () => new Promise(() => {});
  const as = (key: string) => () => { const p = { key, catch: () => p }; return p; };
  return {
    ...out,
    listProjects: as("projects"), listTasks: as("tasks"), getTeam: as("team"), memoryNotes: as("notes"), listChatThreads: as("threads"),
    listUsers: as("users"), coordinators: as("coordinators"),
    editorFolders: () => Promise.resolve([]),
    editorApps: () => Promise.resolve([]),
    onChatChanged: (cb: () => void) => { state.chatChanged.add(cb); return Promise.resolve(() => { state.chatChanged.delete(cb); }); },
  };
});
// useData keeps its last answer, and reads again on reload() only (the real one also reads again on a write that names its
// tables, which Projects doesn't need here)
vi.mock("../lib/useData", async () => {
  const R = await import("react");
  return {
    useData: (fetch: () => { key: string }) => {
      const key = fetch().key;
      const [data, setData] = R.useState<unknown>(() => state.data[key] ?? null);
      const reload = R.useCallback(() => { state.reads.push(key); setData(state.data[key] ?? null); }, [key]);
      return { data, error: null, reload, setData };
    },
  };
});
vi.mock("../lib/team", async (orig) => ({ ...(await orig<object>()), useCurrentTeam: () => ["t1", () => {}] }));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../lib/drawers", async (orig) => ({ ...(await orig<object>()), useDrawer: () => () => {} }));
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: () => {} }));
vi.mock("./chat/useChat", () => ({ useChatLive: () => [] }));
vi.mock("./UpdateNotice", () => ({ UpdateNotice: () => null }));
vi.mock("./editor/FolderPicker", async (orig) => ({ ...(await orig<object>()), FolderPicker: () => null }));

const store = new Map<string, string>();
vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, String(v)); }, removeItem: (k: string) => { store.delete(k); } });
vi.stubGlobal("navigator", { userAgent: "Linux", platform: "Linux x86_64" });
vi.stubGlobal("window", new EventTarget());
const doc = { hidden: false, querySelector: () => null, body: { style: {} }, documentElement: { style: {} } };
vi.stubGlobal("document", doc);

const { Sidebar } = await import("./Sidebar");

// ---- the hook runtime (from SidebarBehind.test.tsx) ----
let root: () => ReactNode = () => null;
const insts = new Map<string, Inst>();
const unmount = (inst: Inst) => { for (const s of inst.slots) if ((s as EffectSlot)?.effect) (s as EffectSlot).cleanup?.(); };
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
/** The rows under Projects: "<name>", with " · <the dot's class> · <its title>" when it has a dot; the colour dot's colour. */
const rows = () => findAll(tree, (f) => f.type === "a" && String(f.props.href ?? "").startsWith("#/project/")).map((a) => {
  const dot = findAll(a.props.children as ReactNode, (f) => String(f.props.className ?? "").startsWith("work-dot"))[0];
  const name = findAll(a.props.children as ReactNode, (f) => f.type === "span" && f.props.className === undefined)[0];
  return `${name ? textOf(name.props.children as ReactNode) : ""}${dot ? ` · ${String(dot.props.className)} · ${String(dot.props.title)}` : ""}`;
});
const colours = () => findAll(tree, (f) => f.type === "a" && String(f.props.href ?? "").startsWith("#/project/")).map((a) =>
  (findAll(a.props.children as ReactNode, (f) => f.props.className === "dot")[0]?.props.style as { background?: string } | undefined)?.background);

/** The chat's notice, as a chat turn that starts or ends sends it. */
async function chatChanged() { for (const f of [...state.chatChanged]) f(); await settle(); }

const project = (id: string, name: string, color: string): Project =>
  ({ id, name, color, status: "active", number: "1", key: id.toUpperCase(), defaultBranch: "main", openTasks: 0, doneTasks: 0, updatedAt: 1, aiCostUsdMicros: 0, aiUnknownCostRuns: 0, worktreeCopy: [], worktreeInstall: false,
    screenshots: { on: true, sizes: [{ name: "Desktop", width: 1280, height: 800 }], bothThemes: false, fullPage: false }, previewCommand: null, previewStartSecs: 120 });
const coord = (projectId: string, key: string, s: CoordinatorState["state"]): CoordinatorState =>
  ({ projectId, key, name: `${key} Coordinator`, threadId: `th-${key}`, state: s, working: s === "working", handed: false });
const PROJECTS = [project("ga", "Gizai", "var(--c-blue)"), project("bo", "BOAL Extrusion", "var(--c-orange)"), project("ht", "Hersir trimmed", "var(--c-yellow)")];
const idle = () => PROJECTS.map((p) => coord(p.id, p.key, "idle"));
const with_ = (id: string, s: CoordinatorState["state"]) => idle().map((c) => (c.projectId === id ? coord(id, c.key, s) : c));

async function show() {
  root = () => <Sidebar route={{ page: "tasks" }} youId="u1" />;
  render();
  await settle();
}

beforeEach(() => {
  vi.useFakeTimers();
  for (const [k, inst] of insts) { unmount(inst); insts.delete(k); }
  h.effects.length = 0;
  store.clear(); state.reads.length = 0; state.chatChanged.clear(); doc.hidden = false;
  state.data = { projects: PROJECTS, tasks: [], threads: [], notes: [], users: [], coordinators: idle(),
    team: { id: "t1", name: "Software", members: [], states: [], labels: [] } };
});
afterEach(() => { root = () => null; render(); vi.useRealTimers(); });

describe("Projects follows its Coordinators without a reload (HT-79)", () => {
  it("listens to the chat's notice while it shows, and stops when it goes", async () => {
    await show();
    expect(state.chatChanged.size).toBeGreaterThan(0);
    root = () => null;
    render();
    await settle();
    expect(state.chatChanged.size).toBe(0);
  });

  it("a Coordinator that starts working moves its project to the top with a green dot, on the chat's notice", async () => {
    await show();
    expect(rows()).toEqual(["Gizai", "BOAL Extrusion", "Hersir trimmed"]);
    // the backend's answer changes, but nothing asked again yet: the rows stay as they were
    state.data.coordinators = with_("ht", "working");
    render();
    await settle();
    expect(rows()).toEqual(["Gizai", "BOAL Extrusion", "Hersir trimmed"]);
    // the turn's start is the chat's notice: the Coordinators are read again and the project moves
    await chatChanged();
    expect(state.reads).toContain("coordinators");
    expect(rows()).toEqual(["Hersir trimmed · work-dot live · HT Coordinator is working", "Gizai", "BOAL Extrusion"]);
  });

  it("starts waiting, then idle again: the dot turns orange, then the project goes back to its place and the dot goes", async () => {
    await show();
    state.data.coordinators = with_("ht", "working");
    await chatChanged();
    expect(rows()[0]).toBe("Hersir trimmed · work-dot live · HT Coordinator is working");
    // another project's Coordinator starts waiting for you: it goes above the working one
    state.data.coordinators = with_("ht", "working").map((c) => (c.projectId === "bo" ? coord("bo", "BO", "waits") : c));
    await chatChanged();
    expect(rows()).toEqual(["BOAL Extrusion · work-dot hold · BO Coordinator waits for you", "Hersir trimmed · work-dot live · HT Coordinator is working", "Gizai"]);
    // both idle again
    state.data.coordinators = idle();
    await chatChanged();
    expect(rows()).toEqual(["Gizai", "BOAL Extrusion", "Hersir trimmed"]);
  });

  it("each project keeps its own colour dot through it all, the orange project too", async () => {
    await show();
    expect(colours()).toEqual(["var(--c-blue)", "var(--c-orange)", "var(--c-yellow)"]);
    state.data.coordinators = with_("bo", "working");
    await chatChanged();
    expect(rows()[0]).toBe("BOAL Extrusion · work-dot live · BO Coordinator is working");
    expect(colours()).toEqual(["var(--c-orange)", "var(--c-blue)", "var(--c-yellow)"]);
  });
});
