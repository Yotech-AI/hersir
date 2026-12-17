// HT-96 QA: what the board's text box (components/BoardAsk.tsx) asks the backend, with a Chief on the board. HT-78 read the
// coding CLIs (chat_clis, which isn't in lib/tables.ts's READS) and the Chief's line (main_chat, then thread_runs_on) with
// useData, so every write read them again: a card's write made 5 calls instead of 2, a contact's or a doc's 1 instead of
// 0, and chat_clis can start the login shell. Now the box asks chat_clis once when the board opens, as the Chief chat does,
// gets the main chat's id once, and reads its line (thread_runs_on) again only after a write that can change it: the main
// chat's own Runs on ("chat_threads"), the Chief's line ("actors"), Settings → Defaults ("settings"). With no Chief, or in
// the web app, the box makes none of these reads. WriteReloads.test.tsx pins the board's calls without a Chief.
//
// As in WriteReloads.test.tsx: the real Sidebar and the real TasksPage (the board) render with React itself into a small
// stand-in DOM; src/api.ts, lib/share.ts, lib/useData.ts and lib/tables.ts are the real ones; only Tauri is faked (`invoke`
// records each backend call and answers it, `listen` keeps the listeners so the test sends `rows-changed` as the backend
// does). The box's own code (chat/Composer.tsx) holds CodeMirror, which needs a DOM this stand-in hasn't: it is a stub that
// draws the `picker` it is given, so the real pill (chat/RunsOnPill.tsx) is on screen with what the Chief answers on.
import { act, type ReactElement, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Member, RunsOn, Task, Team, WorkflowState } from "../types";

// ---- a stand-in DOM, as much of it as React DOM uses (from WriteReloads.test.tsx) ----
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
  /** This node and every node under it, in document order. */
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

// ---- Tauri, faked: the backend's calls and its events ----
const h = vi.hoisted(() => ({
  /** Every backend call, in order: the command and its arguments. */
  calls: [] as { cmd: string; args: unknown }[],
  /** What the backend answers, by command; a command without one answers []. */
  answers: {} as Record<string, (args: unknown) => unknown>,
  /** The event listeners, by event name. */
  events: new Map<string, Set<(e: { payload: unknown }) => void>>(),
  /** The web app (lib/webApp.ts). */
  web: false,
  /** The props the box (the Composer stub) was last drawn with. */
  box: null as null | { picker: ReactElement<{ value: RunsOn | null; onPick: (r: RunsOn) => Promise<void> }>; draftKey: string },
}));
vi.mock("@tauri-apps/api/core", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  return {
    ...real,
    invoke: (cmd: string, args?: unknown) => {
      h.calls.push({ cmd, args });
      const a = h.answers[cmd];
      try { return Promise.resolve(a ? a(args) : []); } catch (e) { return Promise.reject(e); }
    },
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
vi.mock("../lib/webApp", () => ({ isWebApp: () => h.web, markWebApp: () => { h.web = true; } }));
// the box's code without CodeMirror: it draws the pill it is given
vi.mock("../components/chat/Composer", () => ({
  chiefWords: () => ({ label: "Message the Chief", placeholder: "", working: "", phone: "", sendWorking: "", stop: "Stop" }),
  Composer: (p: { picker: ReactNode; draftKey: string }) => {
    h.box = p as typeof h.box;
    return <div className="composer-box composer-tall">{p.picker}</div>;
  },
}));

// ---- frames: requestAnimationFrame waits until the test runs a frame ----
let frames = new Map<number, (t: number) => void>();
let nextFrame = 1;
vi.stubGlobal("requestAnimationFrame", (f: (t: number) => void) => { const id = nextFrame++; frames.set(id, f); return id; });
vi.stubGlobal("cancelAnimationFrame", (id: number) => { frames.delete(id); });
function runFrame() { const due = frames; frames = new Map(); for (const f of due.values()) f(0); }

const { createRoot } = await import("react-dom/client");
const { Sidebar } = await import("../components/Sidebar");
const { TasksPage } = await import("./TasksPage");
const { forgetKept } = await import("../lib/share");

// ---- the data a backend gives ----
const YOU = "you";
const state = (id: string, name: string, category: string, sortKey: string): WorkflowState => ({ id, name, category, sortKey });
const member = (actorId: string, name: string, kind: string, roleKey: string, isLead = false): Member => ({
  actorId, name, kind, roleKey, handle: name.toLowerCase(), status: "active", isLead, chatEnabled: isLead,
});
const TEAM: Team = {
  id: "team1", name: "Team", labels: [],
  states: [state("todo", "Todo", "unstarted", "a"), state("doing", "In Progress", "started", "b"), state("done", "Done", "completed", "c")],
  members: [member(YOU, "You", "human", "owner"), member("lead", "Team Lead", "agent", "lead", true), member("fe", "Frontend Agent", "agent", "frontend")],
};
const task = (n: number, stateId: string): Task => ({
  id: `t${n}`, identifier: `GA-${n}`, projectId: "p1", projectName: "Gizai", title: `Card ${n}`, descriptionMd: "",
  stateId, stateName: TEAM.states.find((s) => s.id === stateId)!.name, stateCategory: TEAM.states.find((s) => s.id === stateId)!.category,
  priority: 2, labels: [], bounceCount: 0, failCount: 0, sortKey: `k${n}`, testing: true, createdAt: n, updatedAt: n, byHand: false,
  screenshots: null,
});
/** The Chief (chat_agent): on Claude Code, Opus, high. */
const CHIEF: Member = { ...member("lead", "Chief", "agent", "lead", true), adapter: "claude_code", model: "opus", effort: "high" } as Member;
const SONNET: RunsOn = { cli: "claude_code", model: "sonnet", effort: "medium" };
const HAIKU: RunsOn = { cli: "claude_code", model: "haiku", effort: "low" };
/** What chat_agent answers (null: no Chief), and what thread_runs_on answers for the main chat. */
let chief: Member | null = CHIEF;
let line: RunsOn = SONNET;
let tasks: Task[] = [];
function answer() {
  h.answers = {
    app_info: () => ({ version: "0", data_dir: "/tmp", selftest: false, you_id: YOU }),
    get_team: () => TEAM,
    list_teams: () => [{ id: TEAM.id, name: TEAM.name }],
    list_tasks: () => tasks.map((t) => ({ ...t })),
    // HT-112: the board's batches: none
    list_batches: () => [],
    list_projects: () => [{ id: "p1", number: "1", key: "GA", name: "Gizai", status: "active", defaultBranch: "main", openTasks: 3, doneTasks: 1,
      updatedAt: 1, aiCostUsdMicros: 0, aiUnknownCostRuns: 0, worktreeCopy: [], worktreeInstall: false,
      screenshots: { on: false, sizes: [], bothThemes: false, fullPage: false }, previewCommand: null, previewStartSecs: 120 }],
    chat_agent: () => chief,
    main_chat: () => ({ id: "main", title: "Chief", main: true }),
    thread_runs_on: () => ({ ...line }),
    chat_clis: () => [{ id: "claude_code", name: "Claude Code", kind: "claude_code", chat: true, why: null }],
    claude_models: () => [],
    set_chief_runs_on: () => null,
    list_users: () => [{ id: YOU, name: "You", kind: "human" }],
    // HT-91: the sidebar foot's Memory row
    memory_size: () => ({ chars: 3114, limit: 10000 }),
    list_chat_threads: () => [],
    live_runs: () => [],
    status_bar: () => [],
    chat_live: () => [],
    update_status: () => null,
    editor_folders: () => [],
    list_terminals: () => [],
  };
}

/** What a write on the backend sends afterwards: `rows-changed` with the table it wrote. */
function rowsChanged(table: string) {
  for (const f of [...(h.events.get("rows-changed") ?? [])]) f({ payload: { table } });
}

let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
/** Lets the answers come in and React draw them. */
async function settle() {
  await act(async () => { for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0)); });
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");
const inBox = (c: string) => container.all().filter((n) => cls(n).includes(c));
/** Waits until the box's code (import() of the stub) is in and the box is drawn, in real time: a module's load isn't a timer. */
async function boxIn() {
  for (let i = 0; i < 400 && inBox("runs-on-pill").length === 0; i++) await settle();
}
async function mount(el: ReactNode) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(el); });
  await settle();
  await act(async () => { runFrame(); });
  await settle();
  if (chief && !h.web) await boxIn();
}
/** The backend calls one write leads to: its notice, a frame, and every answer in. */
async function callsAfterWrite(table: string): Promise<string[]> {
  const from = h.calls.length;
  await act(async () => { rowsChanged(table); });
  await settle();
  await act(async () => { runFrame(); });
  await settle();
  return h.calls.slice(from).map((c) => c.cmd);
}

const Board = () => (
  <>
    <Sidebar route={{ page: "tasks" }} youId={YOU} />
    <TasksPage initialView="board" />
  </>
);
const sorted = (xs: string[]) => [...xs].sort();
/** How often the backend was asked `cmd` so far. */
const count = (cmd: string) => h.calls.filter((c) => c.cmd === cmd).length;
/** The box's three reads. */
const BOX_READS = ["chat_clis", "main_chat", "thread_runs_on"];
const boxReads = (cmds: string[]) => cmds.filter((c) => BOX_READS.includes(c));
/** The pill's text under the board ("Sonnet · Medium"), or null when there is no pill. */
const pillText = () => { const t = inBox("runs-on-pill-text")[0]; return t ? t.textContent : null; };

beforeEach(() => {
  h.calls = [];
  h.web = false;
  h.box = null;
  store.clear();
  doc.hidden = false;
  chief = CHIEF;
  line = SONNET;
  tasks = [task(1, "todo"), task(2, "doing"), task(3, "done")];
  answer();
  frames = new Map();
  // no answers kept from the test before (GA-421): each test's board asks for itself
  forgetKept();
});
afterEach(async () => {
  await act(async () => { root?.unmount(); });
  root = null;
  container?.parentNode?.removeChild(container);
  doc.hidden = false;
  await settle();
});

describe("the board opens with a Chief", () => {
  it("asks chat_clis once, the main chat once and its line once, and the pill under the board shows the main chat's line", async () => {
    await mount(<Board />);
    expect(inBox("runs-on-pill")).toHaveLength(1);
    expect(h.box?.draftKey).toBe("board");
    expect(sorted(boxReads(h.calls.map((c) => c.cmd)))).toEqual(["chat_clis", "main_chat", "thread_runs_on"]);
    expect(h.calls.find((c) => c.cmd === "thread_runs_on")?.args).toEqual({ threadId: "main" });
    expect(pillText()).toMatch(/^Sonnet.* · Medium$/);
  });

  it("asks chat_clis again only when the board opens again: once per board page", async () => {
    await mount(<Board />);
    expect(count("chat_clis")).toBe(1);
    for (const t of ["tasks", "settings", "actors", "chat_threads", "team"]) await callsAfterWrite(t);
    expect(count("chat_clis")).toBe(1);
    // another page, then the board again
    await act(async () => { root!.unmount(); });
    root = null;
    container.parentNode?.removeChild(container);
    await mount(<Board />);
    expect(count("chat_clis")).toBe(2);
  });
});

describe("with a Chief, writes the box's line doesn't show read none of chat_clis, main_chat and thread_runs_on", () => {
  for (const table of ["tasks", "contacts", "docs", "projects", "chat_messages"]) {
    it(`a write to "${table}"`, async () => {
      await mount(<Board />);
      const cmds = await callsAfterWrite(table);
      expect(boxReads(cmds)).toEqual([]);
    });
  }

  it("a card's write costs what it costs without a Chief: list_tasks, status_bar and list_batches (WriteReloads.test.tsx), the box nothing", async () => {
    await mount(<Board />);
    tasks = tasks.map((t) => (t.id === "t1" ? { ...t, title: "Card 1 renamed" } : t));
    expect(sorted(await callsAfterWrite("tasks"))).toEqual(["list_batches", "list_tasks", "status_bar"]);
    expect(container.textContent).toContain("Card 1 renamed");
  });

  // HT-91: a doc's write reads the sidebar foot's Memory count (memory_size), with a Chief or without (WriteReloads.test.tsx)
  it("a contact's write: no backend call at all; a doc's write only the foot's Memory count, as without a Chief", async () => {
    await mount(<Board />);
    expect(await callsAfterWrite("contacts")).toEqual([]);
    expect(await callsAfterWrite("docs")).toEqual(["memory_size"]);
  });

  it("many writes in a row still leave one chat_clis and one main_chat from the board's opening", async () => {
    await mount(<Board />);
    for (const t of ["tasks", "contacts", "docs", "projects", "chat_messages", "runs", "comments", "tasks"]) await callsAfterWrite(t);
    expect([count("chat_clis"), count("main_chat"), count("thread_runs_on")]).toEqual([1, 1, 1]);
  });
});

describe("writes that can change the line read it again, and the pill shows the new line", () => {
  it("Settings → Defaults (\"settings\"): thread_runs_on once, and the pill shows the new line; not chat_clis nor main_chat", async () => {
    await mount(<Board />);
    expect(pillText()).toMatch(/^Sonnet.* · Medium$/);
    line = HAIKU;
    const cmds = await callsAfterWrite("settings");
    expect(boxReads(cmds)).toEqual(["thread_runs_on"]);
    expect(pillText()).toMatch(/^Haiku.* · Low$/);
  });

  it("the Chief's line (\"actors\"): thread_runs_on once, and the pill shows the new line; not chat_clis nor main_chat", async () => {
    await mount(<Board />);
    line = HAIKU;
    const cmds = await callsAfterWrite("actors");
    expect(boxReads(cmds)).toEqual(["thread_runs_on"]);
    expect(pillText()).toMatch(/^Haiku.* · Low$/);
  });

  it("the main chat's own Runs on (\"chat_threads\"): thread_runs_on once, and the pill shows the new line", async () => {
    await mount(<Board />);
    line = HAIKU;
    const cmds = await callsAfterWrite("chat_threads");
    expect(boxReads(cmds)).toEqual(["thread_runs_on"]);
    expect(pillText()).toMatch(/^Haiku.* · Low$/);
  });

  it("a pick in the pill shows at once, before the backend's notice; the line read back after it keeps it", async () => {
    await mount(<Board />);
    const from = h.calls.length;
    await act(async () => { await h.box!.picker.props.onPick(HAIKU); });
    await settle();
    expect(h.calls.slice(from).map((c) => [c.cmd, c.args])).toEqual([["set_chief_runs_on", { runsOn: HAIKU }]]);
    expect(pillText()).toMatch(/^Haiku.* · Low$/);
    // the backend saved it and sends its notice: the line read back is the pick
    line = HAIKU;
    expect(boxReads(await callsAfterWrite("actors"))).toEqual(["thread_runs_on"]);
    expect(pillText()).toMatch(/^Haiku.* · Low$/);
  });
});

describe("no box, none of the box's reads", () => {
  it("without a Chief: no chat_clis, main_chat nor thread_runs_on, when the board opens nor after any write", async () => {
    chief = null;
    await mount(<Board />);
    expect(inBox("runs-on-pill")).toEqual([]);
    for (const t of ["tasks", "contacts", "docs", "projects", "chat_messages", "chat_threads", "settings", "actors"]) await callsAfterWrite(t);
    expect(boxReads(h.calls.map((c) => c.cmd))).toEqual([]);
    expect(count("chat_agent")).toBeGreaterThan(0);
  });

  it("in the web app, with a Chief: no chat_clis, main_chat nor thread_runs_on, when the board opens nor after any write", async () => {
    h.web = true;
    await mount(<Board />);
    expect(inBox("runs-on-pill")).toEqual([]);
    for (const t of ["tasks", "contacts", "docs", "projects", "chat_messages", "chat_threads", "settings", "actors"]) await callsAfterWrite(t);
    expect(boxReads(h.calls.map((c) => c.cmd))).toEqual([]);
  });

  it("a Chief that comes later (a write to \"actors\"): the box shows, and asks chat_clis and the main chat once then", async () => {
    chief = null;
    await mount(<Board />);
    expect(boxReads(h.calls.map((c) => c.cmd))).toEqual([]);
    chief = CHIEF;
    await callsAfterWrite("actors");
    await boxIn();
    expect(inBox("runs-on-pill")).toHaveLength(1);
    expect([count("chat_clis"), count("main_chat"), count("thread_runs_on")]).toEqual([1, 1, 1]);
    expect(pillText()).toMatch(/^Sonnet.* · Medium$/);
    expect(boxReads(await callsAfterWrite("tasks"))).toEqual([]);
  });
});
