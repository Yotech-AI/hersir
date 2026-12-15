// HT-74 QA: the dot after a card's id comes when an agent's run starts and goes when it ends, on the board and in the List
// view, without reloading the page: the Tasks page's live runs (lib/useLiveRuns, the real hook) read live_runs again on
// each runs-changed event, and the card and the row follow. React itself renders (react-dom/client) into a small stand-in
// DOM, as in TasksBulk.test.tsx; the data hooks answer at once, live_runs answers what the test says, and the runs-changed
// event is fired by hand. Drag and drop is stubbed.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { LiveRun, Task } from "../types";


// ---- a stand-in DOM, as much of it as React DOM uses ----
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
  declare value?: string;
  declare type?: string;
  declare checked?: boolean;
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
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
  getElementById(id: string) { return this.all().find((n) => n.getAttribute("id") === id) ?? null; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
(doc as unknown as { oninput: null }).oninput = null;
// The window keeps its listeners: the board's Escape and the popover's listen there.
const winListeners = new Map<string, ((e: unknown) => void)[]>();
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1,
  addEventListener(type: string, f: (e: unknown) => void) { winListeners.set(type, [...(winListeners.get(type) ?? []), f]); },
  removeEventListener(type: string, f: (e: unknown) => void) { winListeners.set(type, (winListeners.get(type) ?? []).filter((x) => x !== f)); },
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
vi.stubGlobal("requestAnimationFrame", (f: () => void) => { f(); return 0; });
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** An event at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up). */
function fire(target: FakeNode, type: string, extra: Record<string, unknown> = {}) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false, ...extra,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
  return e;
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");

// ---- drag and drop, stubbed ----
vi.mock("@dnd-kit/core", () => ({
  DndContext: ({ children }: { children: unknown }) => children,
  MeasuringStrategy: { Always: 0 }, PointerSensor: class {},
  closestCenter: () => [], getFirstCollision: () => null, pointerWithin: () => [],
  useDroppable: () => ({ setNodeRef: () => {} }), useSensor: () => ({}), useSensors: () => [],
}));
vi.mock("@dnd-kit/sortable", () => ({
  SortableContext: ({ children }: { children: unknown }) => children, arrayMove: (a: unknown[]) => a, verticalListSortingStrategy: {},
  useSortable: () => ({ attributes: { role: "button", tabIndex: 0 }, listeners: {}, setNodeRef: () => {}, transform: null, transition: undefined, isDragging: false }),
}));
vi.mock("@dnd-kit/utilities", () => ({ CSS: { Transform: { toString: () => undefined } } }));

// ---- what the page reads: the data at once, live_runs as the test says, and the runs-changed listener kept ----
const h = vi.hoisted(() => ({
  data: {} as Record<string, unknown>,
  live: [] as LiveRun[],
  /** How often the page read live_runs. */
  reads: 0,
  /** The page's runs-changed listeners: Hersir's backend fires runs-changed when a run starts or ends. */
  changed: new Set<() => void>(),
}));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const tags: Record<string, string> = { getTeam: "team", listProjects: "projects", listUsers: "people", listTasks: "tasks", listTeams: "teams" };
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
      if (k === "liveRuns") { h.reads++; return Promise.resolve([...h.live]); }
      if (k === "onRunsChanged") { const cb = a[0] as () => void; h.changed.add(cb); return Promise.resolve(() => { h.changed.delete(cb); }); }
      return tags[k] ? { tag: tags[k] } : new Promise(() => {});
    };
  }
  return out;
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => unknown) => {
    const r = fetch() as { tag?: string } | null;
    const tag = r && typeof r === "object" && "tag" in r ? r.tag : undefined;
    return { data: tag ? h.data[tag] ?? null : null, error: null, reload: () => {}, setData: () => {} };
  },
}));
vi.mock("../router", async (orig) => ({ ...(await orig<Record<string, unknown>>()), go: () => {} }));

const { createRoot } = await import("react-dom/client");
const { TasksPage } = await import("./TasksPage");

// ---- the data: HT-1 in In progress, nobody on it yet; HT-2 held there ----
const states = [{ id: "s-prog", name: "In progress", category: "in_progress", sortKey: "a2" }];
const members = [{ actorId: "a-fe", name: "Frontend Agent", kind: "agent", roleKey: "frontend", handle: "fe", status: "active", isLead: false, allowedTools: [], chatEnabled: false }];
const team = { id: "team", name: "Software", labels: [], members, states, branches: [] };
const card = (n: number, more: Partial<Task> = {}): Task => ({
  id: `t${n}`, identifier: `HT-${n}`, projectId: "p1", title: `Card ${n}`, descriptionMd: "", stateId: "s-prog", stateName: "In progress",
  stateCategory: "in_progress", priority: 0, assigneeId: null, assigneeName: null, assigneeKind: null, labels: [], hold: null, holdReason: null,
  bounceCount: 0, failCount: 0, sortKey: `a${n}`, testing: true, createdAt: 0, updatedAt: 0, byHand: false, screenshots: null, ...more,
} as Task);
const tasks = [card(1), card(2, { hold: "needs_decision", holdReason: "CSV or JSON?" })];

let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
let store: Map<string, string>;
beforeEach(async () => {
  store = new Map();
  vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, String(v)), removeItem: (k: string) => void store.delete(k) });
  h.data = { team, projects: [{ id: "p1", name: "Hersir", key: "HT", color: null, teamId: "team" }], people: [], tasks, teams: [{ id: "team", name: "Software" }] };
  h.live = [];
  h.reads = 0;
  h.changed.clear();
  winListeners.clear();
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(<TasksPage initialView="board" />); });
});
afterEach(async () => {
  await act(async () => { root!.unmount(); });
  root = null;
  container.parentNode?.removeChild(container);
});

/** Hersir's backend says a run started or ended: the page reads live_runs again. */
async function runsChanged(live: LiveRun[]) {
  h.live = live;
  await act(async () => { for (const cb of [...h.changed]) cb(); });
}
const run: LiveRun = { runId: "r1", taskId: "t1", agentId: "a-fe" };
/** The dots under `n`: their class and tooltip. */
const dotsIn = (n: FakeNode | undefined) => (n ? n.all().filter((x) => cls(x).includes("work-dot")).map((x) => `${x.getAttribute("class")} · ${x.getAttribute("title")}`) : []);
const boardCard = (id: string) => container.all().find((n) => n.getAttribute("data-card") === id);
const listRow = (id: string) => container.all().find((n) => n.getAttribute("id") === `row-${id}`);
const button = (text: string) => container.all().find((n) => n.nodeName === "BUTTON" && n.textContent.trim() === text);

describe("the dot comes when a run starts and goes when it ends, without a reload (HT-74)", () => {
  it("on the board", async () => {
    expect(h.changed.size, "the page listens for runs-changed").toBeGreaterThan(0);
    expect(dotsIn(boardCard("HT-1"))).toEqual([]);
    expect(dotsIn(boardCard("HT-2"))).toEqual(["work-dot hold · On hold: CSV or JSON?"]);
    const reads = h.reads;

    await runsChanged([run]);
    expect(h.reads).toBe(reads + 1);
    expect(dotsIn(boardCard("HT-1"))).toEqual(["work-dot live · Frontend Agent is working"]);
    expect(dotsIn(boardCard("HT-2")), "the held card keeps its own dot").toEqual(["work-dot hold · On hold: CSV or JSON?"]);

    // a run on the held card too: green there while it works, orange again once it ends
    await runsChanged([run, { runId: "r2", taskId: "t2", agentId: "a-fe" }]);
    expect(dotsIn(boardCard("HT-2"))).toEqual(["work-dot live · Frontend Agent is working"]);

    await runsChanged([]);
    expect(dotsIn(boardCard("HT-1"))).toEqual([]);
    expect(dotsIn(boardCard("HT-2"))).toEqual(["work-dot hold · On hold: CSV or JSON?"]);
  });

  it("in the List view", async () => {
    await act(async () => { fire(button("List")!, "click"); });
    expect(listRow("t1"), "the List view shows").toBeDefined();
    expect(dotsIn(listRow("t1"))).toEqual([]);

    await runsChanged([run]);
    expect(dotsIn(listRow("t1"))).toEqual(["work-dot live · Frontend Agent is working"]);
    // the dot is in the id cell, beside the id
    const id = listRow("t1")!.childNodes[1]!;
    expect(cls(id)).toContain("id");
    expect(id.textContent).toBe("HT-1");
    expect(dotsIn(id)).toHaveLength(1);

    await runsChanged([]);
    expect(dotsIn(listRow("t1"))).toEqual([]);
    expect(dotsIn(listRow("t2"))).toEqual(["work-dot hold · On hold: CSV or JSON?"]);
  });
});
