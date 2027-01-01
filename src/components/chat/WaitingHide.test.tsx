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
// HT-84: the cards to review are one block, "Ready for review" (its aria-label), with a row per card.
// HT-82: what the Chief asks is its ask block (section.ask-block, its head .ask-head), labelled by its ask, which chatItem
// reads: here it answers as the ask that waits, titled as its entry.
// Jeffrey's boss (2026-12-21): on a computer Waiting for you floats in the chat's corner, the block you are at open and the
// others one row each. These tests run there (HT-152: a phone hides nothing, as it has no pill to show them again): what
// shows is the open block and the rows (shown), and a row's Hide for later is reached as you would, by clicking the row.
// React renders the real ChatThread into the stand-in DOM of ChatCardMerge.test.tsx (copied: there is no DOM library in
// the project), with querySelector for a block's place and closest for tag names. What waits is a store the test changes;
// the api never answers; localStorage is a Map; animation frames run when the test says so.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatItem, Member, PullRow, Waiting } from "../../types";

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
  /** As Element.querySelectorAll, for one .class: a phone's chat asks for its message groups (HT-157). */
  querySelectorAll(sel: string): FakeNode[] {
    const m = /^\.([\w-]+)$/.exec(sel);
    if (!m) throw new Error(`the stand-in DOM can't select all ${sel}`);
    return this.all().slice(1).filter((n) => n.nodeType === 1 && (n.getAttribute("class") ?? "").split(" ").includes(m[1]!));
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
  /** HT-84: what pullRequestsFor answers for the card ids it is asked; null: it never answers. */
  pulls: null as null | ((ids: string[]) => PullRow[]),
  /** The phone's layout; false: a computer's, with the corner. */
  phone: false,
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
    h.calls.push(k);
    // HT-84: the rows of the cards to review answer when a test gives them; nothing else answers
    if (k === "pullRequestsFor" && h.pulls) return Promise.resolve(h.pulls(a[0] as string[]));
    return new Promise(() => {});
  };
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
vi.mock("../phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => h.phone, useVisualViewport: () => {} }));
vi.mock("../../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
// HT-82: an ask's block reads its ask (chatItem, by its id): it answers as the ask that waits, titled as its entry of the list
vi.mock("../../lib/useData", () => ({ useData: (fetch: () => unknown, deps: unknown[] = []) => {
  const w = /chatItem/.test(String(fetch)) ? h.list?.find((x) => x.id === deps[0]) : undefined;
  const data = !/chatItem/.test(String(fetch)) ? [] : w ? { id: w.id, kind: w.kind, title: w.title, bodyMd: w.text, answers: w.answers ?? [], waiting: true } : null;
  return { data, error: null, reload: () => {}, setData: () => {} };
}, onWrites: () => () => {} }));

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
/** What the Chief's answer asks before a tool runs (HT-17): no card, no project. */
const chiefTool = (n: number): Waiting => ({ id: `permission:chat-run-${n}:req-1`, kind: "permission", title: "The Chief asks to use Read",
  text: "Read /work/SKILL.md", since: n, links: [] });
/** What the Chief asks you in this chat (message m<n>). */
const question = (n: number): Waiting => ({ id: `m${n}`, kind: "question", title: `The Chief asks ${n}`, text: `Which one ${n}?`, since: n, links: [] });

let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
/** Mounts the chat. On a computer Waiting for you above the text box starts closed: then it opens it, as the pill's button
 *  does, unless `shut`. */
async function mount(item?: string, shut = false) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(<ChatThread threadId="c1" agent={lead} item={item} />); });
  await act(async () => { await new Promise((r) => setTimeout(r, 0)); });
  if (!shut) await open();
}
/** Opens Waiting for you above the text box, as the pill's button does, if it is closed. */
async function open() {
  const b = pillButton("Show what waits");
  if (b) await act(async () => { fire(b, "click"); });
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
// HT-82: what the Chief asks is its ask block (AskBlock), titled by its ask
const blocks = () => container.all().filter((n) => n.nodeName === "SECTION" && (cls(n).includes("waiting-block") || cls(n).includes("ask-block")));
/** In the corner a block you aren't at is a row (wf-row): its title, the cards to review's without their count. */
const rowLabel = (r: FakeNode) => (r.all().find((n) => n.nodeName === "B")?.textContent ?? "").replace(/^(Ready for review) · .*$/, "$1");
const shown = () => container.all().filter((n) => blocks().includes(n) || (n.nodeName === "BUTTON" && cls(n).includes("wf-row")))
  .map((n) => (n.nodeName === "BUTTON" ? rowLabel(n) : n.getAttribute("aria-label")));
const section = () => container.all().find((n) => n.nodeName === "SECTION" && cls(n).includes("waiting-for-you"));
const pill = () => container.all().find((n) => cls(n).includes("waiting-pill"));
const inPill = (c: string) => pill()?.all().find((n) => cls(n).includes(c));
const pillButton = (label: string) => pill()?.all().find((n) => n.nodeName === "BUTTON" && n.getAttribute("aria-label") === label);
const block = (title: string) => blocks().find((b) => b.getAttribute("aria-label") === title);
/** The block's Hide for later; a row is clicked first, which opens its block, as you would. */
const hideOf = (title: string) => {
  const r = block(title) ? undefined : container.all().find((n) => n.nodeName === "BUTTON" && cls(n).includes("wf-row") && rowLabel(n) === title);
  if (r) act(() => { fire(r, "click"); });
  return block(title)?.all().find((n) => n.nodeName === "BUTTON" && n.getAttribute("aria-label") === "Hide for later");
};
const current = () => blocks().filter((b) => b.getAttribute("aria-current") === "true").map((b) => b.getAttribute("aria-label"));
const keptHidden = () => JSON.parse(kept.get("hersir.waiting.hidden") ?? "[]");
const lastScrolled = () => {
  const n = h.scrolled.at(-1) as FakeNode | undefined;
  return n ? { title: n.getAttribute("aria-label"), at: n.getAttribute("data-waiting") } : null;
};

beforeEach(() => {
  kept.clear();
  queued.clear();
  Object.assign(h, { list: [hold(1), hold(2), hold(3)], failed: false, remote: null, asked: [], calls: [], scrolled: [], pulls: null, phone: false });
});
afterEach(async () => { await unmount(); vi.useRealTimers(); });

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
    // HT-82: an ask's head is its block's (ask-head); the ask is in the sheet above the text box, whose head folds it first
    const head = block("The Chief asks 2")!.all().find((n) => cls(n).includes("ask-head"))!;
    const buttons = head.childNodes.filter((n) => n.nodeName === "BUTTON").map((n) => n.getAttribute("aria-label"));
    expect(buttons).toEqual(["Fold the question", "Hide for later", "Dismiss The Chief asks 2"]);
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
    // you were at it (its row opened it), so the pill is at the next one
    expect(inPill("wf-step")?.textContent).toBe("2 of 2");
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
    // you were at it (its row opened it), so the pill is at the next one; back to the first
    expect(inPill("wf-step")?.textContent).toBe("2 of 3");
    expect(current()).toEqual(["BILL-3 is on hold"]);
    await click(pillButton("Previous"));
    expect(inPill("wf-step")?.textContent).toBe("1 of 3");
    expect(pillButton("Previous")?.hasAttribute("disabled")).toBe(true);
    await click(pillButton("Next"));
    await frames();
    expect(inPill("wf-step")?.textContent).toBe("2 of 3");
    expect(lastScrolled()).toEqual({ title: "BILL-3 is on hold", at: "1" });
    expect(current()).toEqual(["BILL-3 is on hold"]);
    await click(pillButton("Next"));
    await frames();
    expect(inPill("wf-step")?.textContent).toBe("3 of 3");
    expect(lastScrolled()).toEqual({ title: "BILL-4 is on hold", at: "2" });
    expect(pillButton("Next")?.hasAttribute("disabled")).toBe(true);
    await click(pillButton("Previous"));
    await click(pillButton("Previous"));
    await frames();
    expect(inPill("wf-step")?.textContent).toBe("1 of 3");
    expect(lastScrolled()).toEqual({ title: "BILL-1 is on hold", at: "0" });
    // the count goes to the block it is at
    await click(pillButton("Next"));
    h.scrolled = [];
    await click(inPill("wf-count"));
    await frames();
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
    await open();
    expect(shown()).toEqual(["BILL-1 is on hold", "BILL-3 is on hold"]);
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
    expect(inPill("wf-show")?.textContent).toBe("Show 1 hidden");
    await click(inPill("wf-show"));
    await frames();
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
    // the Chief's ask is in the sheet above the text box: the pill counts the rest
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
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
    await frames();
    expect(shown()).toEqual(["The Chief asks 2"]);
    expect(keptHidden()).toEqual([{ id: "hold:t1", since: 1 }]);
  });
});

describe("a card to review (QA round 2)", () => {
  it("hidden, it stays hidden while a comment, a label or an edit moves its time, and still counts", async () => {
    h.list = [hold(1), review(2)];
    await mount();
    await click(hideOf("Ready for review"));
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
    await click(hideOf("Ready for review"));
    // sent back (or merged): it no longer waits
    await waits([hold(1)]);
    expect(kept.has("hersir.waiting.hidden")).toBe(false);
    expect(inPill("wf-show")).toBeUndefined();
    await waits([hold(1), review(2, 90)]);
    expect(shown()).toEqual(["BILL-1 is on hold", "Ready for review"]);
  });

  it("HT-93: from Review to Deploy it leaves the list: no block shows, the pill doesn't count it, the hidden review is dropped", async () => {
    h.list = [hold(1), review(2)];
    await mount();
    await click(hideOf("Ready for review"));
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
    expect(shown()).toEqual(["BILL-1 is on hold", "Ready for review"]);
  });
});

describe("a failed read of what waits (QA round 2)", () => {
  it("drops nothing hidden: once it reads again, the same blocks are still hidden", async () => {
    await mount();
    await click(hideOf("BILL-2 is on hold"));
    await fails();
    expect(keptHidden()).toEqual([{ id: "hold:t2", since: 2 }]);
    await fails(false);
    await open();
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
    await open();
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
    await frames();
    expect(lastScrolled()).toEqual({ title: "Backend Agent asks to run a command 3", at: "2" });
    expect(current()).toEqual(["Backend Agent asks to run a command 3"]);
  });
});

// HT-84 QA: the cards to review as one block in the real chat: the pill counts each card and up and down step to the block
// once; Hide for later on it hides its cards, and a card that reaches Review later shows it again, with that card; the rows
// follow their cards and what pullRequestsFor reads (asked again every minute while a row's checks run).
describe("HT-84: the cards to review as one block, in the chat", () => {
  const rowsIn = (title = "Ready for review") => block(title)?.all().filter((n) => n.nodeName === "LI" && cls(n).includes("wf-review-row"))
    .map((n) => n.getAttribute("aria-label")) ?? [];
  const headCount = () => block("Ready for review")?.all().find((n) => cls(n).includes("wf-head-count"))?.textContent ?? null;
  const row = (label: string) => block("Ready for review")?.all().find((n) => n.nodeName === "LI" && n.getAttribute("aria-label") === label);
  const buttonIn = (r: FakeNode | undefined, text: string) => r?.all().find((n) => n.nodeName === "BUTTON" && n.textContent === text);
  const asked = () => h.calls.filter((k) => k === "pullRequestsFor").length;
  /** Card n's pull request as pullRequestsFor reads it. */
  const pr = (n: number, o: Partial<PullRow> = {}): PullRow => ({ taskId: `t${n}`, identifier: `BILL-${n}`, title: `PR ${n}`, url: `https://github.com/acme/billing/pull/${n}`,
    number: n, provider: "github", branch: `b${n}`, base: "main", state: "open", checks: "passed", conflicts: false, qa: "passed", additions: 1, deletions: 1, files: 1, ...o });
  const flush = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });

  it("3 cards in Review: one block, Ready for review with 3 cards and a row each; the pill counts 3 and steps to the block once", async () => {
    h.list = [hold(1), review(2), review(3), review(4)];
    await mount();
    expect(shown()).toEqual(["BILL-1 is on hold", "Ready for review"]);
    expect(inPill("wf-count")?.textContent).toBe("4 waiting for you");
    expect(inPill("wf-step")?.textContent).toBe("1 of 2");
    // in the corner the block opens once the pill is at it
    await click(pillButton("Next"));
    await frames();
    expect(headCount()).toBe("3 cards");
    expect(rowsIn()).toEqual(["BILL-2 Card 2", "BILL-3 Card 3", "BILL-4 Card 4"]);
    expect(inPill("wf-step")?.textContent).toBe("2 of 2");
    expect(pillButton("Next")?.hasAttribute("disabled")).toBe(true);
    expect(current()).toEqual(["Ready for review"]);
    expect(lastScrolled()).toEqual({ title: "Ready for review", at: "1" });
    // only cards to review: one block, the pill says 3 and 1 of 1
    await waits([review(2), review(3), review(4)]);
    expect(shown()).toEqual(["Ready for review"]);
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
    expect(inPill("wf-step")?.textContent).toBe("1 of 1");
  });

  it("Hide for later hides the block and its cards; a card that reaches Review later shows it again, with that card", async () => {
    h.list = [hold(1), review(2), review(3), review(4)];
    await mount();
    await click(hideOf("Ready for review"));
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    expect(inPill("wf-count")?.textContent).toBe("4 waiting for you");
    expect(inPill("wf-show")?.textContent).toBe("Show 3 hidden");
    expect(inPill("wf-step")?.textContent).toBe("1 of 1");
    expect(keptHidden()).toEqual([{ id: "review:t2", since: 2 }, { id: "review:t3", since: 3 }, { id: "review:t4", since: 4 }]);
    // still hidden after a restart
    await unmount();
    await mount();
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    // BILL-5 reaches Review
    await waits([hold(1), review(2), review(3), review(4), review(5)]);
    expect(shown()).toEqual(["BILL-1 is on hold", "Ready for review"]);
    await click(pillButton("Next"));
    expect(rowsIn()).toEqual(["BILL-2 Card 2", "BILL-3 Card 3", "BILL-4 Card 4", "BILL-5 Card 5"]);
    expect(headCount()).toBe("4 cards");
    expect(inPill("wf-count")?.textContent).toBe("5 waiting for you");
    expect(inPill("wf-show")).toBeUndefined();
  });

  it("Show 3 hidden shows the block again, current, and keeps nothing hidden", async () => {
    h.list = [hold(1), review(2), review(3), review(4)];
    await mount();
    await click(hideOf("Ready for review"));
    h.scrolled = [];
    await click(inPill("wf-show"));
    await frames();
    expect(shown()).toEqual(["BILL-1 is on hold", "Ready for review"]);
    expect(rowsIn()).toHaveLength(3);
    expect(current()).toEqual(["Ready for review"]);
    expect(lastScrolled()).toEqual({ title: "Ready for review", at: "1" });
    expect(kept.has("hersir.waiting.hidden")).toBe(false);
  });

  it("a card's address (#/chat?item=review:<card>) goes to the block, shown again when hidden", async () => {
    h.list = [hold(1), review(2), review(3)];
    await mount();
    await click(hideOf("Ready for review"));
    await unmount();
    h.scrolled = [];
    await mount("review:t3");
    await frames();
    await frames();
    expect(shown()).toEqual(["BILL-1 is on hold", "Ready for review"]);
    expect(rowsIn()).toEqual(["BILL-2 Card 2", "BILL-3 Card 3"]);
    expect(lastScrolled()).toEqual({ title: "Ready for review", at: "1" });
    expect(current()).toEqual(["Ready for review"]);
  });

  it("a card that leaves Review leaves the block, and the block goes with its last row", async () => {
    h.list = [hold(1), review(2), review(3)];
    await mount();
    await click(pillButton("Next"));
    expect(rowsIn()).toEqual(["BILL-2 Card 2", "BILL-3 Card 3"]);
    // merged, or sent back: the next read of waiting() no longer has it
    await waits([hold(1), review(3)]);
    expect(rowsIn()).toEqual(["BILL-3 Card 3"]);
    expect(headCount()).toBe("1 card");
    expect(inPill("wf-count")?.textContent).toBe("2 waiting for you");
    await waits([hold(1)]);
    expect(shown()).toEqual(["BILL-1 is on hold"]);
    expect(block("Ready for review")).toBeUndefined();
    expect(inPill("wf-count")?.textContent).toBe("1 waiting for you");
  });

  it("the rows show what pullRequestsFor reads: Conflicts turn Merge off with why, a Bitbucket row has Open on Bitbucket", async () => {
    h.pulls = (ids) => ids.map((id) => {
      const n = Number(id.slice(1));
      return n === 2 ? pr(2, { conflicts: true }) : n === 3 ? pr(3, { provider: "bitbucket", url: "https://bitbucket.org/acme/billing/pull-requests/3" }) : pr(n);
    });
    h.list = [review(2), review(3), review(4)];
    await mount();
    await flush();
    expect(h.calls).toContain("pullRequestsFor");
    const two = row("BILL-2 Card 2");
    expect(two?.all().some((n) => cls(n).includes("pr-conflicts") && n.textContent === "Conflicts")).toBe(true);
    const merge = buttonIn(two, "Merge");
    expect(merge?.hasAttribute("disabled")).toBe(true);
    expect(merge?.getAttribute("title")).toBe("It has conflicts with its base: send it back, or fix them first");
    expect(buttonIn(row("BILL-3 Card 3"), "Merge")).toBeUndefined();
    expect(buttonIn(row("BILL-3 Card 3"), "Open on Bitbucket")).toBeDefined();
    expect(buttonIn(row("BILL-4 Card 4"), "Merge")?.hasAttribute("disabled")).toBe(false);
    // its branch from the read: "b4 → main"
    expect(row("BILL-4 Card 4")?.all().find((n) => cls(n).includes("pr-branch"))?.textContent).toBe("b4 → main");
  });

  it("while a row's checks run, the rows are asked again every minute; once none run, no more", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    let running = true;
    h.pulls = (ids) => ids.map((id) => pr(Number(id.slice(1)), { checks: id === "t3" && running ? "running" : "passed" }));
    h.list = [review(2), review(3)];
    await mount();
    await flush();
    const first = asked();
    expect(first).toBeGreaterThan(0);
    expect(row("BILL-3 Card 3")?.all().some((n) => cls(n).includes("pr-standing") && n.textContent === "Checks running")).toBe(true);
    await act(async () => { vi.advanceTimersByTime(60_000); });
    await flush();
    expect(asked()).toBe(first + 1);
    // the checks are done
    running = false;
    await act(async () => { vi.advanceTimersByTime(60_000); });
    await flush();
    expect(asked()).toBe(first + 2);
    expect(row("BILL-3 Card 3")?.all().some((n) => n.textContent === "Checks running")).toBe(false);
    await act(async () => { vi.advanceTimersByTime(180_000); });
    await flush();
    expect(asked()).toBe(first + 2);
  });

  it("with no checks running, a minute asks nothing", async () => {
    vi.useFakeTimers({ toFake: ["setInterval", "clearInterval"] });
    h.pulls = (ids) => ids.map((id) => pr(Number(id.slice(1))));
    h.list = [review(2)];
    await mount();
    await flush();
    const first = asked();
    await act(async () => { vi.advanceTimersByTime(120_000); });
    await flush();
    expect(asked()).toBe(first);
  });
});

// Jeffrey (2026-12-22): on a computer, the pill above the text box, as wide as the box, closed at first; open, over the chat
// above it: the block you are at open, every other block one row. Hiding, Show N hidden, up and down and the rows work on it
// there.
describe("above the text box (a computer's)", () => {
  beforeEach(() => { h.phone = false; });
  /** The blocks open (the one you are at); shown() has the rows too. */
  const opened = () => blocks().map((b) => b.getAttribute("aria-label"));
  const corner = () => container.all().find((n) => cls(n).includes("waiting-corner"));
  const rows = () => container.all().filter((n) => n.nodeName === "BUTTON" && cls(n).includes("wf-row"));
  const rowTitles = () => rows().map((r) => r.all().find((x) => x.nodeName === "B")?.textContent);
  const rowOf = (title: string) => rows().find((r) => r.all().find((x) => x.nodeName === "B")?.textContent === title);

  it("starts closed, in the text box's column: only the pill, whose button opens it", async () => {
    await mount(undefined, true);
    expect(corner()!.parentNode).toBe(container.all().find((n) => cls(n).includes("chat-col") && n.closest(".chat-composer")));
    expect(cls(corner()!)).toContain("folded");
    expect(section()).toBeUndefined();
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
    await click(pillButton("Show what waits"));
    expect(cls(corner()!)).not.toContain("folded");
    expect(opened()).toEqual(["BILL-1 is on hold"]);
  });

  it("is closed again once nothing waits, so what comes next comes closed", async () => {
    await mount();
    expect(cls(corner()!)).not.toContain("folded");
    await waits([]);
    expect(corner()).toBeUndefined();
    await waits([hold(1)]);
    expect(cls(corner()!)).toContain("folded");
  });

  it("is there, outside the conversation, with the pill; open, the block it is at is open, the others are rows", async () => {
    await mount();
    expect(corner()).toBeDefined();
    expect(corner()!.closest(".chat-scroll")).toBeNull();
    expect(pill()!.parentNode).toBe(corner());
    expect(section()!.parentNode).toBe(corner());
    expect(opened()).toEqual(["BILL-1 is on hold"]);
    expect(current()).toEqual(["BILL-1 is on hold"]);
    expect(rowTitles()).toEqual(["BILL-2 is on hold", "BILL-3 is on hold"]);
  });

  it("a click on a row opens its block there, and scrolls only the corner to it", async () => {
    await mount();
    await click(rowOf("BILL-3 is on hold"));
    await frames();
    expect(opened()).toEqual(["BILL-3 is on hold"]);
    expect(rowTitles()).toEqual(["BILL-1 is on hold", "BILL-2 is on hold"]);
    expect(inPill("wf-step")?.textContent).toBe("3 of 3");
    expect((h.scrolled.at(-1) as FakeNode).closest(".waiting-corner")).toBe(corner());
  });

  it("Hide for later on the open block opens the next; the pill still counts it and has Show 1 hidden, which brings it back", async () => {
    await mount();
    h.calls = [];
    await click(hideOf("BILL-1 is on hold"));
    expect(opened()).toEqual(["BILL-2 is on hold"]);
    expect(rowTitles()).toEqual(["BILL-3 is on hold"]);
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
    expect(pillButton("Show 1 hidden")).toBeDefined();
    expect(h.calls).toEqual([]);
    await click(pillButton("Show 1 hidden"));
    await frames();
    expect(opened()).toEqual(["BILL-1 is on hold"]);
    expect(rowTitles()).toEqual(["BILL-2 is on hold", "BILL-3 is on hold"]);
  });

  it("with every block hidden: only the pill, with the full count and Show 3 hidden", async () => {
    await mount();
    for (const n of [1, 2, 3]) await click(hideOf(`BILL-${n} is on hold`));
    expect(section()).toBeUndefined();
    expect(inPill("wf-count")?.textContent).toBe("3 waiting for you");
    expect(pillButton("Show 3 hidden")).toBeDefined();
  });

  it("the pill's last button folds it to the pill, and Next opens it again at the next block", async () => {
    await mount();
    expect(pillButton("Fold")!.getAttribute("aria-expanded")).toBe("true");
    await click(pillButton("Fold"));
    expect(cls(corner()!)).toContain("folded");
    expect(section()).toBeUndefined();
    expect(pillButton("Show what waits")!.getAttribute("aria-expanded")).toBe("false");
    await click(pillButton("Next"));
    expect(cls(corner()!)).not.toContain("folded");
    expect(opened()).toEqual(["BILL-2 is on hold"]);
  });

  it("an address naming a hidden item opens the corner at it, also while it is folded", async () => {
    kept.set("hersir.waiting.hidden", JSON.stringify([{ id: "hold:t2", since: 2 }]));
    await mount();
    await click(pillButton("Fold"));
    expect(cls(corner()!)).toContain("folded");
    // its notification opens the chat at it: the same chat, now with the address
    await act(async () => { root!.render(<ChatThread threadId="c1" agent={lead} item="hold:t2" />); });
    for (let i = 0; i < 3; i++) await frames();
    expect(cls(corner()!)).not.toContain("folded");
    expect(opened()).toEqual(["BILL-2 is on hold"]);
    expect(lastScrolled()).toEqual({ title: "BILL-2 is on hold", at: "1" });
  });
});

// HT-17: what the Chief's (or a Coordinator's) answer asks before a tool runs holds up that answer ("Waiting for your OK below"):
// it is the sheet above the text box, before the Chief's questions, and Waiting for you closes to its pill when it comes, so
// one thing with buttons is in front of you. An agent run's question, about its card, waits with the rest.
describe("what an answer asks before a tool runs", () => {
  const corner = () => container.all().find((n) => cls(n).includes("waiting-corner"));
  const sheets = () => container.all().filter((n) => n.nodeName === "SECTION" && (cls(n).includes("waiting-sheet") || cls(n).includes("ask-sheet")));
  const sheet = () => sheets()[0];
  const rows = () => container.all().filter((n) => n.nodeName === "BUTTON" && cls(n).includes("wf-row"));

  it("on a computer: the sheet above the text box, before the question; Waiting for you closes when it comes and stays closed", async () => {
    h.phone = false;
    h.list = [hold(1), question(2)];
    await mount();
    expect(cls(corner()!)).not.toContain("folded");
    expect(sheet()!.getAttribute("aria-label")).toBe("The Chief asks 2");
    await waits([hold(1), question(2), chiefTool(3)]);
    expect(sheets().map((n) => n.getAttribute("aria-label"))).toEqual(["The Chief asks to use Read"]);
    expect(cls(sheet()!)).toContain("waiting-sheet");
    expect(sheet()!.closest(".waiting-corner")).toBeNull();
    expect(sheet()!.closest(".chat-composer")).not.toBeNull();
    expect(cls(corner()!)).toContain("folded");
    expect(section()).toBeUndefined();
    // the pill counts the rest: the card on hold, and the question, which waits in the corner now
    expect(inPill("wf-count")?.textContent).toBe("2 waiting for you");
    await click(pillButton("Show what waits"));
    expect(current()).toEqual(["BILL-1 is on hold"]);
    expect(rows()).toHaveLength(1);
    // answered: it leaves, the question takes the sheet again, and Waiting for you is closed, as at first
    await waits([hold(1), question(2)]);
    expect(sheet()!.getAttribute("aria-label")).toBe("The Chief asks 2");
    expect(cls(corner()!)).toContain("folded");
  });

  it("folds the corner when it comes, also after you opened the corner yourself", async () => {
    h.phone = false;
    await mount();
    await click(pillButton("Fold"));
    await click(pillButton("Show what waits"));
    expect(cls(corner()!)).not.toContain("folded");
    await waits([hold(1), hold(2), chiefTool(3)]);
    expect(cls(corner()!)).toContain("folded");
  });

  it("an agent run's question before a tool runs waits with the rest, above the text box", async () => {
    h.phone = false;
    h.list = [runAsk(1), hold(2)];
    await mount();
    expect(sheet()).toBeUndefined();
    expect(cls(corner()!)).not.toContain("folded");
    expect(current()).toEqual(["Backend Agent asks to run a command 1"]);
  });

  it("not on a phone: there it is the phone's own block at the end of the chat (HT-151), and a phone has no pill (HT-152)", async () => {
    h.phone = true;
    h.list = [hold(1), chiefTool(2), question(3)];
    await mount();
    expect(sheet()).toBeUndefined();
    expect(pill()).toBeUndefined();
    const block = container.all().find((n) => cls(n).includes("pb-permission"))!;
    expect(block.getAttribute("aria-label")).toBe("The Chief asks to use Read");
    expect(block.closest(".waiting-for-you")).toBe(section());
    // the Chief's question too: the phone's block, not the sheet (and not docked to one line in the chat)
    const ask = container.all().find((n) => cls(n).includes("pb-ask"))!;
    expect(ask.getAttribute("aria-label")).toBe("The Chief asks 3");
    expect(ask.closest(".waiting-for-you")).toBe(section());
    expect(container.all().some((n) => cls(n).includes("ask-sheet"))).toBe(false);
    expect(section()!.closest(".chat-scroll")).not.toBeNull();
  });
});
