// HT-62 QA: Hide for later, in the chat you write in (components/chat/ChatThread.tsx, WaitingForYou.tsx, lib/waiting.ts).
// - Each block's head has Hide for later: a quiet button with the eye-off icon, its title and label "Hide for later", before
//   × on the Chief's own items. Hiding is not answering: nothing is asked of the computer.
// - A hidden block leaves the end of the chat, and the pill still counts it ("3 waiting for you"). While one or more are
//   hidden the pill has "Show 2 hidden" with the eye icon; with every block hidden there is no section and no up and down.
// - Up and down go through the blocks that show, and "x of N" counts those; the count goes to the block it is at.
// - Show N hidden shows them all again in their place and goes to the first of them (scrolled into view, current).
// - Kept in localStorage (hersir.waiting.hidden): still hidden after a restart, also while the list isn't known yet; once
//   the item no longer waits it is dropped, and something new with the same id (the same card again) shows.
// - An address naming a hidden item (its notification, #/chat?item=<id>) shows that one again and goes to its block, once
//   per address: hidden again, it stays hidden.
// QA round 2 (the fix round): a card to review stays hidden while a comment or an edit moves its time; a failed
// read of the list drops nothing; a block hidden on another computer's workspace is that workspace's; an agent run's question
// opened from its notification (#/chat?item=permission:<run>:<question>) goes to its block, shown again when hidden.
// HT-93: a card in Deploy no longer waits (waiting() has no deploy kind): a hidden review that moves to Deploy is dropped, and
// so is a card to deploy hidden before the update.
// React renders the real ChatThread into the stand-in DOM of ChatCardMerge.test.tsx (copied: there is no DOM library in
// the project), with querySelector for a block's place and closest for tag names. What waits is a store the test changes;
// the api never answers; localStorage is a Map; animation frames run when the test says so.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatItem, Member, Waiting } from "../../types";

// ---- a stand-in DOM, as much of it as React DOM and the chat use ----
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
  scrollTop = 0;
  scrollHeight = 0;
  clientHeight = 0;
  offsetHeight = 0;
  offsetWidth = 0;
  declare value?: string;
  constructor(public nodeType: number, public nodeName: string, public ownerDocument: FakeNode | null, public namespaceURI = HTML) {}
  get tagName() { return this.nodeName; }
  get isConnected() { for (let x: FakeNode | null = this; x; x = x.parentNode) if (x === doc) return true; return false; }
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
  /** As Element.closest, for a list of tag names and .classes. */
  closest(sel: string): FakeNode | null {
    const one = (n: FakeNode, part: string) => {
      const m = part.trim();
      return m.startsWith(".") ? cls(n).includes(m.slice(1)) : n.nodeName === m.toUpperCase();
    };
    for (let x: FakeNode | null = this; x && x.nodeType === 1; x = x.parentNode) if (sel.split(",").some((part) => one(x!, part))) return x;
    return null;
  }
  /** As Element.querySelector, for one [attribute="value"]: the chat asks for a block by its place (data-waiting). */
  querySelector(sel: string): FakeNode | null {
    const m = /^\[([\w-]+)="([^"]*)"\]$/.exec(sel);
    if (!m) throw new Error(`the stand-in DOM can't select ${sel}`);
    return this.all().slice(1).find((n) => n.nodeType === 1 && n.getAttribute(m[1]) === m[2]) ?? null;
  }
  /** Each block scrolled into view, kept in order. */
  scrollIntoView() { h.scrolled.push(this); }
  scrollTo() {}
  focus() {}
  blur() {}
  getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, x: 0, y: 0 }; }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
  getElementById(id: string) { return this.all().find((n) => n.getAttribute("id") === id) ?? null; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
// animation frames run when the test says so (frames()), as a browser runs them after the render
let frameIds = 0;
const queued = new Map<number, () => void>();
const rAF = (f: () => void) => { queued.set(++frameIds, f); return frameIds; };
const cAF = (id: number) => { queued.delete(id); };
class NoResizeObserver { observe() {} unobserve() {} disconnect() {} }
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1, addEventListener() {}, removeEventListener() {},
  setTimeout: (f: () => void, ms?: number) => setTimeout(f, ms), clearTimeout: (id: ReturnType<typeof setTimeout>) => clearTimeout(id),
  requestAnimationFrame: rAF, cancelAnimationFrame: cAF, ResizeObserver: NoResizeObserver,
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
vi.stubGlobal("requestAnimationFrame", rAF);
vi.stubGlobal("cancelAnimationFrame", cAF);
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

// ---- localStorage: what this computer keeps, across a restart of the window ----
const kept = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => { kept.set(k, String(v)); },
  removeItem: (k: string) => { kept.delete(k); }, clear: () => kept.clear(), key: () => null, get length() { return kept.size; },
});

/** A click at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up). */
function fire(target: FakeNode, type: string) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");

// ---- what each part reads ----
const h = vi.hoisted(() => ({
  /** What waits (waiting()): null until it is known. */
  list: null as Waiting[] | null,
  /** The last read of waiting() failed (refused, or a computer that doesn't answer): the list shows nothing, and isn't read. */
  failed: false,
  /** The workspace shown is another computer's (its id and name); null: this computer's. */
  remote: null as null | { id: string; name: string },
  /** What the Chief asked (waitingItems). */
  asked: [] as ChatItem[],
  subs: new Set<() => void>(),
  /** Every call to the api. */
  calls: [] as string[],
  /** The nodes scrolled into view, in order. */
  scrolled: [] as unknown[],
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => { h.calls.push(k); return new Promise(() => {}); };
  return out;
});
vi.mock("./useChat", () => ({
  useChat: () => ({ messages: [], draft: "", tool: null, working: false, queue: [], pending: [], error: null, setWorking: () => {}, reload: () => {},
    loaded: true }),
  useChatLive: () => [],
}));
vi.mock("../../lib/waiting", async (orig) => {
  const real = await orig<typeof import("../../lib/waiting")>();
  const R = await import("react");
  const subscribe = (f: () => void) => { h.subs.add(f); return () => { h.subs.delete(f); }; };
  return { ...real,
    useWaiting: (on = true) => { const list = R.useSyncExternalStore(subscribe, () => h.list); return on ? list : null; },
    // HT-62: the thread reads the list as last read, null after a failed read (and then shows nothing)
    useWaitingRead: (on = true) => {
      const list = R.useSyncExternalStore(subscribe, () => h.list);
      const failed = R.useSyncExternalStore(subscribe, () => h.failed);
      return R.useMemo(() => (!on ? { list: null, read: null } : failed ? { list: [], read: null } : { list, read: list }), [on, list, failed]);
    },
    useWaitingItems: () => h.asked };
});
vi.mock("../../lib/hosts", async (orig) => {
  const real = await orig<typeof import("../../lib/hosts")>();
  return { ...real, useWorkspace: () => {
    const w = real.useWorkspace();
    return h.remote ? { ...w, remote: true, shown: { ...h.remote, state: "online" } as unknown as typeof w.shown } : w;
  } };
});
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: () => Promise.resolve() }));
vi.mock("../MarkdownEditor", () => ({ MarkdownEditor: () => null }));
vi.mock("../../lib/useDropZone", () => ({ useDropZone: () => false }));
vi.mock("../../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../../lib/useData", () => ({ useData: () => ({ data: [], error: null, reload: () => {}, setData: () => {} }), onWrites: () => () => {} }));

const { createRoot } = await import("react-dom/client");
const { ChatThread } = await import("./ChatThread");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [],
  chatEnabled: true } as Member;
/** HT-70: card n as waiting() links it, without a pull request. */
const linkTo = (n: number): Waiting["links"] => [{ card: { id: `BILL-${n}`, title: `Card ${n}` }, pullRequest: null }];
/** Card n on hold, waiting since n. */
const hold = (n: number, o: Partial<Waiting> = {}): Waiting => ({ id: `hold:t${n}`, kind: "hold", project: { id: "p1", name: "billing" },
  card: { id: `BILL-${n}`, title: `Card ${n}` }, title: `BILL-${n} is on hold`, text: `Why ${n}`, since: n, links: linkTo(n), ...o });
/** Card n to review, its time moved by its last change (a comment, a label, an edit). */
const review = (n: number, since = n): Waiting => ({ id: `review:t${n}`, kind: "review", project: { id: "p1", name: "billing" },
  card: { id: `BILL-${n}`, title: `Card ${n}` }, title: `BILL-${n} is ready for review`, since, links: linkTo(n) });
/** An agent run's question before a tool runs (HT-19). */
const runAsk = (n: number): Waiting => ({ id: `permission:r${n}:fake-ask-1`, kind: "permission", project: { id: "p1", name: "billing" },
  card: { id: `BILL-${n}`, title: `Card ${n}` }, title: `Backend Agent asks to run a command ${n}`, commands: ["npm test"], since: n, links: linkTo(n) });
/** What the Chief asks you in this chat (message m<n>). */
const question = (n: number): Waiting => ({ id: `m${n}`, kind: "question", title: `The Chief asks ${n}`, text: `Which one ${n}?`, since: n, links: [] });

let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
async function mount(item?: string) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(<ChatThread threadId="c1" agent={lead} item={item} />); });
  await act(async () => { await new Promise((r) => setTimeout(r, 0)); });
}
async function unmount() {
  if (!root) return;
  await act(async () => { root!.unmount(); });
  container.parentNode?.removeChild(container);
  root = null;
}
/** What waits changes, as the next read of waiting() says. */
async function waits(list: Waiting[] | null) {
  await act(async () => { h.list = list; h.subs.forEach((f) => f()); });
}
/** The next read of waiting() fails, or (false) works again. */
async function fails(on = true) {
  await act(async () => { h.failed = on; h.subs.forEach((f) => f()); });
}
/** The animation frames due run, as the browser draws. */
async function frames() {
  await act(async () => { const due = [...queued.values()]; queued.clear(); due.forEach((f) => f()); });
}
const click = async (n: FakeNode | undefined) => {
  if (!n) throw new Error("nothing to click");
  await act(async () => { fire(n, "click"); });
};

// what shows
const blocks = () => container.all().filter((n) => n.nodeName === "SECTION" && cls(n).includes("waiting-block"));
const shown = () => blocks().map((b) => b.getAttribute("aria-label"));
const section = () => container.all().find((n) => n.nodeName === "SECTION" && cls(n).includes("waiting-for-you"));
const pill = () => container.all().find((n) => cls(n).includes("waiting-pill"));
const inPill = (c: string) => pill()?.all().find((n) => cls(n).includes(c));
const pillButton = (label: string) => pill()?.all().find((n) => n.nodeName === "BUTTON" && n.getAttribute("aria-label") === label);
const block = (title: string) => blocks().find((b) => b.getAttribute("aria-label") === title);
const hideOf = (title: string) => block(title)?.all().find((n) => n.nodeName === "BUTTON" && n.getAttribute("aria-label") === "Hide for later");
const current = () => blocks().filter((b) => b.getAttribute("aria-current") === "true").map((b) => b.getAttribute("aria-label"));
const keptHidden = () => JSON.parse(kept.get("hersir.waiting.hidden") ?? "[]");
const lastScrolled = () => {
  const n = h.scrolled.at(-1) as FakeNode | undefined;
  return n ? { title: n.getAttribute("aria-label"), at: n.getAttribute("data-waiting") } : null;
};

beforeEach(() => {
  kept.clear();
  queued.clear();
  Object.assign(h, { list: [hold(1), hold(2), hold(3)], failed: false, remote: null, asked: [], calls: [], scrolled: [] });
});
afterEach(async () => { await unmount(); });

describe("Hide for later in a block's head", () => {
  it("is a quiet button with the eye-off icon, its title and label, on every block, before × on the Chief's own items", async () => {
    h.list = [hold(1), question(2)];
    await mount();
    for (const title of ["BILL-1 is on hold", "The Chief asks 2"]) {
      const b = hideOf(title)!;
      expect(b, title).toBeDefined();
      expect(b.getAttribute("title")).toBe("Hide for later");
      expect(b.textContent).toBe("Hide for later");
      expect(cls(b)).toEqual(expect.arrayContaining(["btn", "ghost", "sm"]));
      expect(b.all().some((n) => n.nodeName === "svg" && cls(n).includes("lucide-eye-off"))).toBe(true);
    }
    const head = block("The Chief asks 2")!.all().find((n) => cls(n).includes("wf-head"))!;
    const buttons = head.childNodes.filter((n) => n.nodeName === "BUTTON").map((n) => n.getAttribute("aria-label"));
    expect(buttons).toEqual(["Hide for later", "Dismiss The Chief asks 2"]);
    // a card's block has no ×
    expect(block("BILL-1 is on hold")!.all().some((n) => n.getAttribute("aria-label")?.startsWith("Dismiss"))).toBe(false);
  });

  it("takes the block away from the end of the chat; the pill still counts it and has Show 1 hidden; nothing is answered", async () => {
    await mount();
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-2 is on hold", "BILL-3 is on hold"]);
    expect(inPill("wf-show")).toBeUndefined();
    h.calls = [];
    await click(hideOf("BILL-2 is on hold"));
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-3 is on hold"]);
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
    expect(inPill("wf-step")?.textContent).toBe("1 of 2");
    const show = inPill("wf-show")!;
    expect(show.textContent).toBe("Show 1 hidden");
    expect(show.getAttribute("title")).toBe("Show 1 hidden");
    expect(show.getAttribute("aria-label")).toBe("Show 1 hidden");
    expect(show.all().some((n) => n.nodeName === "svg" && cls(n).includes("lucide-eye"))).toBe(true);
    // hiding is not answering: the item still waits, and nothing was asked of the computer
    expect(h.calls).toEqual([]);
    expect(keptHidden()).toEqual([{ id: "hold:t2", since: 2 }]);
  });

  it("with every block hidden: no section, the full count, Show 3 hidden, and no up and down", async () => {
    await mount();
    for (const t of ["BILL-1 is on hold", "BILL-2 is on hold", "BILL-3 is on hold"]) await click(hideOf(t));
    expect(section()).toBeUndefined();
    expect(blocks()).toHaveLength(0);
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
    expect(inPill("wf-show")?.textContent).toBe("Show 3 hidden");
    expect(inPill("wf-step")).toBeUndefined();
    expect(pillButton("Previous")).toBeUndefined();
    expect(pillButton("Next")).toBeUndefined();
    // the count goes nowhere then, and doesn't break
    h.scrolled = [];
    await click(inPill("wf-count"));
    expect(h.scrolled).toEqual([]);
  });
});

describe("up and down while some are hidden", () => {
  it("step through the blocks that show only, and x of N counts those", async () => {
    h.list = [hold(1), hold(2), hold(3), hold(4)];
    await mount();
    await click(hideOf("BILL-2 is on hold"));
    expect(inPill("wf-step")?.textContent).toBe("1 of 3");
    expect(pillButton("Previous")?.hasAttribute("disabled")).toBe(true);
    await click(pillButton("Next"));
    expect(inPill("wf-step")?.textContent).toBe("2 of 3");
    expect(lastScrolled()).toEqual({ title: "BILL-3 is on hold", at: "1" });
    expect(current()).toEqual(["BILL-3 is on hold"]);
    await click(pillButton("Next"));
    expect(inPill("wf-step")?.textContent).toBe("3 of 3");
    expect(lastScrolled()).toEqual({ title: "BILL-4 is on hold", at: "2" });
    expect(pillButton("Next")?.hasAttribute("disabled")).toBe(true);
    await click(pillButton("Previous"));
    await click(pillButton("Previous"));
    expect(inPill("wf-step")?.textContent).toBe("1 of 3");
    expect(lastScrolled()).toEqual({ title: "BILL-1 is on hold", at: "0" });
    // the count goes to the block it is at
    await click(pillButton("Next"));
    h.scrolled = [];
    await click(inPill("wf-count"));
    expect(lastScrolled()).toEqual({ title: "BILL-3 is on hold", at: "1" });
  });

  it("hiding the block they are at keeps them on a block that shows", async () => {
    await mount();
    await click(pillButton("Next"));
    await click(pillButton("Next"));
    expect(inPill("wf-step")?.textContent).toBe("3 of 3");
    await click(hideOf("BILL-3 is on hold"));
    expect(inPill("wf-step")?.textContent).toBe("2 of 2");
    expect(current()).toEqual(["BILL-2 is on hold"]);
  });
});

describe("Show N hidden", () => {
  it("shows them all again in their place, oldest first, and goes to the first of them", async () => {
    h.list = [hold(1), hold(2), hold(3), hold(4)];
    await mount();
    await click(hideOf("BILL-3 is on hold"));
    await click(hideOf("BILL-2 is on hold"));
    expect(inPill("wf-show")?.textContent).toBe("Show 2 hidden");
    h.scrolled = [];
    await click(inPill("wf-show"));
    await frames();
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-2 is on hold", "BILL-3 is on hold", "BILL-4 is on hold"]);
    expect(inPill("wf-show")).toBeUndefined();
    expect(inPill("wf-step")?.textContent).toBe("2 of 4");
    expect(current()).toEqual(["BILL-2 is on hold"]);
    expect(lastScrolled()).toEqual({ title: "BILL-2 is on hold", at: "1" });
    expect(kept.has("hersir.waiting.hidden")).toBe(false);
  });
});

describe("after a restart", () => {
  it("a hidden block is still hidden, also before the list is known, and Show brings it back", async () => {
    await mount();
    await click(hideOf("BILL-2 is on hold"));
    await unmount();
    // the window starts again: what waits isn't known yet, so nothing hidden is dropped
    h.list = null;
    await mount();
    expect(keptHidden()).toEqual([{ id: "hold:t2", since: 2 }]);
    await waits([hold(1), hold(2), hold(3)]);
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-3 is on hold"]);
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
    await click(inPill("wf-show"));
    await frames();
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-2 is on hold", "BILL-3 is on hold"]);
    expect(lastScrolled()).toEqual({ title: "BILL-2 is on hold", at: "1" });
  });

  it("once it no longer waits it is dropped, and the same card on hold again later shows", async () => {
    await mount();
    await click(hideOf("BILL-2 is on hold"));
    // answered (the hold cleared): it leaves the list, and what this computer keeps
    await waits([hold(1), hold(3)]);
    expect(kept.has("hersir.waiting.hidden")).toBe(false);
    expect(inPill("wf-count")?.textContent).toBe("2 waiting for you");
    expect(inPill("wf-show")).toBeUndefined();
    // the same card on hold again: a new item with the same id, and it shows
    await waits([hold(1), hold(3), hold(2, { since: 50 })]);
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-3 is on hold", "BILL-2 is on hold"]);
  });

  it("a new item that waits always shows next to the hidden ones", async () => {
    await mount();
    await click(hideOf("BILL-1 is on hold"));
    await waits([hold(1), hold(2), hold(3), question(9)]);
    expect(shown()).toEqual(["BILL-2 is on hold", "BILL-3 is on hold", "The Chief asks 9"]);
    expect(inPill("wf-count")?.textContent).toBe("4 waiting for you");
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
  });
});

describe("an address naming a hidden item (its notification, #/chat?item=<id>)", () => {
  it("shows that one again and goes to its block, not the other hidden ones", async () => {
    h.list = [hold(1), question(2), hold(3)];
    h.asked = [{ id: "m2", threadId: "c1", kind: "question", title: "The Chief asks 2", taskIds: [], tasks: [], answers: [], waiting: true, bodyMd: "",
      createdAt: 2, answer: null, closed: null, recommended: null } as ChatItem];
    await mount();
    await click(hideOf("The Chief asks 2"));
    await click(hideOf("BILL-3 is on hold"));
    await unmount();
    h.scrolled = [];
    await mount("m2");
    await frames();
    expect(shown()).toEqual(["BILL-1 is on hold", "The Chief asks 2"]);
    expect(keptHidden()).toEqual([{ id: "hold:t3", since: 3 }]);
    expect(lastScrolled()).toEqual({ title: "The Chief asks 2", at: "1" });
    expect(current()).toEqual(["The Chief asks 2"]);
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
  });

  it("once per address: hidden again while the address is the same, it stays hidden", async () => {
    h.list = [hold(1), question(2)];
    await mount();
    await click(hideOf("The Chief asks 2"));
    await unmount();
    await mount("m2");
    await frames();
    expect(shown()).toEqual(["BILL-1 is on hold", "The Chief asks 2"]);
    await click(hideOf("The Chief asks 2"));
    // the next read of waiting() (a new list, the same items) doesn't show it again
    await waits([hold(1), question(2)]);
    await frames();
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    expect(keptHidden()).toEqual([{ id: "m2", since: 2 }]);
  });

  it("an address naming an item that isn't hidden changes nothing that is hidden", async () => {
    h.list = [hold(1), question(2)];
    await mount();
    await click(hideOf("BILL-1 is on hold"));
    await unmount();
    await mount("m2");
    await frames();
    expect(shown()).toEqual(["The Chief asks 2"]);
    expect(keptHidden()).toEqual([{ id: "hold:t1", since: 1 }]);
  });
});

describe("a card to review (QA round 2)", () => {
  it("hidden, it stays hidden while a comment, a label or an edit moves its time, and still counts", async () => {
    h.list = [hold(1), review(2)];
    await mount();
    await click(hideOf("BILL-2 is ready for review"));
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    // a comment on the card: the same item, with the card's new time
    await waits([hold(1), review(2, 40)]);
    await waits([hold(1), review(2, 41)]);
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    expect(inPill("wf-count")?.textContent).toBe("2 waiting for you");
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
    expect(keptHidden()).toEqual([{ id: "review:t2", since: 2 }]);
    // and after a restart, with its time moved again
    await unmount();
    h.list = [hold(1), review(2, 42)];
    await mount();
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
  });

  it("once it leaves Review it is dropped, and back in Review later it shows, as something new", async () => {
    h.list = [hold(1), review(2)];
    await mount();
    await click(hideOf("BILL-2 is ready for review"));
    // sent back (or merged): it no longer waits
    await waits([hold(1)]);
    expect(kept.has("hersir.waiting.hidden")).toBe(false);
    expect(inPill("wf-show")).toBeUndefined();
    await waits([hold(1), review(2, 90)]);
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-2 is ready for review"]);
  });

  it("HT-93: from Review to Deploy it leaves the list: no block shows, the pill doesn't count it, the hidden review is dropped", async () => {
    h.list = [hold(1), review(2)];
    await mount();
    await click(hideOf("BILL-2 is ready for review"));
    expect(inPill("wf-count")?.textContent).toBe("2 waiting for you");
    // merged: the PR check moved it to Deploy, and the next read of waiting() no longer has it
    await waits([hold(1)]);
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    expect(inPill("wf-count")?.textContent).toBe("1 waiting for you");
    expect(inPill("wf-show")).toBeUndefined();
    expect(kept.has("hersir.waiting.hidden")).toBe(false);
  });

  it("HT-93: a card to deploy hidden before the update is dropped at the first read, which has no deploy entry", async () => {
    kept.set("hersir.waiting.hidden", JSON.stringify([{ id: "deploy:t2", since: 60 }, { id: "review:t3", since: 3 }]));
    h.list = [hold(1), review(3, 50)];
    await mount();
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
    expect(keptHidden()).toEqual([{ id: "review:t3", since: 3 }]);
  });

  it("a card on hold is still matched by its time: on hold again later, it shows", async () => {
    h.list = [hold(1), review(2)];
    await mount();
    await click(hideOf("BILL-1 is on hold"));
    await waits([hold(1, { since: 70 }), review(2)]);
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-2 is ready for review"]);
  });
});

describe("a failed read of what waits (QA round 2)", () => {
  it("drops nothing hidden: once it reads again, the same blocks are still hidden", async () => {
    await mount();
    await click(hideOf("BILL-2 is on hold"));
    await fails();
    expect(keptHidden()).toEqual([{ id: "hold:t2", since: 2 }]);
    await fails(false);
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-3 is on hold"]);
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
  });

  it("drops nothing hidden after a restart that starts with a failed read", async () => {
    await mount();
    await click(hideOf("BILL-2 is on hold"));
    await unmount();
    h.failed = true;
    await mount();
    expect(keptHidden()).toEqual([{ id: "hold:t2", since: 2 }]);
    await fails(false);
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-3 is on hold"]);
  });
});

describe("another computer's workspace (QA round 2)", () => {
  it("a block hidden there carries that computer, and this computer's workspace neither shows nor drops it", async () => {
    h.remote = { id: "host-b", name: "Studio" };
    await mount();
    await click(hideOf("BILL-2 is on hold"));
    expect(keptHidden()).toEqual([{ id: "hold:t2", since: 2, host: "host-b" }]);
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-3 is on hold"]);
    await unmount();
    // this computer's workspace: other items wait here, and its own hidden block is apart
    h.remote = null;
    h.list = [hold(7), hold(8)];
    await mount();
    expect(shown()).toEqual(["BILL-7 is on hold", "BILL-8 is on hold"]);
    expect(inPill("wf-show")).toBeUndefined();
    await click(hideOf("BILL-8 is on hold"));
    expect(keptHidden()).toEqual([{ id: "hold:t2", since: 2, host: "host-b" }, { id: "hold:t8", since: 8 }]);
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
    await click(inPill("wf-show"));
    expect(keptHidden()).toEqual([{ id: "hold:t2", since: 2, host: "host-b" }]);
    await unmount();
    // back on the other computer's workspace, its block is still hidden there
    h.remote = { id: "host-b", name: "Studio" };
    h.list = [hold(1), hold(2), hold(3)];
    await mount();
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-3 is on hold"]);
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
  });
});

describe("an agent run's question opened from its notification (#/chat?item=permission:<run>:<question>, QA round 2)", () => {
  it("hidden, it shows again, current and scrolled to; the other hidden ones stay hidden", async () => {
    h.list = [hold(1), runAsk(2), hold(3)];
    await mount();
    await click(hideOf("Backend Agent asks to run a command 2"));
    await click(hideOf("BILL-3 is on hold"));
    await unmount();
    h.scrolled = [];
    await mount("permission:r2:fake-ask-1");
    await frames();
    expect(shown()).toEqual(["BILL-1 is on hold", "Backend Agent asks to run a command 2"]);
    expect(keptHidden()).toEqual([{ id: "hold:t3", since: 3 }]);
    expect(lastScrolled()).toEqual({ title: "Backend Agent asks to run a command 2", at: "1" });
    expect(current()).toEqual(["Backend Agent asks to run a command 2"]);
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
  });

  it("not hidden, the chat goes to its block", async () => {
    h.list = [hold(1), hold(2), runAsk(3)];
    h.scrolled = [];
    await mount("permission:r3:fake-ask-1");
    await frames();
    expect(lastScrolled()).toEqual({ title: "Backend Agent asks to run a command 3", at: "2" });
    expect(current()).toEqual(["Backend Agent asks to run a command 3"]);
  });
});
