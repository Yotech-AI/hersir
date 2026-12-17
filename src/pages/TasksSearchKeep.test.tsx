// GA-190 QA: the Tasks page keeps its filter on this device (localStorage) once typing in the search pauses, not per
// keystroke; a pick in Filters writes at once; leaving the page writes what still waits, so nothing is lost. By design the
// search text itself is kept only while the page shows: what is stored is the filter without its text. GA-372: the project
// is no longer kept at all; it is the page's address (#/tasks/project/<id>), so the page here is drawn as App draws it
// (Routed below), its project following the address the page goes to. HT-42 (Figma hersir-slim, frame 23 Board): the
// project is picked in the top bar's project select, no longer in Filters, and Filters counts and clears the rest. React
// itself renders (react-dom/client) into a small stand-in DOM (there is no DOM library in the project), with the real
// search box, project select, Filters popover and task list; the data hooks answer at once, and timers are fake. Typing
// goes through React's own listeners, an input event per character.
import { act, useState, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Task } from "../types";

// ---- a stand-in DOM, as much of it as React DOM uses (as in components/StreamParses.test.tsx) ----
const HTML = "http://www.w3.org/1999/xhtml";
/** GA-300: the Tasks toolbar's width, and what it needs at fold level 0, 1, 2 and 3 (HT-42); wide enough by default. */
const bar = { have: 0, need: [0, 0, 0, 0] };
type Listener = { f: (e: unknown) => void; capture: boolean };
class FakeNode {
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  nodeValue: string | null = null;
  // data-* through dataset, and widths, as the Tasks toolbar measures itself to fold (GA-300, useFold): the toolbar is
  // bar.have wide and needs bar.need[its data-fold] (its CSS isn't here); everything else fits
  dataset: Record<string, string> = {};
  get scrollWidth() { return this.isBar() ? bar.need[Number(this.dataset.fold ?? 0)] ?? 0 : 0; }
  get clientWidth() { return this.isBar() ? bar.have : 0; }
  // HT-42: the row that folds is the top bar's .board-tools (GA-293's island toolbar is gone)
  isBar() { return (this.getAttribute("class") ?? "").split(" ").includes("board-tools"); }
  // an <input>'s value and type, as React sets and reads them
  declare value?: string;
  declare type?: string;
  // a <select>'s options, as React marks the one picked (the Team select, with two teams: GA-372's tests)
  get options(): FakeNode[] { return this.all().filter((n) => n.nodeName === "OPTION"); }
  constructor(public nodeType: number, public nodeName: string, public ownerDocument: FakeNode | null, public namespaceURI = HTML) {}
  get tagName() { return this.nodeName; }
  get parentElement(): FakeNode | null { return this.parentNode && this.parentNode.nodeType === 1 ? this.parentNode : null; }
  get firstChild(): FakeNode | null { return this.childNodes[0] ?? null; }
  get lastChild(): FakeNode | null { return this.childNodes[this.childNodes.length - 1] ?? null; }
  get nextSibling(): FakeNode | null { const p = this.parentNode; return p ? p.childNodes[p.childNodes.indexOf(this) + 1] ?? null : null; }
  get textContent(): string { return this.nodeType === 3 ? this.nodeValue ?? "" : this.childNodes.map((c) => c.textContent).join(""); }
  set textContent(t: string) {
    for (const c of this.childNodes) c.parentNode = null;
    this.childNodes = [];
    if (t) this.appendChild(doc.createTextNode(t));
  }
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
  closest() { return null; }
  scrollIntoView() {}
  focus() {}
  blur() {}
  getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; }
  /** This node and every node under it, in document order. */
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
  getElementById(id: string) { return this.all().find((n) => n.getAttribute("id") === id) ?? null; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
// React DOM checks, as it loads, whether the browser has the input event (`"oninput" in document`): it does here
(doc as unknown as { oninput: null }).oninput = null;
/** The window's own listeners (the page's Ctrl+B), by event type. */
const onWindow = new Map<string, Set<(e: unknown) => void>>();
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1,
  addEventListener(type: string, f: (e: unknown) => void) { onWindow.set(type, (onWindow.get(type) ?? new Set()).add(f)); },
  removeEventListener(type: string, f: (e: unknown) => void) { onWindow.get(type)?.delete(f); },
  // a team picked (lib/team's pickTeam) tells every page that shows one
  dispatchEvent(e: { type: string }) { for (const f of onWindow.get(e.type) ?? []) f(e); return true; },
  // GA-372: an address with a project that isn't there is replaced by every project's
  location: { hash: "", replace(to: string) { h.calls.push(["replace", [to]]); } },
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
/** HT-42: a ResizeObserver as useFold uses it: what each one watches, and its callback, which a test calls as the browser
 *  does when a watched box changes size. */
const observers: { fit: () => void; watched: FakeNode[]; gone: boolean }[] = [];
vi.stubGlobal("ResizeObserver", class {
  o: { fit: () => void; watched: FakeNode[]; gone: boolean };
  constructor(fit: () => void) { this.o = { fit, watched: [], gone: false }; observers.push(this.o); }
  observe(n: FakeNode) { this.o.watched.push(n); }
  unobserve() {}
  disconnect() { this.o.gone = true; }
});
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** An event at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up). */
function fire(target: FakeNode, type: string) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");
const byLabel = (root: FakeNode, label: string) => root.all().filter((n) => n.getAttribute("aria-label") === label);
const buttonsNamed = (root: FakeNode, text: string) => root.all().filter((n) => n.nodeName === "BUTTON" && n.textContent.trim() === text);

// ---- what the page reads ----
const h = vi.hoisted(() => ({
  /** What the data hooks answer, by the api call they make. */
  data: {} as Record<string, unknown>,
  calls: [] as [string, unknown[]][],
  /** The address the page went to last (go): Routed follows it, as App follows the hash. */
  go: null as null | ((r: { page: string; project?: string }) => void),
  /** The cards the board was drawn with last (a stand-in: the real one needs a browser's drag and drop). */
  board: null as null | Task[],
}));
// The api: the reads the page makes answer with a tag the data hooks look up; anything else never settles.
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const tags: Record<string, string> = { getTeam: "team", listProjects: "projects", listUsers: "people", listTasks: "tasks", listTeams: "teams" };
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { h.calls.push([k, a]); return tags[k] ? { tag: tags[k] } : new Promise(() => {}); };
  }
  return out;
});
// The data hooks answer at once, with the same objects on each render.
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => unknown) => {
    const r = fetch() as { tag?: string } | null;
    const tag = r && typeof r === "object" && "tag" in r ? r.tag : undefined;
    return { data: tag ? h.data[tag] ?? null : null, error: null, reload: () => {}, setData: () => {} };
  },
}));
vi.mock("../components/Board", () => ({ Board: ({ tasks }: { tasks: Task[] }) => { h.board = tasks; return null; } }));
vi.mock("../lib/useLiveRuns", () => { const none: never[] = []; return { useLiveRuns: () => none }; });
vi.mock("../router", async (orig) => ({ ...(await orig<Record<string, unknown>>()), go: (...a: unknown[]) => { h.calls.push(["go", a]); h.go?.(a[0] as { page: string; project?: string }); } }));

const { createRoot } = await import("react-dom/client");
const { TasksPage, KEEP_AFTER_MS } = await import("./TasksPage");
const { ASK_CHIEF_FOR_CARD, clearTyped, peekTyped } = await import("../lib/askChief");

// ---- the data ----
const team = { id: "team", name: "Software", labels: [{ id: "l1", name: "Bug", color: null }],
  members: [{ actorId: "be", name: "Backend Agent", kind: "agent", roleKey: "backend", status: "active", handle: "be", isLead: false, allowedTools: [], chatEnabled: false }],
  states: [{ id: "todo", name: "Todo", category: "unstarted", sortKey: "a" }, { id: "ip", name: "In progress", category: "in_progress", sortKey: "b" }] };
const projects = [{ id: "p1", name: "Gizai", key: "GA", color: "#4f46e5" }, { id: "p2", name: "Website", key: "WEB", color: null }];
const people = [{ id: "u1", name: "Jeffrey" }];
const card = (id: string, title: string, over: Partial<Task>): Task => ({ id, identifier: id.toUpperCase(), title, descriptionMd: "", stateId: "todo",
  stateName: "Todo", stateCategory: "unstarted", priority: 0, assigneeId: null, assigneeName: null, assigneeKind: null, labels: [], hold: null,
  bounceCount: 0, failCount: 0, sortKey: "a", testing: true, createdAt: 0, updatedAt: 0, projectId: "p1", byHand: false, screenshots: null, ...over } as Task);
const tasks = [
  card("ga-1", "Fix the login page", { assigneeId: "u1", assigneeName: "Jeffrey", assigneeKind: "person", updatedAt: 6 }),
  card("ga-2", "Login page copy", { stateId: "ip", stateName: "In progress", stateCategory: "in_progress", updatedAt: 5 }),
  card("web-3", "Landing page", { projectId: "p2", updatedAt: 4 }),
  card("ga-4", "Logout button", { assigneeId: "be", assigneeName: "Backend Agent", assigneeKind: "agent", updatedAt: 3 }),
  card("web-5", "Login page for partners", { projectId: "p2", assigneeId: "u1", assigneeName: "Jeffrey", assigneeKind: "person", updatedAt: 2 }),
];

// ---- localStorage, every write recorded ----
let store: Map<string, string>;
let ls: { getItem: ReturnType<typeof vi.fn>; setItem: ReturnType<typeof vi.fn>; removeItem: ReturnType<typeof vi.fn> };
const writes = () => [...ls.setItem.mock.calls.map(([k, v]) => ["set", k, v]), ...ls.removeItem.mock.calls.map(([k]) => ["remove", k])];
const setsOf = (k: string) => ls.setItem.mock.calls.filter(([key]) => key === k).map(([, v]) => v);
const removesOf = (k: string) => ls.removeItem.mock.calls.filter(([key]) => key === k).length;

beforeEach(() => {
  store = new Map();
  ls = {
    getItem: vi.fn((k: string) => store.get(k) ?? null),
    setItem: vi.fn((k: string, v: string) => void store.set(k, String(v))),
    removeItem: vi.fn((k: string) => void store.delete(k)),
  };
  vi.stubGlobal("localStorage", ls);
  h.data = { team, projects, people, tasks };
  h.calls.length = 0;
  h.go = null;
  h.board = null;
  // on before the page mounts, so its setTimeout is the fake one
  vi.useFakeTimers();
});
afterEach(async () => {
  if (root) await unmount();
  vi.useRealTimers();
  clearTyped();
});

// ---- the page ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
function mount(el: ReactNode) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  act(() => { root!.render(el); });
}
/** The page as App draws it (GA-372): its project is the address's, and a go() from it (a project picked in Filters, All
 *  projects, Clear filters) changes the address and with it the project. The page itself stays, as App keys it by page. */
function Routed({ start, view = "list" }: { start?: string; view?: "list" | "board" }) {
  const [project, setProject] = useState(start);
  // HT-14: Ask the Chief for a card goes to the chat, where App draws no Tasks page; here the page stays, as it was
  h.go = (r) => { if (r.page !== "chat") setProject(r.project); };
  return <TasksPage initialView={view} project={project} />;
}
/** The Tasks page, the list: every project's (#/tasks), or `project`'s (#/tasks/project/<id>). */
const mountTasks = (project?: string) => mount(<Routed start={project} />);
/** The addresses the page went to. */
const went = () => h.calls.filter(([k]) => k === "go").map(([, a]) => a[0]);
async function unmount() {
  await act(async () => { root!.unmount(); });
  root = null;
  container.parentNode?.removeChild(container);
}
const search = () => byLabel(container, "Search tasks")[0]!;
/** Types one character more: the box holds `value`, and the browser sends an input event. */
function key(value: string) {
  const box = search();
  act(() => { box.type = "search"; box.value = value; fire(box, "input"); });
}
const wait = (ms: number) => act(() => { vi.advanceTimersByTime(ms); });
/** The task rows shown, by identifier. */
const rows = () => container.all().filter((n) => cls(n).includes("task-row")).map((n) => n.all().find((c) => cls(c).includes("id"))!.textContent);
/** What the page's search should show for `q` (as lib/taskView matches it: identifier and title, any case). */
const matching = (q: string, among = tasks) => among.filter((t) => `${t.identifier} ${t.title}`.toLowerCase().includes(q.toLowerCase())).map((t) => t.identifier);
const filtersButton = () => container.all().find((n) => n.nodeName === "BUTTON" && /^Filters/.test(n.textContent.trim()))!;
const openFilters = () => act(() => { fire(filtersButton(), "click"); });
const pick = (name: string) => act(() => { fire(buttonsNamed(byLabel(container, "Filters").find((n) => n.getAttribute("role") === "menu")!, name)[0]!, "click"); });
/** HT-42: the project select in the top bar, its menu while open, and the project it shows. */
const projectSelect = () => container.all().find((n) => cls(n).includes("proj-select"))!;
const projectMenu = () => byLabel(container, "Project").find((n) => n.getAttribute("role") === "menu");
const shownProject = () => projectSelect().textContent;
const openProjects = () => act(() => { fire(projectSelect(), "click"); });
/** Picks `name` in the project select (All projects or a project): opens it and clicks it; the menu closes. */
function pickProject(name: string) {
  if (!projectMenu()) openProjects();
  act(() => { fire(buttonsNamed(projectMenu()!, name)[0]!, "click"); });
}
/** The ticked lines of an open menu. */
const tickedIn = (menu: FakeNode) => menu.all().filter((n) => n.nodeName === "BUTTON" && n.all().some((c) => cls(c).includes("tick"))).map((n) => n.textContent);

const TEXT = "login page";
const GAP = 50;
/** Types `text` a character at a time, `gap` ms apart; checks after each character that nothing was written yet and the list
 *  shows what matches. */
function typeQuickly(text: string, gap = GAP, among = tasks) {
  for (let i = 1; i <= text.length; i++) {
    if (i > 1) wait(gap);
    key(text.slice(0, i));
    expect(search().value).toBe(text.slice(0, i));
    expect(rows().sort()).toEqual(matching(text.slice(0, i), among).sort());
    expect(writes(), `after ${i} characters`).toEqual([]);
  }
}

describe("the Tasks page keeps its filter once typing pauses (GA-190)", () => {
  it("writes nothing while 10 characters are typed 50 ms apart, the list filtering at each; once typing pauses for KEEP_AFTER_MS it writes once, the filter without its text", () => {
    expect(KEEP_AFTER_MS).toBe(400);
    mountTasks();
    expect(rows().sort()).toEqual(tasks.map((t) => t.identifier).sort());
    // opening the page writes nothing
    expect(writes()).toEqual([]);

    expect(TEXT).toHaveLength(10);
    typeQuickly(TEXT);
    expect(rows().sort()).toEqual(["GA-1", "GA-2", "WEB-5"]);
    // 450 ms of typing, nothing written

    // a pause just short of KEEP_AFTER_MS: still nothing
    wait(KEEP_AFTER_MS - 1);
    expect(writes()).toEqual([]);
    // then the write, once: the filter without its search text (nothing else is on: an empty filter); no project is kept
    // (GA-372), and with none stored there is nothing to clear
    wait(1);
    expect(setsOf("gizai-task-filter")).toEqual(["{}"]);
    expect(setsOf("gizai-task-project")).toEqual([]);
    expect(removesOf("gizai-task-project")).toBe(0);
    expect(writes()).toHaveLength(1);
    expect(store.get("gizai-task-filter")).not.toContain("login");
    // nothing more as time goes on, and the search still shows what was typed
    wait(10_000);
    expect(writes()).toHaveLength(1);
    expect(search().value).toBe(TEXT);
    expect(rows().sort()).toEqual(["GA-1", "GA-2", "WEB-5"]);
  });

  it("on a project's tasks with an assignee kept, typing writes the assignee again once it pauses (and never the text, nor the project)", () => {
    store.set("gizai-task-filter", JSON.stringify({ assigneeId: "u1" }));
    mountTasks("p1");
    // HT-42: the project is the project select's, Filters counts the rest
    expect(shownProject()).toBe("Gizai");
    expect(filtersButton().textContent).toBe("Filters: 1");
    expect(rows()).toEqual(["GA-1"]);
    expect(writes()).toEqual([]);

    typeQuickly("fix the l", 30, tasks.filter((t) => t.projectId === "p1" && t.assigneeId === "u1"));
    expect(writes()).toEqual([]);
    wait(KEEP_AFTER_MS);
    expect(setsOf("gizai-task-filter")).toEqual([JSON.stringify({ assigneeId: "u1" })]);
    expect(setsOf("gizai-task-project")).toEqual([]);
    expect(writes()).toHaveLength(1);
    wait(10_000);
    expect(writes()).toHaveLength(1);
    // the project stays the address's: nothing went anywhere
    expect(went()).toEqual([]);
  });

  it("a pick in Filters writes at once, without waiting for the timer, and leaves no write waiting; a project is the address, never written", () => {
    mountTasks();
    openFilters();
    expect(byLabel(container, "Filters").filter((n) => n.getAttribute("role") === "menu")).toHaveLength(1);
    expect(writes()).toEqual([]);

    // a project (GA-372), in the project select since HT-42: its address, and nothing kept for it
    pickProject("Gizai");
    expect(went()).toEqual([{ page: "tasks", project: "p1" }]);
    expect(setsOf("gizai-task-project")).toEqual([]);
    expect(rows().sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    expect(filtersButton().textContent).toBe("Filters");

    // an assignee: at once, the filter without the project
    ls.setItem.mockClear();
    pick("Jeffrey");
    expect(setsOf("gizai-task-filter")).toEqual([JSON.stringify({ assigneeId: "u1" })]);
    expect(writes()).toHaveLength(1);
    expect(rows()).toEqual(["GA-1"]);
    expect(filtersButton().textContent).toBe("Filters: 1");
    // the project stays: no second address
    expect(went()).toEqual([{ page: "tasks", project: "p1" }]);

    // the timer that a change starts was flushed with it: nothing more later
    wait(10_000);
    expect(writes()).toHaveLength(1);
    expect(store.get("gizai-task-filter")).toBe(JSON.stringify({ assigneeId: "u1" }));
    expect(store.has("gizai-task-project")).toBe(false);
  });

  it("a pick in Filters while typed text waits writes at once, once, and no second write follows when the timer would have run", () => {
    mountTasks();
    typeQuickly("log", 20);
    expect(writes()).toEqual([]);
    openFilters();
    pick("Jeffrey");
    expect(setsOf("gizai-task-filter")).toEqual([JSON.stringify({ assigneeId: "u1" })]);
    expect(writes()).toHaveLength(1);
    // Jeffrey's cards with "log" in them, of every project
    expect(rows().sort()).toEqual(["GA-1", "WEB-5"]);
    wait(10_000);
    expect(writes()).toHaveLength(1);
    expect(search().value).toBe("log");
    // then a project: its address, the text and the assignee kept on the page
    pickProject("Website");
    expect(went()).toEqual([{ page: "tasks", project: "p2" }]);
    expect(rows()).toEqual(["WEB-5"]);
    expect(search().value).toBe("log");
    expect(setsOf("gizai-task-project")).toEqual([]);
  });

  it("leaving the page while a write waits writes it then (nothing is lost), and nothing more when the timers run", async () => {
    mountTasks("p1");
    typeQuickly(TEXT, GAP, tasks.filter((t) => t.projectId === "p1"));
    wait(KEEP_AFTER_MS - 100);
    expect(writes()).toEqual([]);

    await unmount();
    expect(setsOf("gizai-task-filter")).toEqual(["{}"]);
    expect(setsOf("gizai-task-project")).toEqual([]);
    expect(removesOf("gizai-task-project")).toBe(0);
    expect(writes()).toHaveLength(1);
    // the timer was cleared with it
    expect(vi.getTimerCount()).toBe(0);
    vi.advanceTimersByTime(10_000);
    expect(writes()).toHaveLength(1);
  });

  it("leaving the page right after a single keystroke writes too, and with nothing waiting, leaving writes nothing", async () => {
    mountTasks();
    key("x");
    await unmount();
    expect(setsOf("gizai-task-filter")).toEqual(["{}"]);
    expect(writes()).toHaveLength(1);

    ls.setItem.mockClear();
    ls.removeItem.mockClear();
    mountTasks();
    typeQuickly("lo");
    wait(KEEP_AFTER_MS);
    expect(writes()).toHaveLength(1);
    await unmount();
    expect(writes()).toHaveLength(1);
    vi.advanceTimersByTime(10_000);
    expect(writes()).toHaveLength(1);
  });

  it("a page opened again reads back what was kept: the picks in Filters but not the project (GA-372), nor the search text", async () => {
    mountTasks();
    pickProject("Gizai");
    openFilters();
    pick("Jeffrey");
    key("f");
    key("fi");
    key("fix");
    expect(rows()).toEqual(["GA-1"]);
    await unmount();
    expect(store.get("gizai-task-filter")).toBe(JSON.stringify({ assigneeId: "u1" }));
    expect(store.has("gizai-task-project")).toBe(false);
    const before = writes().length;

    // Tasks again (#/tasks, as the sidebar's Tasks opens it): every project's, Jeffrey's
    mountTasks();
    expect(search().value).toBe("");
    expect(filtersButton().textContent).toBe("Filters: 1");
    expect(shownProject()).toBe("All projects");
    expect(rows().sort()).toEqual(["GA-1", "WEB-5"]);
    openFilters();
    const ticks = () => tickedIn(byLabel(container, "Filters").find((n) => n.getAttribute("role") === "menu")!);
    expect(ticks()).toEqual(["Jeffrey"]);
    openProjects();
    expect(tickedIn(projectMenu()!)).toEqual(["All projects"]);
    await unmount();

    // a project's tasks: that project, and the assignee still kept
    mountTasks("p2");
    expect(filtersButton().textContent).toBe("Filters: 1");
    expect(shownProject()).toBe("Website");
    expect(rows()).toEqual(["WEB-5"]);
    openFilters();
    expect(ticks()).toEqual(["Jeffrey"]);
    openProjects();
    expect(tickedIn(projectMenu()!)).toEqual(["Website"]);
    // opening it writes nothing
    expect(writes()).toHaveLength(before);
  });
});

// GA-372 QA: a project's tasks have their own address, #/tasks/project/<id> (on the board #/board/project/<id>; HT-13: the
// Inbox is gone); #/tasks is every project's, so the sidebar's Tasks always shows every project. Since HT-42 (Figma
// hersir-slim, frame 23 Board) the project is the top bar's project select: it shows the project's name (All projects for
// every project's), and its menu has All projects, the team's projects (the one shown ticked) and Open <project>, a link to
// the project's page, where the crumbs had the name and ×. A project picked there goes to its address, All projects to
// #/tasks; Clear filters clears the rest and keeps the project. Nothing of the project is kept on this computer, and a
// project kept there by an older Hersir (gizai-task-project) is cleared once.
describe("a project's tasks have their own address (GA-372)", () => {
  const crumbs = () => container.all().find((n) => cls(n).includes("crumbs"))!;
  /** The project menu's links: its text, where it goes. */
  const links = () => (projectMenu()?.all() ?? []).filter((n) => n.nodeName === "A").map((n) => [n.textContent, n.getAttribute("href")]);
  const menu = () => byLabel(container, "Filters").find((n) => n.getAttribute("role") === "menu")!;
  const ticked = () => tickedIn(menu());

  it("#/tasks/project/<id> shows only that project's cards, its name in the project select, and the select's menu has All projects and Open <project>", () => {
    mountTasks("p1");
    expect(rows().sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    // the crumbs are the page's name alone: no project, no × and no count (HT-42)
    expect(crumbs().textContent).toBe("Tasks");
    expect(crumbs().all().filter((n) => n.nodeName === "A")).toEqual([]);
    expect(shownProject()).toBe("Gizai");
    expect(projectSelect().getAttribute("title")).toBe("Gizai: its tasks");
    // its menu: All projects, the team's projects with this one ticked, and a link to the project's page
    openProjects();
    expect(buttonsNamed(projectMenu()!, "All projects")).toHaveLength(1);
    expect(tickedIn(projectMenu()!)).toEqual(["Gizai"]);
    expect(projectMenu()!.all().filter((n) => n.nodeName === "BUTTON").map((n) => n.textContent)).toEqual(["All projects", "Gizai", "Website"]);
    expect(links()).toEqual([["Open Gizai", "#/project/p1"]]);
    // Filters has no Project section any more and doesn't count it
    expect(filtersButton().textContent).toBe("Filters");
    openFilters();
    expect(ticked()).toEqual(["Anyone"]);
    expect(buttonsNamed(menu(), "Gizai")).toEqual([]);
    expect(buttonsNamed(menu(), "All projects")).toEqual([]);
    expect(menu().textContent).not.toContain("Project");
    // nothing was written or went anywhere to show it
    expect(writes()).toEqual([]);
    expect(went()).toEqual([]);
  });

  it("#/tasks shows every project's cards, with All projects in the project select, ticked in its menu, and no Open link", () => {
    mountTasks();
    expect(rows().sort()).toEqual(tasks.map((t) => t.identifier).sort());
    expect(crumbs().textContent).toBe("Tasks");
    expect(shownProject()).toBe("All projects");
    expect(projectSelect().getAttribute("title")).toBe("Every project's tasks");
    openProjects();
    expect(tickedIn(projectMenu()!)).toEqual(["All projects"]);
    expect(links()).toEqual([]);
    expect(filtersButton().textContent).toBe("Filters");
    openFilters();
    expect(ticked()).toEqual(["Anyone"]);
  });

  it("Open <project> in the project select's menu links to the project's page and closes the menu", () => {
    mountTasks("p2");
    openProjects();
    const open = projectMenu()!.all().find((n) => n.nodeName === "A")!;
    expect([open.textContent, open.getAttribute("href"), cls(open)]).toEqual(["Open Website", "#/project/p2", ["opt"]]);
    act(() => { fire(open, "click"); });
    expect(projectMenu()).toBeUndefined();
  });

  it("a project picked in the project select goes to its address; another project to that one; All projects goes to #/tasks", () => {
    mountTasks();
    pickProject("Gizai");
    expect(went()).toEqual([{ page: "tasks", project: "p1" }]);
    expect(rows().sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    expect(shownProject()).toBe("Gizai");
    // a pick closes the menu
    expect(projectMenu()).toBeUndefined();
    // the same project again: it is there already
    pickProject("Gizai");
    expect(went()).toHaveLength(1);
    pickProject("Website");
    expect(went()).toEqual([{ page: "tasks", project: "p1" }, { page: "tasks", project: "p2" }]);
    expect(rows().sort()).toEqual(["WEB-3", "WEB-5"]);
    expect(shownProject()).toBe("Website");
    pickProject("All projects");
    expect(went()[2]).toEqual({ page: "tasks" });
    expect(rows()).toHaveLength(5);
    expect(shownProject()).toBe("All projects");
    // never kept on this computer
    expect(setsOf("gizai-task-project")).toEqual([]);
    for (const v of setsOf("gizai-task-filter")) expect(JSON.parse(v as string)).not.toHaveProperty("projectId");
  });

  // HT-42: Clear filters clears what Filters holds (and the search) and keeps the project the select shows
  it("Clear filters clears the assignee, the labels and the search, and keeps the project: the page stays at its address", async () => {
    mountTasks();
    pickProject("Website");
    openFilters();
    pick("Jeffrey");
    pick("Bug");
    key("l");
    key("lo");
    // the person, the label and the search; not the project
    expect(filtersButton().textContent).toBe("Filters: 3");
    expect(rows()).toEqual([]);
    const before = went().length;
    act(() => { fire(byLabel(container, "Clear filters")[0]!, "click"); });
    expect(went()).toHaveLength(before);
    expect(shownProject()).toBe("Website");
    expect(rows().sort()).toEqual(["WEB-3", "WEB-5"]);
    expect(filtersButton().textContent).toBe("Filters");
    expect(search().value).toBe("");
    expect(byLabel(container, "Clear filters")).toEqual([]);
    expect(store.get("gizai-task-filter")).toBe("{}");
    // with only a project picked there is nothing to clear: no Clear filters
    await unmount();
    mountTasks("p1");
    expect(byLabel(container, "Clear filters")).toEqual([]);
  });

  it("a person or label picked on a project's tasks keeps that project: the page stays at its address", () => {
    mountTasks("p2");
    openFilters();
    pick("Jeffrey");
    pick("Bug");
    expect(went()).toEqual([]);
    expect(shownProject()).toBe("Website");
    expect(store.get("gizai-task-filter")).toBe(JSON.stringify({ assigneeId: "u1", labelIds: ["l1"] }));
  });

  it("on the board, Open <project>, All projects and a project picked in the select stay on the board: #/board and #/board/project/<id>", () => {
    store.set("gizai-tasks-view", JSON.stringify("board"));
    mount(<Routed start="p1" view="board" />);
    expect(h.board!.map((t) => t.identifier).sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    expect(crumbs().textContent).toBe("Board");
    openProjects();
    expect(links()).toEqual([["Open Gizai", "#/project/p1"]]);
    pickProject("Website");
    expect(went()).toEqual([{ page: "board", project: "p2" }]);
    expect(h.board!.map((t) => t.identifier).sort()).toEqual(["WEB-3", "WEB-5"]);
    pickProject("All projects");
    expect(went()[1]).toEqual({ page: "board" });
  });

  it("the List and Board switch keeps the scope: a project's tasks stay that project's, every project's stay every project's", () => {
    mountTasks("p1");
    // HT-42: Board | List are two text buttons, the view that shows pressed
    const board = buttonsNamed(container, "Board")[0]!, list = buttonsNamed(container, "List")[0]!;
    expect([board.getAttribute("aria-pressed"), list.getAttribute("aria-pressed")]).toEqual(["false", "true"]);
    act(() => { fire(board, "click"); });
    expect(board.getAttribute("aria-pressed")).toBe("true");
    expect(list.getAttribute("aria-pressed")).toBe("false");
    expect(h.board!.map((t) => t.identifier).sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    expect(store.get("gizai-tasks-view")).toBe(JSON.stringify("board"));
    expect(crumbs().textContent).toBe("Board");
    expect(shownProject()).toBe("Gizai");
    act(() => { fire(list, "click"); });
    expect(rows().sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    expect(crumbs().textContent).toBe("Tasks");
    // Ctrl+B both ways
    const ctrlB = () => act(() => { for (const f of onWindow.get("keydown") ?? []) f({ key: "b", ctrlKey: true, metaKey: false, altKey: false, shiftKey: false, target: body, preventDefault() {} }); });
    h.board = null;
    ctrlB();
    expect(store.get("gizai-tasks-view")).toBe(JSON.stringify("board"));
    expect(h.board!.map((t) => t.identifier).sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    expect(shownProject()).toBe("Gizai");
    ctrlB();
    expect(rows().sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    // the switch never changes the address
    expect(went()).toEqual([]);
    expect(setsOf("gizai-task-project")).toEqual([]);
  });

  // HT-31 QA: Ctrl+B typed in the Chief's text box under the page (its CodeMirror editor, .cm-editor) is the editor's own
  // (bold); the page leaves Board and List as they are and doesn't take the key from it
  it("Ctrl+B typed in the Chief's text box leaves Board and List as they are (HT-31)", () => {
    mountTasks("p1");
    act(() => { fire(buttonsNamed(container, "List")[0]!, "click"); });
    expect(store.get("gizai-tasks-view")).toBe(JSON.stringify("list"));
    let prevented = 0;
    const ctrlB = (target: unknown) => act(() => {
      for (const f of onWindow.get("keydown") ?? []) f({ key: "b", ctrlKey: true, metaKey: false, altKey: false, shiftKey: false, target, preventDefault() { prevented += 1; } });
    });
    const inTheBox = { closest: (sel: string) => (sel === ".cm-editor" ? {} : null) };
    ctrlB(inTheBox);
    expect(store.get("gizai-tasks-view")).toBe(JSON.stringify("list"));
    expect(rows().sort()).toEqual(["GA-1", "GA-2", "GA-4"]);
    expect(prevented).toBe(0);
    // outside the box Ctrl+B switches as before
    ctrlB(body);
    expect(store.get("gizai-tasks-view")).toBe(JSON.stringify("board"));
    expect(prevented).toBe(1);
  });

  it("the List and Board switch on every project's tasks stays every project's", async () => {
    mountTasks();
    act(() => { fire(buttonsNamed(container, "Board")[0]!, "click"); });
    expect(h.board).toHaveLength(5);
    act(() => { fire(buttonsNamed(container, "List")[0]!, "click"); });
    expect(rows()).toHaveLength(5);
    expect(shownProject()).toBe("All projects");
    expect(went()).toEqual([]);
  });

  it("a project kept by an older Hersir (gizai-task-project) is cleared once as the page opens, and not shown", async () => {
    store.set("gizai-task-project", "p2");
    store.set("gizai-task-filter", JSON.stringify({ labelIds: ["l1"] }));
    mountTasks();
    expect(removesOf("gizai-task-project")).toBe(1);
    expect(store.has("gizai-task-project")).toBe(false);
    // every project's, the rest of the filter as it was kept
    expect(shownProject()).toBe("All projects");
    expect(filtersButton().textContent).toBe("Filters: 1");
    expect(went()).toEqual([]);
    await unmount();
    // the next time there is nothing left to clear, and nothing is written back
    mountTasks();
    expect(removesOf("gizai-task-project")).toBe(1);
    pickProject("Website");
    await unmount();
    expect(setsOf("gizai-task-project")).toEqual([]);
    expect(store.has("gizai-task-project")).toBe(false);
  });

  it("a project's address with a project that isn't there (removed, another data folder's) is replaced by every project's", () => {
    mountTasks("gone");
    expect(h.calls.filter(([k]) => k === "replace")).toEqual([["replace", ["#/tasks"]]]);
    expect(shownProject()).toBe("All projects");
  });

  it("with two teams, arriving at a project's address picks its team, once; every project's tasks leave the pick as it is", () => {
    h.data = { ...h.data, teams: [{ id: "team", name: "Software" }, { id: "web", name: "Web" }],
      projects: [{ ...projects[0], teamId: "team" }, { ...projects[1], teamId: "web" }] };
    store.set("gizai-team", "team");
    mountTasks();
    expect(store.get("gizai-team")).toBe("team");
    // Website is the Web team's
    act(() => { h.go!({ page: "tasks", project: "p2" }); });
    expect(setsOf("gizai-team")).toEqual(["web"]);
    // once: a team picked after that stays picked, on the same project's address
    act(() => { store.set("gizai-team", "team"); win.dispatchEvent({ type: "gizai-team-changed" }); });
    expect(setsOf("gizai-team")).toEqual(["web"]);
    // the project of the team picked: nothing to pick
    act(() => { h.go!({ page: "tasks", project: "p1" }); });
    expect(setsOf("gizai-team")).toEqual(["web"]);
    act(() => { h.go!({ page: "tasks" }); });
    expect(setsOf("gizai-team")).toEqual(["web"]);
  });

  // HT-14: no New task and no + on a group's head; Ask the Chief for a card, a quiet line where New task was, opens the
  // chat with the address's project named in its text box (lib/askChief.ts), or with nothing typed on every project's
  it("Ask the Chief for a card on a project's tasks opens the chat with '@<project key> ' typed, and there is no New task or +", () => {
    mount(<Routed start="p1" />);
    expect(buttonsNamed(container, "New task")).toEqual([]);
    expect(container.all().filter((n) => (n.getAttribute("aria-label") ?? "").startsWith("New task"))).toEqual([]);
    const ask = buttonsNamed(container, ASK_CHIEF_FOR_CARD);
    expect(ask).toHaveLength(1);
    expect(cls(ask[0]!)).toEqual(["link", "ask-chief"]);
    // HT-42: the last of the top bar's controls that fold (.board-tools), after Archived cards
    const bar = container.all().find((n) => cls(n).includes("board-tools"))!;
    expect(bar.lastChild).toBe(ask[0]);
    expect(bar.childNodes.indexOf(byLabel(container, "Archived cards")[0]!)).toBe(bar.childNodes.length - 2);
    act(() => { fire(ask[0]!, "click"); });
    expect(went()).toEqual([{ page: "chat" }]);
    expect(peekTyped()).toBe("@GA ");
    clearTyped();
  });

  it("Ask the Chief for a card on every project's tasks opens the chat with nothing typed", () => {
    mountTasks();
    act(() => { fire(buttonsNamed(container, ASK_CHIEF_FOR_CARD)[0]!, "click"); });
    expect(went()).toEqual([{ page: "chat" }]);
    expect(peekTyped()).toBeNull();
  });

  it("an empty list says to ask the Chief for a card, not to press N", () => {
    h.data = { ...h.data, tasks: [] };
    mountTasks();
    expect(container.textContent).toContain("No tasks here.Ask the Chief for a card.");
    expect(container.textContent).not.toContain("Press N");
  });
});

// GA-300 QA: the toolbar folds when it doesn't fit, measured before it is drawn (useFold): level 1 turns Filters, Sort and
// Group into icon buttons named in their tooltips; level 2 lets the search and the team box give up width. HT-14: Ask the
// Chief for a card, where New task was, keeps its words and has no tooltip. HT-42: the controls that fold are the top
// bar's .board-tools, after Board | List; a level 3 cuts Ask the Chief for a card off, its words in its tooltip, and the
// row also measures again when the top bar's size changes (useFold watches the row's parent), so a wider window unfolds
// it. Here the row is as wide as bar.have and needs bar.need[level] (the CSS of each level is checked in
// components/chat/ChatSideOverflow.test.ts). Folded, every action works.
describe("the Tasks toolbar folds to fit a narrow island (GA-300)", () => {
  afterEach(() => { bar.have = 0; bar.need = [0, 0, 0, 0]; observers.length = 0; });
  const toolbar = () => container.all().find((n) => cls(n).includes("board-tools"))!;
  const button = (text: string) => container.all().find((n) => n.nodeName === "BUTTON" && n.textContent.trim() === text);
  const titles = () => [ASK_CHIEF_FOR_CARD, "Sort", "Group"].map((t) => [t, button(t)?.getAttribute("title") ?? null]);
  const menu = (label: string) => byLabel(container, label).find((n) => n.getAttribute("role") === "menu");

  it("draws it as before while it fits: no data-fold, every button with its name and no tooltip of its own", () => {
    bar.have = 900; bar.need = [708, 640, 600, 560];
    mountTasks();
    expect(toolbar().getAttribute("data-fold")).toBeNull();
    expect(titles()).toEqual([[ASK_CHIEF_FOR_CARD, null], ["Sort", null], ["Group", null]]);
    expect(filtersButton().getAttribute("title")).toBeNull();
  });

  it("a little short: Filters, Sort and Group fold (data-fold 1), each named in its tooltip; Ask the Chief for a card keeps its words", () => {
    bar.have = 660; bar.need = [708, 640, 600, 560];
    mountTasks();
    expect(toolbar().getAttribute("data-fold")).toBe("1");
    expect(titles()).toEqual([[ASK_CHIEF_FOR_CARD, null], ["Sort", "Sort"], ["Group", "Group"]]);
    expect(filtersButton().getAttribute("title")).toBe("Filters");
    // the names stay in the buttons for screen readers (the CSS draws them at no size)
    for (const b of [filtersButton(), button("Sort")!, button("Group")!]) expect(cls(b)).toContain("fold");
    expect(cls(button(ASK_CHIEF_FOR_CARD)!)).toEqual(["link", "ask-chief"]);
  });

  it("at 900 × 600 (the list's island 634 wide where 708 was needed, GA-290 QA): Ask the Chief for a card still keeps its words, without a tooltip", () => {
    bar.have = 634; bar.need = [708, 680, 600, 560];
    mountTasks();
    expect(toolbar().getAttribute("data-fold")).toBe("2");
    expect(titles()).toEqual([[ASK_CHIEF_FOR_CARD, null], ["Sort", "Sort"], ["Group", "Group"]]);
    // nothing on it goes: the search, the view switch, Filters, Sort, Group and Archived cards are all there
    expect(byLabel(container, "Search tasks")).toHaveLength(1);
    expect(buttonsNamed(container, "Board")).toHaveLength(1);
    expect(buttonsNamed(container, "List")).toHaveLength(1);
    expect(byLabel(container, "Archived cards")).toHaveLength(1);
  });

  // HT-42: the last level, where even the narrower search doesn't make room
  it("very short: level 3 cuts Ask the Chief for a card off, its words in its tooltip; Board | List and the project select stay outside the row", () => {
    bar.have = 500; bar.need = [708, 680, 600, 560];
    mountTasks();
    expect(toolbar().getAttribute("data-fold")).toBe("3");
    expect(titles()).toEqual([[ASK_CHIEF_FOR_CARD, ASK_CHIEF_FOR_CARD], ["Sort", "Sort"], ["Group", "Group"]]);
    expect(button(ASK_CHIEF_FOR_CARD)!.textContent).toBe(ASK_CHIEF_FOR_CARD);
    // the view switch and the project select never fold: they come before the row
    expect(toolbar().contains(buttonsNamed(container, "Board")[0]!)).toBe(false);
    expect(toolbar().contains(projectSelect())).toBe(false);
    act(() => { fire(button(ASK_CHIEF_FOR_CARD)!, "click"); });
    expect(went().at(-1)).toEqual({ page: "chat" });
  });

  it("folded, every action still works: Filters filters and keeps its count, Sort and Group open, Ask the Chief for a card and Clear filters run", () => {
    bar.have = 634; bar.need = [708, 680, 600, 560];
    mountTasks();
    openFilters();
    pick("Jeffrey");
    expect(rows().sort()).toEqual(["GA-1", "WEB-5"]);
    // the count after the icon (data-count, drawn by ::after) and in its tooltip; measured again with the Clear button there
    expect(filtersButton().getAttribute("data-count")).toBe("1");
    expect(filtersButton().getAttribute("title")).toBe("Filters: 1");
    expect(toolbar().getAttribute("data-fold")).toBe("2");
    act(() => { fire(button("Sort")!, "click"); });
    expect(menu("Sort")).toBeDefined();
    act(() => { fire(button("Group")!, "click"); });
    expect(menu("Group")).toBeDefined();
    act(() => { fire(button(ASK_CHIEF_FOR_CARD)!, "click"); });
    expect(went().at(-1)).toEqual({ page: "chat" });
    act(() => { fire(byLabel(container, "Clear filters")[0]!, "click"); });
    expect(rows().sort()).toEqual(tasks.map((t) => t.identifier).sort());
    expect(filtersButton().getAttribute("data-count")).toBeNull();
    expect(filtersButton().getAttribute("title")).toBe("Filters");
    // the project select still picks, folded
    pickProject("Website");
    expect(rows().sort()).toEqual(["WEB-3", "WEB-5"]);
  });

  it("measures again when what it holds changes, and unfolds when it fits again", () => {
    bar.have = 634; bar.need = [708, 680, 600, 560];
    mountTasks();
    expect(toolbar().getAttribute("data-fold")).toBe("2");
    // the room grows (here: a window made wider), and a filter changes what the toolbar holds
    bar.have = 900;
    openFilters();
    pick("Jeffrey");
    expect(toolbar().getAttribute("data-fold")).toBeNull();
    expect(titles()).toEqual([[ASK_CHIEF_FOR_CARD, null], ["Sort", null], ["Group", null]]);
    expect(filtersButton().getAttribute("title")).toBe(null);
  });

  // HT-42 QA round 1: the row is only as wide as what it holds, so a wider window doesn't change its own size; the top bar's
  // does. Narrow, then wide again, with nothing else changing: it unfolds without a reload.
  it("watches the top bar too, and unfolds when the top bar grows with nothing else changing", () => {
    bar.have = 634; bar.need = [708, 680, 600, 560];
    mountTasks();
    expect(toolbar().getAttribute("data-fold")).toBe("2");
    const live = observers.filter((o) => !o.gone);
    const watched = live.flatMap((o) => o.watched);
    const top = container.all().find((n) => cls(n).includes("board-top"))!;
    expect(watched).toContain(toolbar());
    expect(watched).toContain(top);
    expect(toolbar().parentNode).toBe(top);
    // the window is made wider: the browser tells the observer the top bar changed size
    bar.have = 900;
    act(() => { for (const o of live) o.fit(); });
    expect(toolbar().getAttribute("data-fold")).toBeNull();
    expect(titles()).toEqual([[ASK_CHIEF_FOR_CARD, null], ["Sort", null], ["Group", null]]);
    // and narrower again: it folds again
    bar.have = 690;
    act(() => { for (const o of live) o.fit(); });
    expect(toolbar().getAttribute("data-fold")).toBe("1");
  });
});
