// HT-54 QA: the organisation chart's Coordinators node is a button. A click on it (and Enter while it has the focus: a
// button's own Enter gives the same click) scrolls the Team page to the Coordinators section and puts the focus on its
// heading, which gets tabindex -1 so it takes the focus without a tab stop of its own. The node isn't an agent card: it
// is no draggable of dnd-kit's, so it can't be dragged onto a column, while the agents' cards still are.
//
// The real TeamPage and OrgChart render here with React itself (react-dom/client) into a small stand-in DOM, as in
// TasksBulk.test.tsx: there is no DOM library in the project. Drag and drop is stubbed and records each draggable it is
// given; the api's reads answer from fixtures through a replaced useData.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Team } from "../types";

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
  /** What scrollIntoView and focus were called with, in order. */
  scrolls: unknown[] = [];
  focuses: unknown[] = [];
  declare value?: string;
  declare tabIndex?: number;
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
  closest() { return null; }
  hasFocus() { return true; }
  scrollIntoView(o?: unknown) { this.scrolls.push(o); }
  focus(o?: unknown) { this.focuses.push(o); (doc as unknown as { activeElement: FakeNode }).activeElement = this; }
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
  location: { hash: "#/team" },
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }),
  addEventListener(t: string, f: (e: unknown) => void) { winListeners.set(t, [...(winListeners.get(t) ?? []), f]); },
  removeEventListener(t: string, f: (e: unknown) => void) { winListeners.set(t, (winListeners.get(t) ?? []).filter((x) => x !== f)); },
  dispatchEvent(e: { type: string }) { for (const f of winListeners.get(e.type) ?? []) f(e); return true; },
};
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
vi.stubGlobal("requestAnimationFrame", (f: () => void) => { f(); return 0; });
vi.stubGlobal("cancelAnimationFrame", () => {});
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
/** The props React keeps on a DOM node it rendered (its handlers among them). */
const reactProps = (n: FakeNode) => {
  const key = Object.keys(n).find((k) => k.startsWith("__reactProps$"));
  return (key ? (n as unknown as Record<string, Record<string, unknown>>)[key] : {}) ?? {};
};

// ---- drag and drop, stubbed: each draggable's id is kept ----
const h = vi.hoisted(() => ({
  data: {} as Record<string, unknown>,
  /** The ids given to useDraggable, by render. */
  draggables: new Set<string>(),
}));
vi.mock("@dnd-kit/core", () => ({
  DndContext: ({ children }: { children: unknown }) => children,
  DragOverlay: ({ children }: { children: unknown }) => children ?? null,
  KeyboardSensor: class {}, PointerSensor: class {},
  closestCenter: () => [], pointerWithin: () => [],
  useSensor: () => ({}), useSensors: () => [],
  useDroppable: () => ({ setNodeRef: () => {}, isOver: false }),
  useDraggable: ({ id }: { id: string }) => {
    h.draggables.add(id);
    return { listeners: { onPointerDown: () => {} }, attributes: {}, setNodeRef: () => {}, isDragging: false, transform: null };
  },
}));
vi.mock("@dnd-kit/sortable", () => ({
  SortableContext: ({ children }: { children: unknown }) => children, arrayMove: (a: unknown[]) => a, verticalListSortingStrategy: {},
  sortableKeyboardCoordinates: () => undefined,
  useSortable: () => ({ attributes: { role: "button", tabIndex: 0 }, listeners: {}, setNodeRef: () => {}, transform: null, transition: undefined, isDragging: false }),
}));
vi.mock("@dnd-kit/utilities", () => ({ CSS: { Transform: { toString: () => undefined }, Translate: { toString: () => undefined } } }));

// ---- what the page reads ----
vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const tags: Record<string, string> = { getTeam: "team", listProjects: "projects", listTeams: "teams", coordinators: "coordinators" };
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => (tags[k] ? { tag: tags[k] } : new Promise(() => {}));
  return out;
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => unknown) => {
    const r = fetch() as { tag?: string } | null;
    const tag = r && typeof r === "object" && "tag" in r ? r.tag : undefined;
    return { data: tag ? h.data[tag] ?? null : null, error: null, reload: () => {}, setData: () => {} };
  },
}));
vi.mock("../lib/useLiveRuns", () => { const none: never[] = []; return { useLiveRuns: () => none }; });
vi.mock("../components/chat/useChat", () => { const none: never[] = []; return { useChatLive: () => none }; });
vi.mock("../lib/useClis", () => ({ useClis: () => [] }));
vi.mock("../lib/drawers", async (orig) => ({ ...(await orig<object>()), useDrawer: () => () => {} }));
vi.mock("../components/UpdateNotice", () => ({ UpdateNotice: () => null }));

const { createRoot } = await import("react-dom/client");
const { TeamPage } = await import("./TeamPage");

const agent = (actorId: string, name: string, roleKey: string, extra: object = {}) => ({ actorId, name, kind: "agent", roleKey, handle: actorId,
  status: "active", isLead: false, allowedTools: [], chatEnabled: false, ...extra });
const states = [{ id: "s1", name: "To do", category: "ready", sortKey: "a1", auto: true, agentIds: ["be"] }];
const board = [agent("lead", "Chief", "lead", { chatEnabled: true, isLead: true }), agent("be", "Backend Agent", "backend")];
const coordinators = [agent("cht", "HT Coordinator", "coordinator", { coordinatorOf: "p-ht" }),
  agent("cga", "GA Coordinator", "coordinator", { coordinatorOf: "p-ga" })];
const team = (members: object[]) => ({ id: "my", name: "My team", labels: [], branches: [], members, states }) as unknown as Team;

let root: ReturnType<typeof createRoot> | null = null;
let container: FakeNode;
async function show() {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as Element);
  await act(async () => { root!.render(<TeamPage />); });
}
const coordNode = () => container.all().find((n) => cls(n).includes("org-coordinators")) ?? null;
const heading = () => container.all().find((n) => n.nodeName === "H3" && n.textContent === "Coordinators") ?? null;

beforeEach(() => {
  h.data = { team: team([...board, ...coordinators]), teams: [{ id: "my", name: "My team" }],
    projects: [{ id: "p-ht", key: "HT", name: "Hersir trimmed" }, { id: "p-ga", key: "GA", name: "Gizai" }], coordinators: [] };
  h.draggables.clear();
  Object.assign(doc, { activeElement: body });
});
afterEach(async () => {
  await act(async () => { root?.unmount(); });
  root = null;
  body.removeChild(container);
});

describe("the organisation chart's Coordinators node", () => {
  it("is a button titled 'Show the Coordinators', in the tab order", async () => {
    await show();
    const n = coordNode();
    expect(n).not.toBeNull();
    expect(n!.nodeName).toBe("BUTTON");
    expect(n!.getAttribute("type")).toBe("button");
    expect(n!.getAttribute("title")).toBe("Show the Coordinators");
    expect(n!.hasAttribute("tabindex")).toBe(false);
    expect(n!.hasAttribute("disabled")).toBe(false);
    expect(n!.textContent).toBe("Coordinators2 · one per project");
  });

  it("scrolls to the Coordinators section on a click and focuses its heading", async () => {
    await show();
    const h3 = heading();
    expect(h3).not.toBeNull();
    // before the click: no tab stop on the heading, and the focus elsewhere
    expect(h3!.tabIndex).toBeUndefined();
    expect(doc as unknown as { activeElement: FakeNode }).toHaveProperty("activeElement", body);
    await act(async () => { fire(coordNode()!, "click"); });
    expect(h3!.scrolls).toEqual([{ block: "start" }]);
    expect((doc as unknown as { activeElement: FakeNode }).activeElement).toBe(h3);
    expect(h3!.focuses).toEqual([{ preventScroll: true }]);
    // focused from code only: -1 keeps it out of the tab order
    expect(h3!.tabIndex).toBe(-1);
    // the page doesn't go anywhere else: the node is no link
    expect(coordNode()!.getAttribute("href")).toBeNull();
  });

  it("does the same on Enter: nothing on its way stops the key, and a button's Enter is its click", async () => {
    await show();
    const n = coordNode()!;
    n.focus();
    let down: { defaultPrevented: boolean } | null = null;
    await act(async () => { down = fire(n, "keydown", { key: "Enter", code: "Enter", keyCode: 13, which: 13 }); });
    expect(down!.defaultPrevented).toBe(false);
    // the browser's click after Enter on a focused button
    await act(async () => { fire(n, "click", { detail: 0 }); });
    const h3 = heading()!;
    expect(h3.scrolls).toEqual([{ block: "start" }]);
    expect((doc as unknown as { activeElement: FakeNode }).activeElement).toBe(h3);
  });

  it("can't be dragged onto a column, while the agents' cards still can", async () => {
    await show();
    // the agents on the chart are draggables; neither the node nor any Coordinator is
    expect([...h.draggables].sort()).toEqual(["agent:be", "agent:lead"]);
    const n = coordNode()!;
    expect(reactProps(n).onPointerDown).toBeUndefined();
    expect(reactProps(n).onKeyDown).toBeUndefined();
    expect(n.getAttribute("data-agent")).toBeNull();
    const be = container.all().find((x) => x.getAttribute("data-agent") === "Backend Agent")!;
    expect(typeof reactProps(be).onPointerDown).toBe("function");
  });

  it("isn't there for a team without Coordinators", async () => {
    h.data.team = team(board);
    await show();
    expect(coordNode()).toBeNull();
    expect(heading()).toBeNull();
    expect(container.all().filter((n) => cls(n).includes("org-stem"))).toHaveLength(1);
  });
});
