// GA-421 QA: a page opened again shows its last answers at once (lib/share.ts keeps them, useData shows them in the first
// render after the mount), asks again in the background, and the fresh answer replaces them; an equal answer draws nothing
// again; another workspace (another host, this computer, a host back after being offline) never shows a kept answer of
// the one before.
//
// The real TasksPage (the Board) and a small component that uses useData render with React itself (react-dom/client) into
// a stand-in DOM, as in pages/WriteReloads.test.tsx. Only Tauri is faked: `invoke` of @tauri-apps/api/core records each
// backend call and answers it, or, as over a slow relay, holds it until the test lets it answer (`release`); each call is
// answered by the workspace it was sent to. src/api.ts, lib/share.ts, lib/useData.ts and lib/hosts.ts are the real ones.
import { act, type ReactNode, useEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Host, Member, Task, Team, WorkflowState } from "../types";

// ---- a stand-in DOM, as much of it as React DOM and the board use (from pages/WriteReloads.test.tsx) ----
const HTML = "http://www.w3.org/1999/xhtml";
type Listener = { f: (e: unknown) => void; capture: boolean };
class FakeNode {
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  nodeValue: string | null = null;
  dataset: Record<string, string> = {};
  scrollWidth = 0;
  clientWidth = 0;
  scrollTop = 0;
  scrollHeight = 0;
  clientHeight = 0;
  hidden = false;
  constructor(public nodeType: number, public nodeName: string, public ownerDocument: FakeNode | null, public namespaceURI = HTML) {}
  get tagName() { return this.nodeName; }
  get firstChild(): FakeNode | null { return this.childNodes[0] ?? null; }
  get lastChild(): FakeNode | null { return this.childNodes[this.childNodes.length - 1] ?? null; }
  get nextSibling(): FakeNode | null { const p = this.parentNode; return p ? p.childNodes[p.childNodes.indexOf(this) + 1] ?? null : null; }
  get textContent(): string { return this.nodeType === 3 ? this.nodeValue ?? "" : this.childNodes.map((c) => c.textContent).join(""); }
  set textContent(t: string) {
    for (const c of this.childNodes) c.parentNode = null;
    this.childNodes = [];
    if (t) this.appendChild(doc.createTextNode(t));
  }
  get options() { return this.all().filter((n) => n.nodeName === "OPTION"); }
  appendChild(c: FakeNode) { return this.insertBefore(c, null); }
  insertBefore(c: FakeNode, ref: FakeNode | null) {
    c.parentNode?.removeChild(c);
    const i = ref ? this.childNodes.indexOf(ref) : -1;
    if (i < 0) this.childNodes.push(c); else this.childNodes.splice(i, 0, c);
    c.parentNode = this;
    return c;
  }
  removeChild(c: FakeNode) { this.childNodes.splice(this.childNodes.indexOf(c), 1); c.parentNode = null; return c; }
  setAttribute(k: string, v: unknown) { this.attrs.set(k, String(v)); }
  setAttributeNS(_ns: string, k: string, v: unknown) { this.attrs.set(k, String(v)); }
  removeAttribute(k: string) { this.attrs.delete(k); }
  removeAttributeNS(_ns: string, k: string) { this.attrs.delete(k); }
  getAttribute(k: string) { return this.attrs.get(k) ?? null; }
  hasAttribute(k: string) { return this.attrs.has(k); }
  addEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), { f, capture }]);
  }
  removeEventListener(type: string, f: (e: unknown) => void) { this.listeners.set(type, (this.listeners.get(type) ?? []).filter((l) => l.f !== f)); }
  contains(n: FakeNode | null) { for (let x = n; x; x = x.parentNode) if (x === this) return true; return false; }
  hasFocus() { return true; }
  scrollIntoView() {}
  focus() {}
  blur() {}
  getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
const winListeners = new Map<string, ((e: unknown) => void)[]>();
const win = {
  document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1, innerWidth: 1280, innerHeight: 800,
  location: { hash: "#/tasks" },
  Document: { [Symbol.hasInstance]: (x: unknown) => (x as FakeNode | null)?.nodeType === 9 },
  Node: { [Symbol.hasInstance]: (x: unknown) => x instanceof FakeNode },
  Element: { [Symbol.hasInstance]: (x: unknown) => (x as FakeNode | null)?.nodeType === 1 },
  HTMLElement: { [Symbol.hasInstance]: (x: unknown) => (x as FakeNode | null)?.nodeType === 1 && (x as FakeNode).namespaceURI === HTML },
  SVGElement: { [Symbol.hasInstance]: (x: unknown) => (x as FakeNode | null)?.nodeType === 1 && (x as FakeNode).namespaceURI !== HTML },
  Window: { [Symbol.hasInstance]: (x: unknown) => x === win },
  getComputedStyle: () => ({ transform: "none", transformOrigin: "0 0", overflow: "visible", overflowX: "visible", overflowY: "visible",
    position: "static", getPropertyValue: () => "" }),
  addEventListener(t: string, f: (e: unknown) => void) { winListeners.set(t, [...(winListeners.get(t) ?? []), f]); },
  removeEventListener(t: string, f: (e: unknown) => void) { winListeners.set(t, (winListeners.get(t) ?? []).filter((x) => x !== f)); },
  dispatchEvent(e: { type: string }) { for (const f of winListeners.get(e.type) ?? []) f(e); return true; },
};
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win });
const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, String(v)); },
  removeItem: (k: string) => { store.delete(k); }, clear: () => store.clear(), key: () => null, get length() { return store.size; },
});
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

// ---- Tauri, faked: the backend's calls, held while the relay is slow, and its events ----
type Call = { cmd: string; args: unknown; host: string; done: boolean; answer: () => void; fail: (e: unknown) => void };
const h = vi.hoisted(() => ({
  /** Every backend call, in order. */
  calls: [] as Call[],
  /** What the backend answers, by command, for the workspace the call went to; a command without one answers []. */
  answers: {} as Record<string, (args: unknown, host: string) => unknown>,
  /** The relay is slow: workspace reads wait until the test releases them. The window's own commands (hosts,
   *  host_select) answer at once. */
  hold: false,
  /** The workspace the backend forwards to (host_select). */
  host: "mac",
  events: new Map<string, Set<(e: { payload: unknown }) => void>>(),
}));
vi.mock("@tauri-apps/api/core", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  return {
    ...real,
    invoke: (cmd: string, args?: unknown) => new Promise((ok, fail) => {
      const c: Call = {
        cmd, args, host: h.host, done: false,
        answer: () => {
          if (c.done) return;
          c.done = true;
          try { const a = h.answers[cmd]; ok(a ? a(args, c.host) : []); } catch (e) { fail(e); }
        },
        fail: (e) => { if (!c.done) { c.done = true; fail(e); } },
      };
      h.calls.push(c);
      if (!h.hold || cmd === "hosts" || cmd === "host_select") c.answer();
    }),
  };
});
vi.mock("@tauri-apps/api/event", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  return {
    ...real,
    listen: (name: string, f: (e: { payload: unknown }) => void) => {
      const set = h.events.get(name) ?? new Set();
      h.events.set(name, set);
      set.add(f);
      return Promise.resolve(() => { set.delete(f); });
    },
  };
});

let frames = new Map<number, (t: number) => void>();
let nextFrame = 1;
vi.stubGlobal("requestAnimationFrame", (f: (t: number) => void) => { const id = nextFrame++; frames.set(id, f); return id; });
vi.stubGlobal("cancelAnimationFrame", (id: number) => { frames.delete(id); });

const { createRoot } = await import("react-dom/client");
const { TasksPage } = await import("./TasksPage");
const { useData } = await import("../lib/useData");
const { forgetKept, keptAnswer } = await import("../lib/share");
const hosts = await import("../lib/hosts");
const api = await import("../api");

// ---- the data the backend gives ----
const YOU = "you";
const state = (id: string, name: string, category: string, sortKey: string): WorkflowState => ({ id, name, category, sortKey });
const member = (actorId: string, name: string, kind: string, roleKey: string, isLead = false): Member => ({
  actorId, name, kind, roleKey, handle: name.toLowerCase(), status: "active", isLead, allowedTools: [], chatEnabled: isLead,
});
const TEAM: Team = {
  id: "team1", name: "Team", labels: [],
  states: [state("todo", "Todo", "unstarted", "a"), state("doing", "In Progress", "started", "b"), state("done", "Done", "completed", "c")],
  members: [member(YOU, "You", "human", "owner"), member("lead", "Team Lead", "agent", "lead", true)],
};
const task = (n: number, stateId: string, title: string): Task => {
  const s = TEAM.states.find((x) => x.id === stateId)!;
  return {
    id: `t${n}`, identifier: `GA-${n}`, projectId: "p1", projectName: "Gizai", title, descriptionMd: "",
    stateId, stateName: s.name, stateCategory: s.category, priority: 2, labels: [], bounceCount: 0, failCount: 0, sortKey: `k${n}`,
    testing: true, createdAt: n, updatedAt: n, byHand: false, screenshots: null,
  };
};
/** Each workspace's cards: this computer's ("mac") and the host's ("pc"). */
let cards: Record<string, Task[]> = {};
const project = { id: "p1", key: "GA", name: "Gizai", color: null, repoUrl: null };
const hostOf = (id: string, name: string, st: Host["state"], projects = [project]): Host =>
  ({ id, name, state: st, offlineSince: st === "offline" ? 1 : null, inbox: 0, projects, message: null });
const MAC = hostOf("mac", "MacBook", "this");
const PC = (st: Host["state"] = "connected") => hostOf("pc", "PC", st);

function answer() {
  h.answers = {
    app_info: () => ({ version: "0", data_dir: "/tmp", selftest: false, you_id: YOU }),
    get_team: () => TEAM,
    list_teams: () => [{ id: TEAM.id, name: TEAM.name }],
    list_tasks: (_args, host) => (cards[host] ?? []).map((t) => ({ ...t })),
    list_projects: () => [{ id: "p1", number: "1", key: "GA", name: "Gizai", status: "active", defaultBranch: "main", openTasks: 3, doneTasks: 1,
      updatedAt: 1, aiCostUsdMicros: 0, aiUnknownCostRuns: 0, worktreeCopy: [], worktreeInstall: false,
      screenshots: { on: false, sizes: [], bothThemes: false, fullPage: false }, previewCommand: null, previewStartSecs: 120 }],
    // HT-31: no Chief, so the Tasks page has no Chief's text box (its CodeMirror needs a DOM this stand-in hasn't)
    chat_agent: () => null,
    list_users: () => [{ id: YOU, name: "You", kind: "human" }],
    hosts: () => [MAC, PC()],
    host_select: (args) => { h.host = (args as { hostId: string }).hostId; return null; },
  };
}

/** A write on the backend sent `rows-changed` for `table`. */
function rowsChanged(table: string) {
  for (const f of [...(h.events.get("rows-changed") ?? [])]) f({ payload: { table } });
}

let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
/** Lets the answers that may come in come in, and React draw them. */
async function settle() {
  await act(async () => { for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0)); });
}
/** Opens a page: React draws it and runs its effects, and nothing more (no answer is waited for). */
async function open(el: ReactNode) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(el); });
}
async function close() {
  await act(async () => { root?.unmount(); });
  root = null;
  container?.parentNode?.removeChild(container);
}
/** The calls held so far answer (one round trip over the relay). */
async function release() {
  const held = h.calls.filter((c) => !c.done);
  await act(async () => { for (const c of held) c.answer(); });
  await settle();
}
const shown = () => container.textContent;
const column = (name: string) => container.all().find((n) => n.getAttribute("data-col") === name)?.textContent ?? "";
const since = (from: number, cmd: string) => h.calls.slice(from).filter((c) => c.cmd === cmd).length;
const Board = () => <TasksPage initialView="board" onNewTask={() => {}} />;

// ---- a component that shows what useData gives, render by render ----
type Seen = { renders: unknown[]; commits: unknown[]; error: string | null; data: unknown };
function Probe({ fetch, deps, seen }: { fetch: () => Promise<unknown>; deps?: unknown[]; seen: Seen }) {
  const { data, error } = useData(fetch, deps);
  seen.renders.push(data);
  seen.data = data;
  seen.error = error;
  useEffect(() => { seen.commits.push(data); });
  return <i>{JSON.stringify(data)}</i>;
}
const newSeen = (): Seen => ({ renders: [], commits: [], error: null, data: undefined });

/** Shows the window on `id`'s workspace, as the rail does, and waits until it has switched. */
async function selectHost(id: string) {
  await act(async () => { await hosts.select(id); });
  await settle();
  expect(hosts.workspaceOf(snapshot()).switching).toBe(false);
}
let snap: Parameters<typeof hosts.workspaceOf>[0] | null = null;
const snapshot = () => snap!;
function Watch() { snap = hosts.useWorkspace(); return null; }
let watchEl: FakeNode;
let watchRoot: ReturnType<typeof createRoot> | null = null;
/** Roots a test renders beside the page (the sidebar); afterEach unmounts one a failed test left, so its data hooks and
 *  useData's notice timer don't carry over into the next test. */
let sides: ReturnType<typeof createRoot>[] = [];

beforeEach(async () => {
  h.calls = [];
  h.hold = false;
  h.host = "mac";
  store.clear();
  frames = new Map();
  cards = {
    mac: [task(1, "todo", "Mac card one"), task(2, "doing", "Mac card two")],
    pc: [task(1, "todo", "PC card one"), task(2, "doing", "PC card two"), task(3, "done", "PC card three")],
  };
  answer();
  hosts.resetHosts();
  forgetKept();
  // the workspace as the window sees it (useWorkspace), in a root of its own
  watchEl = doc.createElement("div");
  watchRoot = createRoot(watchEl as unknown as HTMLElement);
  await act(async () => { watchRoot!.render(<Watch />); });
});
afterEach(async () => {
  // a test that faked the clock and failed before it gave it back (settle() below needs real timers)
  vi.useRealTimers();
  h.hold = false;
  for (const c of h.calls) c.answer();
  await act(async () => { for (const s of sides) s.unmount(); });
  sides = [];
  await close();
  await act(async () => { watchRoot?.unmount(); });
  watchRoot = null;
  await settle();
  hosts.resetHosts();
});

describe("the Board page opened again", () => {
  it("opened the first time over a slow relay, it waits: no card until the answers come", async () => {
    h.hold = true;
    await open(<Board />);
    expect(shown()).not.toContain("Mac card one");
    await release();
    expect(shown()).toContain("Mac card one");
  });

  it("opened again, its first render has the kept cards before any answer; the fresh answer then replaces them", async () => {
    await open(<Board />);
    await settle();
    expect(shown()).toContain("Mac card one");
    await close();

    // the relay is slow, and the card was renamed meanwhile
    h.hold = true;
    cards.mac = cards.mac.map((t) => (t.id === "t1" ? { ...t, title: "Mac card one renamed" } : t));
    const from = h.calls.length;
    await open(<Board />);
    // nothing answered yet, and the board is there: the kept answers
    expect(h.calls.slice(from).every((c) => !c.done)).toBe(true);
    expect(shown()).toContain("Mac card one");
    expect(shown()).toContain("Mac card two");
    expect(shown()).not.toContain("renamed");
    // and the page asked again in the background, each read once
    for (const cmd of ["list_tasks", "get_team", "list_projects", "list_users", "list_teams"]) expect(since(from, cmd), cmd).toBe(1);
    await release();
    expect(shown()).toContain("Mac card one renamed");
  });

  it("a card moved on the host while the Board was closed shows in its new column after one round trip", async () => {
    // the sidebar stays open beside the pages, as in the window: its data hook keeps hearing the backend's notices
    // (useData listens only while a data hook is mounted)
    const sideEl = doc.createElement("div");
    const side = createRoot(sideEl as unknown as HTMLElement);
    sides.push(side);
    await act(async () => { side.render(<Probe fetch={() => api.memoryNotes()} seen={newSeen()} />); });
    await open(<Board />);
    await settle();
    expect(column("Todo")).toContain("Mac card one");
    await close();

    // moved to In Progress on the host, with its notice, while no page showed it
    cards.mac = cards.mac.map((t) => (t.id === "t1" ? { ...t, stateId: "doing", stateName: "In Progress", stateCategory: "started" } : t));
    await act(async () => { rowsChanged("tasks"); });
    expect(keptAnswer("list_tasks", { filter: {} })?.old).toBe(true);
    h.hold = true;
    const from = h.calls.length;
    await open(<Board />);
    // at once: the kept board, a moment old
    expect(column("Todo")).toContain("Mac card one");
    expect(since(from, "list_tasks")).toBe(1);
    // one round trip: the answers to the reads the open asked
    await release();
    expect(column("In Progress")).toContain("Mac card one");
    expect(column("Todo")).not.toContain("Mac card one");
    expect(since(from, "list_tasks")).toBe(1);
    await act(async () => { side.unmount(); });
  });

  // GA-424 QA: the tests run no frames, so a notice is told to the hooks by its 100 ms timer. On GitHub's Windows runner
  // setTimeout(0) takes about 15 ms, so release()'s settle() outlasted that timer after the answers had come, and the
  // Board opened after the notice asked list_tasks again at it (while the read was still on its way, the reload joined it,
  // lib/share.ts). Here that time passes on purpose: after the answers (the clock moves past the timer, or 150 ms of real
  // time pass, as in settle() on that runner), or before them (a relay slower than the timer).
  it.each([
    ["the answers come, then the clock moves past the notice's 100 ms timer", "clock"],
    ["the answers come, then more than 100 ms pass before the test looks", "slow machine"],
    ["the relay answers only after the notice's 100 ms timer", "slow relay"],
  ] as const)("the card moved while the Board was closed: also when %s, one list_tasks for its round trip", async (_, how) => {
    const sideEl = doc.createElement("div");
    const side = createRoot(sideEl as unknown as HTMLElement);
    sides.push(side);
    // beside the sidebar's hook, one whose fetch the table map doesn't know (it reloads after any write and is never
    // shared): it shows that the notice's timer has told the hooks
    await act(async () => {
      side.render(<><Probe fetch={() => api.memoryNotes()} seen={newSeen()} /><Probe fetch={() => api.appInfo()} seen={newSeen()} /></>);
    });
    await open(<Board />);
    await settle();
    expect(column("Todo")).toContain("Mac card one");
    await close();

    if (how === "clock") vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    cards.mac = cards.mac.map((t) => (t.id === "t1" ? { ...t, stateId: "doing", stateName: "In Progress", stateCategory: "started" } : t));
    await act(async () => { rowsChanged("tasks"); });
    h.hold = true;
    const from = h.calls.length;
    await open(<Board />);
    // at once: the kept board, a moment old, and one list_tasks asked
    expect(column("Todo")).toContain("Mac card one");
    expect(since(from, "list_tasks")).toBe(1);
    const witness = since(from, "app_info");
    if (how === "slow relay") await act(async () => { await new Promise((r) => setTimeout(r, 150)); });
    // one round trip: the answers to the reads asked so far come
    const held = h.calls.filter((c) => !c.done);
    await act(async () => { for (const c of held) c.answer(); });
    if (how === "clock") {
      await act(async () => { await vi.advanceTimersByTimeAsync(200); });
      vi.useRealTimers();
    }
    if (how === "slow machine") await act(async () => { await new Promise((r) => setTimeout(r, 150)); });
    await settle();
    expect(since(from, "app_info"), "the notice's timer told the hooks").toBeGreaterThan(witness);
    expect(column("In Progress")).toContain("Mac card one");
    expect(column("Todo")).not.toContain("Mac card one");
    expect(since(from, "list_tasks")).toBe(1);
    await act(async () => { side.unmount(); });
  });
});

describe("a hook's kept answer, render by render", () => {
  it("the first render after the mount has the kept answer; an equal fresh answer draws nothing again", async () => {
    const first = newSeen();
    await open(<Probe fetch={() => api.listTasks({})} seen={first} />);
    await settle();
    expect(first.renders[0]).toBeNull();
    const kept = first.data as Task[];
    expect(kept.map((t) => t.title)).toEqual(["Mac card one", "Mac card two"]);
    await close();

    h.hold = true;
    const again = newSeen();
    await open(<Probe fetch={() => api.listTasks({})} seen={again} />);
    expect(again.renders[0]).toEqual(kept);
    expect(again.commits).toHaveLength(1);
    const before = again.data;
    // the same cards again: keep() gives the same object, so nothing commits
    await release();
    expect(again.commits).toHaveLength(1);
    expect(again.data).toBe(before);
    expect(again.error).toBeNull();
  });

  it("a fresh answer that differs replaces the kept one with one more commit", async () => {
    await open(<Probe fetch={() => api.listTasks({})} seen={newSeen()} />);
    await settle();
    await close();
    h.hold = true;
    cards.mac = [...cards.mac, task(9, "todo", "Mac card nine")];
    const seen = newSeen();
    await open(<Probe fetch={() => api.listTasks({})} seen={seen} />);
    expect((seen.renders[0] as Task[]).map((t) => t.id)).toEqual(["t1", "t2"]);
    await release();
    expect(seen.commits).toHaveLength(2);
    expect((seen.data as Task[]).map((t) => t.id)).toEqual(["t1", "t2", "t9"]);
    // the cards that didn't change are the kept objects (keep())
    expect((seen.data as Task[])[0]).toBe((seen.renders[0] as Task[])[0]);
  });

  it("when the background ask fails, the page shows the error as before, and the next open has nothing kept", async () => {
    await open(<Probe fetch={() => api.listTasks({})} seen={newSeen()} />);
    await settle();
    await close();
    h.hold = true;
    const seen = newSeen();
    await open(<Probe fetch={() => api.listTasks({})} seen={seen} />);
    expect(seen.renders[0]).not.toBeNull();
    const asked = h.calls.filter((c) => c.cmd === "list_tasks" && !c.done);
    expect(asked).toHaveLength(1);
    await act(async () => { asked[0].fail("database is locked"); });
    await settle();
    expect(seen.error).toBe("database is locked");
    await close();
    const next = newSeen();
    await open(<Probe fetch={() => api.listTasks({})} seen={next} />);
    expect(next.renders[0]).toBeNull();
  });

  it("other deps show their kept answer at once, before their answer comes", async () => {
    const seen = newSeen();
    container = doc.createElement("div");
    body.appendChild(container);
    root = createRoot(container as unknown as HTMLElement);
    const show = (projectId: string) => act(async () => {
      root!.render(<Probe fetch={() => api.listTasks({ projectId })} deps={[projectId]} seen={seen} />);
    });
    cards.mac = [task(1, "todo", "Mac card one")];
    await show("p1");
    await settle();
    cards.mac = [task(2, "todo", "Mac card two")];
    await show("p2");
    await settle();
    expect((seen.data as Task[])[0].title).toBe("Mac card two");
    h.hold = true;
    await show("p1");
    // p1's kept cards, not p2's, while p1's answer is on its way
    expect((seen.data as Task[])[0].title).toBe("Mac card one");
    await release();
  });

  it("a read that isn't in READS (app_info) is never kept: opened again, it starts empty", async () => {
    await open(<Probe fetch={() => api.appInfo()} seen={newSeen()} />);
    await settle();
    await close();
    h.hold = true;
    const seen = newSeen();
    await open(<Probe fetch={() => api.appInfo()} seen={seen} />);
    expect(seen.renders[0]).toBeNull();
    expect(seen.data).toBeNull();
  });
});

describe("another workspace never shows a kept answer of the one before", () => {
  it("from a host to this computer and back: each opens with none of the other's answers", async () => {
    await act(async () => { hosts.startHosts(); });
    await settle();
    // the window starts on this computer (it has projects of its own)
    expect(snapshot().selected).toBe("mac");

    await selectHost("pc");
    await open(<Board />);
    await settle();
    expect(shown()).toContain("PC card one");
    await close();
    // the same workspace: opened again, the kept cards at once
    h.hold = true;
    await open(<Board />);
    expect(shown()).toContain("PC card one");
    await release();
    await close();
    h.hold = false;

    await selectHost("mac");
    h.hold = true;
    const mac = newSeen();
    await open(<><Board /><Probe fetch={() => api.listTasks({})} seen={mac} /></>);
    expect(shown()).not.toContain("PC card");
    expect(mac.renders[0]).toBeNull();
    await release();
    expect(shown()).toContain("Mac card one");
    expect(shown()).not.toContain("PC card");
    await close();
    h.hold = false;

    await selectHost("pc");
    h.hold = true;
    const pc = newSeen();
    await open(<><Board /><Probe fetch={() => api.listTasks({})} seen={pc} /></>);
    expect(shown()).not.toContain("Mac card");
    expect(shown()).not.toContain("PC card");
    expect(pc.renders[0]).toBeNull();
    await release();
    expect(shown()).toContain("PC card one");
    expect(shown()).not.toContain("Mac card");
  });

  it("an answer of the host the window left, still on its way during the switch, is never kept for this computer", async () => {
    await act(async () => { hosts.startHosts(); });
    await settle();
    await selectHost("pc");
    // a page on PC asks, the relay is slow, and the window switches to this computer meanwhile
    h.hold = true;
    await open(<Probe fetch={() => api.listTasks({})} seen={newSeen()} />);
    await close();
    await selectHost("mac");
    // PC's answer comes after the switch
    await release();
    expect(keptAnswer("list_tasks", { filter: {} })).toBeUndefined();
    const seen = newSeen();
    await open(<Probe fetch={() => api.listTasks({})} seen={seen} />);
    expect(seen.renders[0]).toBeNull();
    await release();
    expect((seen.data as Task[]).map((t) => t.title)).toEqual(["Mac card one", "Mac card two"]);
  });

  it("a host that goes offline and comes back (a new epoch) starts with nothing kept", async () => {
    await act(async () => { hosts.startHosts(); });
    await settle();
    await selectHost("pc");
    await open(<Board />);
    await settle();
    expect(shown()).toContain("PC card one");
    await close();
    const epoch = hosts.workspaceOf(snapshot()).epoch;

    await act(async () => { hosts.putHosts([MAC, PC("offline")]); });
    // while it is offline, a page opened shows no kept answer either (its reads are refused at once)
    const off = newSeen();
    await open(<Probe fetch={() => api.listTasks({})} seen={off} />);
    expect(off.renders[0]).toBeNull();
    await settle();
    expect(off.error).toBe("PC is offline.");
    await close();

    cards.pc = cards.pc.map((t) => ({ ...t, title: `${t.title} after` }));
    await act(async () => { hosts.putHosts([MAC, PC("connected")]); });
    expect(snap!.epoch).toBe(epoch + 1);
    h.hold = true;
    await open(<Board />);
    expect(shown()).not.toContain("PC card one");
    await release();
    expect(shown()).toContain("PC card one after");
  });
});
