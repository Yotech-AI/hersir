// GA-190 QA: long lists draw only what is in sight. A chat of 1,000 messages and a run's log of 1,000 lines put only the
// groups (lines) in sight, and a margin around them, in the page; each is measured as it shows, so scrolling shows it at
// its height, and what you read doesn't jump; the chat follows the answer at its bottom and keeps its place when you
// scrolled up. React itself renders here, with @tanstack/react-virtual as the app uses it, into the stand-in DOM of
// StreamParses.test.tsx (copied: there is no DOM library in the project): blocks stack, text takes lines, the boxes that
// scroll have their CSS heights; scroll boxes clamp and fire their scroll event; there is a ResizeObserver and the window's
// timers; settle() lets the page settle as a browser does. useChat is a store the test changes; the api is a fake.
// HT-82 QA: the asks under the chat's last answer are left out of Waiting for you, the pill counts them and goes to their
// blocks in the chat; an ask's address keeps the chat's last message in view when Waiting for you under it fills the view.
// Jeffrey's boss (2026-12-21): on a computer Waiting for you floats in the chat's corner, so only on a phone is it under it.
import { act, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatMessage, Host, LiveRun, Member, Run, SeqEvent, Task, Team, Waiting } from "../types";

// ---- a stand-in DOM, as much of it as React DOM and the virtualizer use ----
const HTML = "http://www.w3.org/1999/xhtml";
type Listener = { f: (e: unknown) => void; capture: boolean };

// The layout (GA-190). Blocks stack; the other text in a block takes a line of LINE px per CHARS characters; the boxes
// in CSS below have their height, max-height (they scroll) and padding, from src/styles. A test can give nodes a height
// of their own with `layout.fixed`. Margins, widths and wrapping by words are left out.
const LINE = 20, CHARS = 80, WIDTH = 760;
const BLOCK = new Set(["DIV", "P", "UL", "OL", "LI", "PRE", "SECTION", "H1", "H2", "H3", "H4", "H5", "H6", "BLOCKQUOTE", "TABLE", "TR", "DL",
  "DT", "DD", "HR", "DETAILS", "SUMMARY", "FORM"]);
const CSS: Record<string, { height?: number; maxHeight?: number; pad?: number }> = {
  // flex: 1 in the window: 800px tall here
  "chat-scroll": { height: 800 },
  "chat-col": { pad: 24 },
  "run-stream": { maxHeight: 320, pad: 10 },
  // the line with the day (HT-9): 18px, and 18px under it
  "chat-day": { height: 36 },
  // HT-60 QA: a Coordinator's conversation in the side panel, 600px tall here
  "coord-scroll": { height: 600 },
};
const layout = { fixed: (_n: FakeNode): number | undefined => undefined };
const cssOf = (n: FakeNode) => cls(n).map((c) => CSS[c]).find(Boolean) ?? {};
/** What is in `n`: its blocks stacked, a line per CHARS characters of its other text, and its padding. */
function contentHeight(n: FakeNode): number {
  let h = 0, text = 0;
  for (const c of n.childNodes) {
    if (c.nodeType === 1 && BLOCK.has(c.nodeName)) h += boxHeight(c);
    else text += c.textContent.trim().length;
  }
  return h + LINE * Math.ceil(text / CHARS) + 2 * (cssOf(n).pad ?? 0);
}
/** How tall `n` draws: a height a test gave it, its style's, its CSS's, else what is in it (up to its max-height). */
function boxHeight(n: FakeNode): number {
  if (n.nodeType !== 1) return 0;
  const fixed = n.ownHeight ?? layout.fixed(n);
  if (fixed !== undefined) return fixed;
  const style = parseFloat(String(n.style.height ?? ""));
  if (!Number.isNaN(style)) return style;
  const c = cssOf(n);
  return c.height ?? Math.min(contentHeight(n), c.maxHeight ?? Infinity);
}
/** Where `n`'s top is in the window: under its parent's padding and the blocks before it, less what its parent scrolled. */
function docTop(n: FakeNode): number {
  const p = n.parentNode;
  if (!p || p.nodeType !== 1) return 0;
  let y = docTop(p) + (cssOf(p).pad ?? 0) - p.scrollTop;
  for (const c of p.childNodes) {
    if (c === n) break;
    if (c.nodeType === 1 && BLOCK.has(c.nodeName)) y += boxHeight(c);
  }
  return y;
}
/** The boxes whose scrollTop changed: a browser fires their scroll event before it draws again (settle() does). */
const scrolled = new Set<FakeNode>();
/** The boxes scrolled down: settle() looks whether what is in them shrank under their scrollTop. */
const boxes = new Set<FakeNode>();
/** The window's timers and animation frames: settle() runs them, as time goes by. */
let timers: { id: number; f: () => void }[] = [];
let timerIds = 0;
const later = (f: () => void) => { timers.push({ id: ++timerIds, f }); return timerIds; };
const cancel = (id: number) => { timers = timers.filter((t) => t.id !== id); };
/** A ResizeObserver: settle() tells it of each node it watches whose size changed since it last told, the first time
 *  too, as a browser does after a layout. */
const observers = new Set<FakeResizeObserver>();
class FakeResizeObserver {
  told = new Map<FakeNode, number>();
  constructor(private f: (entries: unknown[], o: FakeResizeObserver) => void) { observers.add(this); }
  observe(n: FakeNode) { if (!this.told.has(n)) this.told.set(n, -1); }
  unobserve(n: FakeNode) { this.told.delete(n); }
  disconnect() { this.told.clear(); observers.delete(this); }
  tell(): boolean {
    const entries = [...this.told].filter(([n, h]) => n.offsetHeight !== h).map(([n]) => {
      const blockSize = n.offsetHeight, inlineSize = n.offsetWidth;
      this.told.set(n, blockSize);
      return { target: n, borderBoxSize: [{ blockSize, inlineSize }], contentRect: { top: 0, left: 0, width: inlineSize, height: blockSize } };
    });
    if (entries.length) this.f(entries, this);
    return entries.length > 0;
  }
}

class FakeNode {
  /** The document's: what has the focus. */
  activeElement: FakeNode | null = null;
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  nodeValue: string | null = null;
  /** A height set by hand (clientHeight = …); else the layout's. */
  ownHeight: number | undefined = undefined;
  private top = 0;
  constructor(public nodeType: number, public nodeName: string, public ownerDocument: FakeNode | null, public namespaceURI = HTML) {}
  get isConnected() { for (let x: FakeNode | null = this; x; x = x.parentNode) if (x === doc) return true; return false; }
  get clientHeight() { return boxHeight(this); }
  set clientHeight(h: number) { this.ownHeight = h; }
  get offsetHeight() { return this.isConnected ? boxHeight(this) : 0; }
  get offsetWidth() { return this.isConnected ? WIDTH : 0; }
  get scrollHeight() { return Math.max(boxHeight(this), contentHeight(this)); }
  /** As in a browser: from 0 to scrollHeight - clientHeight, also when what is in the box shrinks; a change fires the
   *  box's scroll event (at settle()). */
  get scrollTop() {
    if (this.top > 0) this.scrollTop = this.top;
    return this.top;
  }
  set scrollTop(y: number) {
    const to = Math.max(0, Math.min(y, this.scrollHeight - this.clientHeight));
    if (to !== this.top) { this.top = to; scrolled.add(this); }
    if (to > 0) boxes.add(this);
  }
  scrollTo(o: { top?: number }) { if (o.top !== undefined) this.scrollTop = o.top; }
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
  /** As Element.closest, for a list of tag names, .classes and [attributes] (a :not(…) is left out): HT-60's keys ask
   *  whether they were pressed in a text box. */
  closest(sel: string): FakeNode | null {
    const one = (n: FakeNode, part: string) => {
      const m = part.trim().replace(/:not\([^)]*\)/g, "");
      if (m.startsWith(".")) return cls(n).includes(m.slice(1));
      const attr = /^\[([\w-]+)\]$/.exec(m);
      return attr ? n.hasAttribute(attr[1]) : n.nodeName === m.toUpperCase();
    };
    for (let x: FakeNode | null = this; x && x.nodeType === 1; x = x.parentNode) if (sel.split(",").some((part) => one(x!, part))) return x;
    return null;
  }
  scrollIntoView() {}
  /** HT-82 QA: as Element.querySelector, for `[attribute="value"]` and `.class[attribute="value"]`: the chat finds a group's
   *  row by its index and a block by its place among what waits. */
  querySelector(sel: string): FakeNode | null {
    const m = /^(?:\.([\w-]+))?\[([\w-]+)="([^"]*)"\]$/.exec(sel);
    if (!m) throw new Error(`the stand-in DOM can't select ${sel}`);
    return this.all().slice(1).find((n) => n.nodeType === 1 && (!m[1] || cls(n).includes(m[1])) && n.getAttribute(m[2]!) === m[3]) ?? null;
  }
  /** As Element.querySelectorAll, for one .class: a phone's chat asks for its message groups (HT-157). */
  querySelectorAll(sel: string): FakeNode[] {
    const m = /^\.([\w-]+)$/.exec(sel);
    if (!m) throw new Error(`the stand-in DOM can't select all ${sel}`);
    return this.all().slice(1).filter((n) => n.nodeType === 1 && cls(n).includes(m[1]!));
  }
  focus() { doc.activeElement = this; }
  blur() {}
  getBoundingClientRect() {
    const top = docTop(this), height = this.offsetHeight;
    return { top, left: 0, right: WIDTH, bottom: top + height, width: WIDTH, height, x: 0, y: top };
  }
  /** This node and every node under it, in document order. */
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
// GA-190: the virtualizer reaches the window through the scroll box (ownerDocument.defaultView): its timers, animation
// frames and ResizeObserver.
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1, addEventListener() {}, removeEventListener() {},
  setTimeout: later, clearTimeout: cancel, requestAnimationFrame: later, cancelAnimationFrame: cancel, ResizeObserver: FakeResizeObserver };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** An event at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up; a scroll
 *  event doesn't bubble). `more`: what else the event says (HT-60: a wheel's deltaY, a key). */
function fire(target: FakeNode, type: string, more: Record<string, unknown> = {}) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const bubbles = type !== "scroll";
  const e = { type, target, bubbles, button: 0, defaultPrevented: false, timeStamp: 0,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; }, ...more };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of bubbles ? path : [target]) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
}
/** Lets the page settle, as a browser does after a change: the scroll events of the boxes that scrolled, what the
 *  ResizeObservers see, and when nothing else happens, the timers (the virtualizer's "scrolling" ends 150ms after the
 *  last scroll event). */
async function settle() {
  for (let round = 0; round < 200; round++) {
    let busy = false;
    await act(async () => {
      for (const n of boxes) if (!n.isConnected || n.scrollTop === 0) boxes.delete(n);
      for (const n of [...scrolled]) { scrolled.delete(n); busy = true; fire(n, "scroll"); }
      for (const o of [...observers]) if (o.tell()) busy = true;
      if (!busy) { const due = timers; timers = []; for (const t of due) { busy = true; t.f(); } }
    });
    if (!busy) return;
  }
  throw new Error("the page doesn't settle");
}
/** You scroll the box to `y` (the browser clamps it), and the page settles. */
async function scrollTo(box: FakeNode, y: number) {
  await act(async () => { box.scrollTop = y; if (scrolled.delete(box)) fire(box, "scroll"); });
  await settle();
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");
const byClass = (root: FakeNode, c: string) => root.all().filter((n) => n.nodeType === 1 && cls(n).includes(c));
const buttonsNamed = (root: FakeNode, text: string) => root.all().filter((n) => n.nodeName === "BUTTON" && n.textContent.trim() === text);
const click = async (n: FakeNode) => { await act(async () => { fire(n, "click"); }); await settle(); };

// ---- what each part reads ----
const h = vi.hoisted(() => ({
  /** Each parse of Markdown, by its text. */
  parses: new Map<string, number>(),
  chat: null as unknown as Record<string, unknown>,
  listeners: new Set<() => void>(),
  /** What the fake api answers, by function name; a function without an answer never settles. */
  api: {} as Record<string, (...a: unknown[]) => unknown>,
  calls: [] as [string, unknown[]][],
  live: [] as LiveRun[],
  runs: [] as Run[],
  /** GA-420: the real useChat runs (else the store `chat`). */
  real: false,
  /** HT-60 QA: the text boxes' props, by their label ("Message the Chief", "Message HT Coordinator"). */
  editors: new Map<string, Record<string, unknown>>(),
  /** HT-82 QA: what a read answers, by its fetch's source and deps; undefined: `runs`. */
  reads: null as null | ((fetch: string, deps: unknown[]) => unknown),
  /** The phone's layout (Waiting for you at the end of the chat) instead of a computer's (in its corner). */
  phone: false,
}));

vi.mock("react-markdown", async (orig) => {
  const real = await orig<typeof import("react-markdown")>();
  const Markdown = (props: Parameters<typeof real.default>[0]) => {
    const t = String(props.children);
    h.parses.set(t, (h.parses.get(t) ?? 0) + 1);
    return real.default(props);
  };
  return { ...real, default: Markdown };
});
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { h.calls.push([k, a]); return h.api[k] ? h.api[k](...a) : new Promise(() => {}); };
  }
  return out;
});
// GA-420 QA: with `h.real` (set before a mount, not changed while mounted) the chat runs the real useChat against the fake
// api, as the window does.
vi.mock("./chat/useChat", async (orig) => {
  const actual = await orig<typeof import("./chat/useChat")>();
  const R = await import("react");
  const subscribe = (f: () => void) => { h.listeners.add(f); return () => { h.listeners.delete(f); }; };
  return { useChat: (id: string | null) => (h.real ? actual.useChat(id) : R.useSyncExternalStore(subscribe, () => h.chat)), useChatLive: () => [] };
});
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (...a: unknown[]) => { h.calls.push(["openUrl", a]); return Promise.resolve(); } }));
vi.mock("./MarkdownEditor", () => ({ MarkdownEditor: (p: Record<string, unknown>) => { h.editors.set(String(p.ariaLabel), p); return null; } }));
vi.mock("../lib/useDropZone", () => ({ useDropZone: () => false }));
vi.mock("./phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => h.phone, useVisualViewport: () => {} }));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => h.live }));
// onWrites: GA-298's chat project (components/chat/useChatProject.ts) listens for written projects
vi.mock("../lib/useData", () => ({ useData: (fetch: () => unknown, deps: unknown[] = []) => ({ data: h.reads?.(String(fetch), deps) ?? h.runs, error: null,
  reload: () => {}, setData: () => {} }), onWrites: () => () => {} }));

const { createRoot } = await import("react-dom/client");
const { ChatThread } = await import("./chat/ChatThread");
const { CoordinatorChatBody } = await import("./chat/CoordinatorChat");
const { RunPanel } = await import("./RunPanel");
const { RunHistory } = await import("./RunHistory");
const { showMessageAgain } = await import("../lib/palette");

let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
async function mount(el: ReactNode) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(el); });
  await act(async () => { await new Promise((r) => setTimeout(r, 0)); });
  await settle();
}
/** The chat as useChat now gives it. */
async function chat(over: Record<string, unknown>) {
  await act(async () => { h.chat = { ...h.chat, ...over }; h.listeners.forEach((f) => f()); });
  await settle();
}
const parsed = (t: string) => h.parses.get(t) ?? 0;

beforeEach(() => {
  h.phone = false;
  h.parses.clear();
  h.calls.length = 0;
  for (const k of Object.keys(h.api)) delete h.api[k];
  h.chat = { messages: [], draft: "", tool: null, working: false, queue: [], pending: [], error: null, setWorking: () => {}, reload: () => {} };
  layout.fixed = () => undefined;
  h.real = false;
  h.runs = [];
  h.editors.clear();
  h.reads = null;
});
afterEach(async () => {
  if (root) await act(async () => { root!.unmount(); });
  root = null;
  container?.parentNode?.removeChild(container);
  doc.activeElement = body;
  scrolled.clear();
  boxes.clear();
  timers = [];
  observers.clear();
  vi.useRealTimers();
});

// ---- a chat of 1,000 messages ----
const T0 = 1_760_000_000_000;
const MIN = 60_000;
const lead = { actorId: "lead", name: "Team Lead", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false,
  allowedTools: [], chatEnabled: true } as Member;
const message = (i: number, role: string, body: string, more: Partial<ChatMessage> = {}): ChatMessage => ({
  id: `m${i}`, threadId: "c1", role, authorId: role === "user" ? "you" : "lead", authorName: role === "user" ? "You" : "Team Lead", bodyMd: body,
  runId: role === "user" ? null : `r${Math.floor(i / 2)}`, toolName: null, tool: null, createdAt: T0 + i * 10 * MIN, ...more,
});
const answerText = (i: number) => `Answer ${i}: **done**, see [the board](https://example.com/${i}) and \`task ${i}\`.`;
/** `n` messages: yours and the Team Lead's answers in turn, each a group of its own; your question last. */
const conversation = (n: number) => Array.from({ length: n }, (_, i) => i % 2 === 0 ? message(i, "agent", answerText(i)) : message(i, "user", `Question ${i}`));
/** A draft of `n` paragraphs, each a line tall. */
const lines = (n: number) => Array.from({ length: n }, (_, i) => `Paragraph ${i} of the answer being written.`).join("\n\n");
/** How tall group `i` draws: 60 to 200px. Its estimate before it is measured is about 100px (a header, and a line per 90
 *  characters), so most are off. */
const groupHeight = (i: number) => 60 + ((i * 53) % 141);
/** The heights of groups `from` to `to` (not included). */
const sum = (from: number, to: number) => Array.from({ length: Math.max(0, to - from) }, (_, k) => groupHeight(from + k)).reduce((a, b) => a + b, 0);
/** Gives the chat's first `upTo` groups their height (later ones draw what is in them). */
const measured = (upTo = Infinity) => {
  layout.fixed = (n) => {
    if (!cls(n).includes("chat-row")) return undefined;
    const i = Number(n.getAttribute("data-index"));
    return i < upTo ? groupHeight(i) : undefined;
  };
};
const PAD = 24;
const rows = () => byClass(container, "chat-row");
const indexOf = (r: FakeNode) => Number(r.getAttribute("data-index"));
const scroller = () => byClass(container, "chat-scroll")[0];
const end = (s: FakeNode) => s.scrollHeight - s.clientHeight;
const rect = (n: FakeNode) => n.getBoundingClientRect();
const view = (s: FakeNode) => ({ top: rect(s).top, bottom: rect(s).top + s.clientHeight });
/** The groups in the page that show in the view, if only in part. */
const inView = (s: FakeNode) => rows().filter((r) => rect(r).bottom > view(s).top && rect(r).top < view(s).bottom);
/** The group at the top of the view. */
const rowAtTop = (s: FakeNode) => rows().find((r) => rect(r).bottom > view(s).top)!;
const totalParses = () => [...h.parses.values()].reduce((a, b) => a + b, 0);

describe("a chat of 1,000 messages (GA-190)", () => {
  it("A chat of 1,000 messages puts only the messages in sight, plus a margin, in the page", async () => {
    measured();
    const messages = conversation(1000);
    h.chat = { ...h.chat, messages };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    // It opens at its end: the last group is in the page, at the bottom of the view.
    expect(s.scrollTop).toBe(end(s));
    const page = rows();
    expect(indexOf(page.at(-1)!)).toBe(999);
    expect(page.at(-1)!.textContent).toContain("Question 999");
    expect(rect(page.at(-1)!).bottom).toBe(view(s).bottom - PAD);
    // In the page: the groups in sight and the 6 before them, one after the other; 800px of groups of 60px or more, and
    // the margin, at most 27 of the 1,000.
    expect(page.map(indexOf)).toEqual(Array.from({ length: page.length }, (_, k) => 1000 - page.length + k));
    const seen = inView(s);
    expect(seen.length).toBeGreaterThan(3);
    expect(page.length - seen.length).toBe(6);
    expect(page.length).toBeLessThanOrEqual(Math.ceil(800 / 60) + 1 + 2 * 6);
    // The view is filled, from its top.
    expect(rect(seen[0]).top).toBeLessThanOrEqual(view(s).top);
    // The groups out of the page are space of their (estimated) height: the column is far taller than the page's groups.
    expect(s.scrollHeight).toBeGreaterThan(50_000);
    // Only the answers in the page have been parsed, each once.
    const shown = new Set(page.map(indexOf));
    expect(Array.from({ length: 500 }, (_, k) => parsed(answerText(2 * k)))).toEqual(Array.from({ length: 500 }, (_, k) => (shown.has(2 * k) ? 1 : 0)));
    expect(totalParses()).toBe(page.filter((r) => indexOf(r) % 2 === 0).length);
  });

  it("scrolling shows each message at its right height, without jumps", async () => {
    measured();
    const N = 60;
    h.chat = { ...h.chat, messages: conversation(N) };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    // Each group in the page is as tall as it draws, right under the one before it, and those in the page cover the view.
    const placed = () => {
      const page = rows();
      page.forEach((r, k) => {
        expect(rect(r).height).toBe(groupHeight(indexOf(r)));
        if (k > 0) expect(rect(r).top).toBe(rect(page[k - 1]).bottom);
      });
      expect(indexOf(page[0]) === 0 || rect(page[0]).top <= view(s).top).toBe(true);
      expect(indexOf(page.at(-1)!) === N - 1 || rect(page.at(-1)!).bottom >= view(s).bottom).toBe(true);
    };
    placed();

    // You scroll up 200px at a time, to the top. The groups that come in the page are measured (their estimate was off),
    // and the scroll makes up for the difference above the view: what you saw moves down by the 200px you scrolled, no
    // more and no less.
    let steps = 0, madeUp = 0;
    for (; s.scrollTop > 0 && steps < 100; steps++) {
      const seen = rowAtTop(s);
      const y = rect(seen).top;
      const to = Math.max(0, s.scrollTop - 200);
      const by = s.scrollTop - to;
      await scrollTo(s, to);
      if (s.scrollTop !== to) madeUp++;
      expect(seen.isConnected).toBe(true);
      expect(rect(seen).top).toBe(y + by);
      placed();
    }
    expect(steps).toBeGreaterThan(10);
    // (the scroll did make up for groups measured above the view, on most steps)
    expect(madeUp).toBeGreaterThan(steps / 2);
    expect(s.scrollTop).toBe(0);
    // Every group has been in the page now, so the chat is as tall as its groups (and the column's padding).
    expect(s.scrollHeight).toBe(2 * PAD + sum(0, N));

    // In the middle: the space above the groups in the page is the height of the groups above them, the space under them
    // that of the groups under them, and each group is where the groups before it end.
    await scrollTo(s, 2_000);
    expect(s.scrollTop).toBe(2_000);
    placed();
    const page = rows();
    const first = indexOf(page[0]), last = indexOf(page.at(-1)!);
    expect(first).toBeGreaterThan(0);
    expect(last).toBeLessThan(N - 1);
    const space = page[0].parentNode!.childNodes.filter((n) => !cls(n).includes("chat-row")).map((n) => parseFloat(String(n.style.height)));
    expect(space).toEqual([sum(0, first), sum(last + 1, N)]);
    for (const r of page) expect(rect(r).top).toBe(view(s).top - 2_000 + PAD + sum(0, indexOf(r)));
    // The group at the top of the view is the one whose place takes in scrollTop, with 6 groups before it in the page.
    const top = indexOf(rowAtTop(s));
    expect(PAD + sum(0, top)).toBeLessThanOrEqual(2_000);
    expect(PAD + sum(0, top + 1)).toBeGreaterThan(2_000);
    expect(top - first).toBe(6);
  });

  it("The chat follows the answer at the bottom and keeps its place when you scrolled up", async () => {
    // the 1,000 groups have their heights; the answer's new groups draw what is in them, so they grow as it is written
    measured(1000);
    const messages = conversation(1000);
    h.chat = { ...h.chat, messages, working: true };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    expect(s.scrollTop).toBe(end(s));

    // At the bottom it follows the answer as it grows...
    await chat({ draft: lines(2) });
    const tall = s.scrollHeight;
    expect(s.scrollTop).toBe(end(s));
    await chat({ draft: lines(6) });
    expect(s.scrollHeight).toBe(tall + 4 * LINE);
    expect(s.scrollTop).toBe(end(s));
    // ...and a new message: the answer's first block, in a group at the end of the list, the draft under it.
    const block = message(1000, "agent", "The first block of this answer.", { runId: "r500" });
    await chat({ messages: [...messages, block], draft: lines(1) });
    expect(s.scrollTop).toBe(end(s));
    const newest = rows().at(-1)!;
    expect(indexOf(newest)).toBe(1000);
    expect(newest.textContent).toContain("The first block of this answer.");
    expect(byClass(newest, "draft")).toHaveLength(1);
    expect(rect(newest).bottom).toBeLessThanOrEqual(view(s).bottom);
    // The draft grows in that group, which is measured again: still at the bottom.
    await chat({ draft: lines(7) });
    expect(s.scrollTop).toBe(end(s));
    expect(rect(byClass(newest, "draft")[0]).bottom).toBeLessThanOrEqual(view(s).bottom);

    // You scroll far up to read: the chat keeps its place, and the group you read stays where it is, while the answer
    // grows, a tool runs, a message comes in and the answer ends.
    await scrollTo(s, 30_000);
    const at = s.scrollTop;
    const reading = rowAtTop(s);
    const y = rect(reading).top;
    await chat({ draft: lines(12) });
    await chat({ tool: "mcp__gizai__create_task" });
    const second = message(1001, "agent", "The second block.", { runId: "r500" });
    await chat({ messages: [...messages, block, second], draft: "", tool: null });
    await chat({ working: false });
    expect(s.scrollTop).toBe(at);
    expect(reading.isConnected).toBe(true);
    expect(rect(reading).top).toBe(y);

    // Back at the bottom, it follows again.
    await scrollTo(s, end(s));
    await chat({ working: true, draft: lines(3) });
    expect(s.scrollTop).toBe(end(s));
    expect(rect(byClass(container, "draft")[0]).bottom).toBeLessThanOrEqual(view(s).bottom);
  });
});

// HT-39 QA (fix round): the Chief's answer has a row with Copy and the time under it, so a group draws taller than the
// virtualizer's estimate once it is measured. At the chat's end the chat stays there while its groups are measured; a
// scroll that comes with a change in the chat's height isn't yours and doesn't let go of the end; one you make yourself does.
// ChatThread watches its column with the global ResizeObserver, as a browser has it; the stand-in has one on `window`
// only, so these tests put it there too (and take it away after, so the other tests run as before).
describe("the chat at its end while its groups are measured (HT-39)", () => {
  beforeEach(() => { (globalThis as { ResizeObserver?: unknown }).ResizeObserver = FakeResizeObserver; });
  afterEach(() => { delete (globalThis as { ResizeObserver?: unknown }).ResizeObserver; });
  /** Every group draws `px` tall, the newest `last` (if given). */
  const tall = (px: number, last?: number) => {
    layout.fixed = (n) => (!cls(n).includes("chat-row") ? undefined : last !== undefined && indexOf(n) === 199 ? last : px);
  };

  it("opens at its very end when its groups draw four times their estimate, stays there as the newest is measured taller, and follows the answer", async () => {
    tall(400);
    h.chat = { ...h.chat, messages: conversation(200), working: true };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    expect(end(s)).toBeGreaterThan(10_000);
    expect(s.scrollTop).toBe(end(s));
    expect(indexOf(rows().at(-1)!)).toBe(199);
    expect(rect(rows().at(-1)!).bottom).toBeLessThanOrEqual(view(s).bottom);
    // The newest group draws 300px taller after it showed (what is in it loads): no message changed and the box didn't
    // scroll, and the chat still keeps to its end.
    const before = s.scrollHeight;
    await act(async () => { tall(400, 700); });
    await settle();
    expect(s.scrollHeight).toBe(before + 300);
    expect(s.scrollTop).toBe(end(s));
    expect(rect(rows().at(-1)!).bottom).toBeLessThanOrEqual(view(s).bottom);
    await chat({ draft: lines(3) });
    expect(s.scrollTop).toBe(end(s));
    await chat({ draft: lines(9) });
    expect(s.scrollTop).toBe(end(s));
  });

  it("a scroll that comes with a group measured taller keeps it at the end; your own scroll up lets go, and then it stays put", async () => {
    tall(120);
    h.chat = { ...h.chat, messages: conversation(200), working: true };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    expect(s.scrollTop).toBe(end(s));

    // The newest group is measured 300px taller (its row of Copy and the time comes), and the box's scroll event comes
    // before the ResizeObservers tell: the chat is 300px taller than at the last scroll, so the scroll isn't yours.
    const before = s.scrollHeight;
    await act(async () => { tall(120, 420); fire(s, "scroll"); });
    await settle();
    expect(s.scrollHeight).toBe(before + 300);
    expect(s.scrollTop).toBe(end(s));
    // still at the end: it follows the answer
    await chat({ draft: lines(4) });
    expect(s.scrollTop).toBe(end(s));

    // You scroll up 300px yourself (the chat's height unchanged): it lets go of the end, and the answer growing or a group
    // measured taller doesn't pull it back.
    await scrollTo(s, end(s) - 300);
    const at = s.scrollTop;
    const reading = rowAtTop(s);
    const y = rect(reading).top;
    await chat({ draft: lines(10) });
    await act(async () => { tall(120, 620); fire(s, "scroll"); });
    await settle();
    expect(s.scrollTop).toBe(at);
    expect(rect(reading).top).toBe(y);

    // Back at the end, it follows again.
    await scrollTo(s, end(s));
    await chat({ draft: lines(12) });
    expect(s.scrollTop).toBe(end(s));
  });
});

// ---- a run's log of 1,000 lines ----
const team = { id: "team", name: "Software", members: [], states: [], labels: [] } as unknown as Team;
const task = { id: "t1", identifier: "GA-1", title: "A card", stateId: "doing", assigneeId: null, hold: null } as unknown as Task;
const eventText = (i: number) => `Step ${i}: read **src/a${i}.ts** and [its docs](https://example.com/${i}).`;
const stepLine = (i: number) => `Step ${i}: read src/a${i}.ts and its docs.`;
const textEvent = (i: number): SeqEvent => ({ seq: i, event: { kind: "text", text: eventText(i) } });
const thousand = () => Array.from({ length: 1000 }, (_, i) => textEvent(i + 1));
const run = { id: "run1", agentId: "be", agentName: "Backend Agent", taskId: "t1", roleKey: "backend", trigger: "manual", status: "running",
  createdAt: T0, startedAt: T0, costUsdMicros: 0, inputTokens: 0, outputTokens: 0, logPath: "" } as Run;
const logLines = (log: FakeNode) => log.childNodes.filter((n) => n.hasAttribute("data-index"));
/** The most lines in the page: 320px of lines of 20px, and 20 lines before and after them. */
const MOST = 320 / LINE + 1 + 2 * 20;

describe("a run's live and past logs draw only what is in sight (GA-190)", () => {
  it("the live log of a run with 1,000 lines on the card page holds the lines in sight, and shows a new line at its end", async () => {
    let send: (m: { runId: string; seq: number; event: SeqEvent["event"] }) => void = () => {};
    h.api.onRunEvent = (f) => { send = f as typeof send; return Promise.resolve(() => {}); };
    h.api.runEvents = () => Promise.resolve(thousand());
    h.live = [{ runId: "run1", taskId: "t1", agentId: "be" }];
    h.runs = [run];
    await mount(<RunPanel task={task} team={team} />);
    // The live log keeps the 500 newest events (mergeEvents); of those, only the lines in sight and a margin are in the page.
    const log = byClass(container, "run-stream")[0];
    expect(log.clientHeight).toBe(320);
    expect(log.scrollTop).toBe(log.scrollHeight - log.clientHeight);
    const page = logLines(log);
    expect(page.length).toBeGreaterThan(320 / LINE);
    expect(page.length).toBeLessThanOrEqual(MOST);
    expect(page.at(-1)!.textContent).toBe(stepLine(1000));
    expect(totalParses()).toBe(page.length);

    // A new line: it is in the page, at the end of the view; still only the lines in sight.
    await act(async () => { send({ runId: "run1", ...textEvent(1001) }); });
    await settle();
    expect(logLines(log).at(-1)!.textContent).toBe(stepLine(1001));
    expect(log.scrollTop).toBe(log.scrollHeight - log.clientHeight);
    expect(logLines(log).length).toBeLessThanOrEqual(MOST);
  });

  it("Run history's Show the whole output of a run with 1,000 lines holds the lines in sight, at its end and at its start", async () => {
    h.api.runEvents = () => Promise.resolve(thousand());
    await mount(<RunHistory runs={[{ ...run, id: "run9", status: "succeeded", outcome: "ready_for_testing", endedAt: T0 + MIN }]} />);
    await click(byClass(container, "run-open")[0]);
    await click(buttonsNamed(container, "Show the whole output (1000 steps)")[0]);
    const log = byClass(container, "run-stream")[0];
    expect(log.scrollTop).toBe(log.scrollHeight - log.clientHeight);
    expect(logLines(log).length).toBeLessThanOrEqual(MOST);
    expect(logLines(log).at(-1)!.textContent).toBe(stepLine(1000));

    // Scrolled to its start: the first lines, still only those in sight.
    await scrollTo(log, 0);
    expect(log.scrollTop).toBe(0);
    expect(logLines(log)[0].textContent).toBe(stepLine(1));
    expect(logLines(log).length).toBeLessThanOrEqual(MOST);
  });
});

// ---- GA-279 QA: Open in terminal under a Chief answer that asks you to run commands ----
// The folders are asked once for all the messages and kept while Hersir runs, so the test that holds them back runs first.
const DOQ_FOLDER = { id: "/home/you/Herd/doq-studio", path: "~/Herd/doq-studio", name: "doq-studio", kind: "project", projectId: "p1", taskId: null,
  readOnly: false, readOnlyWhy: null };
/** The card's Why, as the Chief wrote it. */
const RUN_THESE = "Before you test, in `~/Herd/doq-studio`:\n\n1. Run `php artisan migrate`.\n2. Run `npm run build`.";
/** `n` messages: the Chief's answers that ask you to run commands, and your questions, in turn. */
const asksToRun = (n: number) => Array.from({ length: n }, (_, i) => i % 2 === 0 ? message(i, "agent", RUN_THESE) : message(i, "user", `Question ${i}`));
const opensIn = (n: FakeNode) => buttonsNamed(n, "Open in terminal~/Herd/doq-studio");

describe("Open in terminal under a Chief answer that asks you to run commands (GA-279)", () => {
  it("keeps each row's room while the folders load, so the chat you read doesn't move when the buttons come", async () => {
    let give: (f: unknown[]) => void = () => {};
    h.api.editorFolders = () => new Promise((ok) => { give = ok as (f: unknown[]) => void; });
    h.chat = { ...h.chat, messages: asksToRun(200) };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await scrollTo(s, Math.round(s.scrollHeight / 2));
    const at = s.scrollTop;
    const reading = rowAtTop(s);
    const y = rect(reading).top;
    // an answer in sight, with its row: as tall once its button comes
    const answer = inView(s).find((r) => byClass(r, "msg-term").length > 0)!;
    const tall = rect(answer).height;
    const rooms = byClass(container, "msg-term-wait");
    expect(rooms.length, "a hidden button's room under each answer in the page").toBeGreaterThan(0);
    expect(rooms.every((r) => r.getAttribute("aria-hidden") === "true")).toBe(true);
    expect(opensIn(container)).toHaveLength(0);
    expect(h.calls.filter(([k]) => k === "editorFolders"), "asked once for all the answers").toHaveLength(1);

    await act(async () => { give([DOQ_FOLDER]); });
    await settle();
    expect(byClass(container, "msg-term-wait")).toHaveLength(0);
    expect(opensIn(container).length).toBe(byClass(container, "msg-term").length);
    expect(s.scrollTop).toBe(at);
    expect(reading.isConnected).toBe(true);
    expect(rect(reading).top).toBe(y);
    expect(answer.isConnected).toBe(true);
    expect(rect(answer).height, "the answer's group is as tall as before").toBe(tall);
  });

  it("the answer being written has none; once saved, it shows right under the message, and the chat follows at the bottom", async () => {
    h.api.editorFolders = () => Promise.resolve([DOQ_FOLDER]);
    measured(1000);
    const messages = conversation(1000);
    h.chat = { ...h.chat, messages, working: true };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await chat({ draft: RUN_THESE });
    expect(byClass(container, "draft")).toHaveLength(1);
    expect(byClass(container, "msg-term"), "no row under the answer being written").toHaveLength(0);
    expect(opensIn(container)).toHaveLength(0);
    expect(s.scrollTop).toBe(end(s));

    const saved = message(1000, "agent", RUN_THESE, { runId: "r500" });
    await chat({ messages: [...messages, saved], draft: "", tool: null });
    await chat({ working: false });
    const newest = rows().at(-1)!;
    expect(indexOf(newest)).toBe(1000);
    const text = byClass(newest, "chat-msg")[0];
    const row = byClass(newest, "msg-term")[0];
    expect(row, "the row under the saved message").toBeDefined();
    expect(text.nextSibling, "right under the message").toBe(row);
    expect(opensIn(newest)).toHaveLength(1);
    expect(s.scrollTop).toBe(end(s));
    expect(rect(row).bottom).toBeLessThanOrEqual(view(s).bottom);
    // the messages above, without a command, have none
    expect(byClass(container, "msg-term")).toHaveLength(1);
  });

  it("scrolled up, an answer saved below keeps the place you read", async () => {
    h.api.editorFolders = () => Promise.resolve([DOQ_FOLDER]);
    measured(1000);
    const messages = conversation(1000);
    h.chat = { ...h.chat, messages, working: true, draft: RUN_THESE };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await scrollTo(s, 30_000);
    const at = s.scrollTop;
    const reading = rowAtTop(s);
    const y = rect(reading).top;
    await chat({ messages: [...messages, message(1000, "agent", RUN_THESE, { runId: "r500" })], draft: "", tool: null });
    await chat({ working: false });
    expect(s.scrollTop).toBe(at);
    expect(reading.isConnected).toBe(true);
    expect(rect(reading).top).toBe(y);
  });
});

// ---- GA-420 QA: a long chat opens with its newest 100, and only what changed is asked again ----
// The real useChat (h.real) against a fake Hersir that answers chat_messages_page as gizai-core's messages_page does: the
// newest `limit` (100), the `limit` before a message, or those after one with hasLater; the chat's linked cards and holds
// without `before`. It counts what each page held. Each group is as tall as its message's number says, wherever it is in
// the list, so a group keeps its height when earlier ones go above it.
const pages = await import("../lib/chatPages");
const hosts = await import("../lib/hosts");
const { chatCardsNow } = await import("../lib/chatSide");

const srv = {
  chats: new Map<string, ChatMessage[]>(),
  linked: new Map<string, string[]>(),
  /** While true, a page waits until release(). */
  hold: false,
  waiting: [] as (() => void)[],
  /** How many messages each page held, in the order asked. */
  answered: [] as number[],
  changed: null as null | (() => void),
  event: null as null | ((e: unknown) => void),
};
type At = { limit?: number; before?: string; after?: string };
function serve(id: string, at: At) {
  const all = srv.chats.get(id) ?? [];
  const n = Math.min(500, Math.max(1, at.limit ?? 100));
  const place = (m: string) => { const i = all.findIndex((x) => x.id === m); if (i < 0) throw new Error(`not found: message ${m}`); return i; };
  let messages: ChatMessage[], hasEarlier: boolean, hasLater = false;
  if (at.before) { const i = place(at.before); messages = all.slice(Math.max(0, i - n), i); hasEarlier = i - n > 0; hasLater = true; }
  else if (at.after) { const i = place(at.after); messages = all.slice(i + 1, i + 1 + n); hasEarlier = true; hasLater = all.length > i + 1 + n; }
  else { messages = all.slice(-n); hasEarlier = all.length > n; }
  srv.answered.push(messages.length);
  return { messages, hasEarlier, hasLater, linkedCards: at.before ? [] : srv.linked.get(id) ?? [], held: [] };
}
/** How much of a row is the line with its day (HT-9). */
const dayOf = (r: FakeNode) => byClass(r, "chat-day").reduce((n, d) => n + boxHeight(d), 0);
/** What a row says under the line with its day, and where that is: what you read, which stays in place when the line goes. */
const said = (r: FakeNode) => byClass(r, "chat-group")[0]!.textContent;
const saidAt = (r: FakeNode) => rect(byClass(r, "chat-group")[0]!).top;
/** The number of the message a row shows (its first message), from the message text (the row also says when). */
// your message's bubble, not its row: the time under it (T3 Code's row) would run on from its last digits
const numberIn = (n: FakeNode) => { const m = /(?:Answer|Question) (\d+)\b/.exec((byClass(n, "bubble")[0] ?? byClass(n, "chat-msg")[0] ?? n).textContent); return m ? Number(m[1]) : null; };
function realChat() {
  h.real = true;
  pages.forgetKept();
  srv.chats.clear(); srv.linked.clear();
  srv.hold = false; srv.waiting = []; srv.answered = []; srv.changed = null; srv.event = null;
  h.api.chatMessagesPage = (id, at) => {
    const p = serve(id as string, (at ?? {}) as At);
    return srv.hold ? new Promise((ok) => { srv.waiting.push(() => ok(p)); }) : Promise.resolve(p);
  };
  h.api.chatQueue = () => Promise.resolve([]);
  h.api.chatLive = () => Promise.resolve([]);
  h.api.pendingActions = () => Promise.resolve([]);
  h.api.onChatEvent = (f) => { srv.event = f as (e: unknown) => void; return Promise.resolve(() => {}); };
  // every listener hears it, as the app's event: since HT-48 the chat also reads its Coordinators again on it (useCoordinators)
  const heard = new Set<() => void>();
  srv.changed = () => { for (const g of [...heard]) g(); };
  h.api.onChatChanged = (f) => { heard.add(f as () => void); return Promise.resolve(() => { heard.delete(f as () => void); }); };
  h.api.onRowsChanged = () => Promise.resolve(() => {});
  h.api.hostSelect = () => Promise.resolve(null);
  layout.fixed = (n) => {
    if (!cls(n).includes("chat-row")) return undefined;
    const k = numberIn(n);
    return k === null ? undefined : groupHeight(k) + dayOf(n);
  };
}
/** The pages asked for: [chat, {before | after}]. */
const asked = () => h.calls.filter(([k]) => k === "chatMessagesPage").map(([, a]) => a);
async function release() {
  await act(async () => { const w = srv.waiting; srv.waiting = []; w.forEach((f) => f()); });
  await settle();
}
async function open(id: string) {
  await act(async () => { root!.render(<ChatThread threadId={id} agent={lead} />); });
  await settle();
}
/** Chat `id`'s `n` messages, each saying which chat it is in. */
const chatOf = (id: string, n: number) => conversation(n).map((m) => ({ ...m, id: `${id}-${m.id}`, threadId: id, bodyMd: `${m.bodyMd} (${id})` }));
const showsChat = (id: string) => rows().some((r) => r.textContent.includes(`(${id})`));
const earlierButton = () => buttonsNamed(container, "Show earlier messages");

describe("a long chat in pages (GA-420)", () => {
  afterEach(() => { hosts.resetHosts(); pages.forgetKept(); });

  it("opens a 1,000-message chat at its end with its newest 100, and Show earlier messages above them", async () => {
    realChat();
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(asked()).toEqual([["c1", {}]]);
    expect(srv.answered).toEqual([100]);
    const s = scroller();
    // at the bottom as the chat counts it (pinned: within 80px). Measured after the scroll, a 1,000-message chat opens 20px
    // short of its very end here, on main (before GA-420) too
    expect(end(s) - s.scrollTop).toBeLessThan(80);
    const last = rows().at(-1)!;
    expect(indexOf(last)).toBe(99);
    expect(numberIn(last)).toBe(999);
    expect(rows().every((r) => numberIn(r)! >= 900)).toBe(true);
    expect(earlierButton()).toHaveLength(1);
    expect(container.textContent).not.toContain("Ask Team Lead");
  });

  it("Show earlier messages adds the 100 before, and what was in sight stays where it was", async () => {
    realChat();
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await scrollTo(s, end(s) - 3000);
    const top = rowAtTop(s), k = top.textContent, i = indexOf(top), y = rect(top).top;
    expect(asked()).toHaveLength(1);
    await click(earlierButton()[0]);
    expect(asked().at(-1)).toEqual(["c1", { before: "m900" }]);
    expect(srv.answered).toEqual([100, 100]);
    const same = rows().find((r) => r.textContent === k)!;
    expect(same, `${k} still in the page`).toBeDefined();
    expect(indexOf(same)).toBe(i + 100);
    expect(rect(same).top).toBe(y);
    expect(earlierButton()).toHaveLength(1);
  });

  it("scrolled while the earlier messages are on their way, what is in sight then stays where it was", async () => {
    realChat();
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await scrollTo(s, end(s) - 3000);
    srv.hold = true;
    await click(earlierButton()[0]);
    expect(buttonsNamed(container, "Loading earlier messages…")).toHaveLength(1);
    await scrollTo(s, s.scrollTop - 700);
    const top = rowAtTop(s), k = top.textContent, y = rect(top).top;
    await release();
    const same = rows().find((r) => r.textContent === k)!;
    expect(same).toBeDefined();
    expect(rect(same).top).toBe(y);
    expect(asked()).toHaveLength(2);
  });

  // GA-420 QA, round 2: the same with rows as tall as ChatThread's estimate (102px for a one-line message), all taller and
  // all shorter (the first round's fault grew with how far off the estimate was), and twice in a row.
  const SIZES: [string, number][] = [["as tall as estimated", 102], ["taller than estimated", 150], ["shorter than estimated", 70]];
  const sized = (px: number) => { layout.fixed = (n) => (cls(n).includes("chat-row") && numberIn(n) !== null ? px + dayOf(n) : undefined); };

  it.each(SIZES)("Show earlier messages keeps what was in sight in place, rows %s, twice in a row", async (_, px) => {
    realChat();
    sized(px);
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await scrollTo(s, end(s) - 2000);
    const top = rowAtTop(s), k = top.textContent, i = indexOf(top), y = rect(top).top;
    await click(earlierButton()[0]);
    let same = rows().find((r) => r.textContent === k)!;
    expect(same, `${k} still in the page`).toBeDefined();
    expect(indexOf(same)).toBe(i + 100);
    expect(rect(same).top).toBe(y);
    await click(earlierButton()[0]);
    expect(asked().at(-1)).toEqual(["c1", { before: "m800" }]);
    same = rows().find((r) => r.textContent === k)!;
    expect(same, `${k} still in the page after the second page`).toBeDefined();
    expect(indexOf(same)).toBe(i + 200);
    expect(rect(same).top).toBe(y);
    expect(srv.answered).toEqual([100, 100, 100]);
  });

  it.each(SIZES)("scrolled while the earlier messages are on their way, what is in sight then stays, rows %s", async (_, px) => {
    realChat();
    sized(px);
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await scrollTo(s, end(s) - 3000);
    srv.hold = true;
    await click(earlierButton()[0]);
    await scrollTo(s, s.scrollTop - 500);
    await scrollTo(s, s.scrollTop + 200);
    const top = rowAtTop(s), k = top.textContent, y = rect(top).top;
    await release();
    const same = rows().find((r) => r.textContent === k)!;
    expect(same, `${k} still in the page`).toBeDefined();
    expect(rect(same).top).toBe(y);
    expect(asked()).toHaveLength(2);
  });

  it("scrolling up to the top keeps the group that was at the top where it was once the earlier messages are in", async () => {
    realChat();
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await scrollTo(s, 400);
    srv.hold = true;
    await scrollTo(s, 100);
    expect(asked().at(-1)).toEqual(["c1", { before: "m900" }]);
    const top = rowAtTop(s), k = said(top), y = saidAt(top);
    await release();
    const same = rows().find((r) => said(r) === k)!;
    expect(same, `${k} still in the page`).toBeDefined();
    expect(saidAt(same)).toBe(y);
    expect(numberIn(rows()[0]!)! < 900, "the earlier messages are drawn above it").toBe(true);
  });

  // HT-9: the first message held has the line with its day above it. When the messages before it are of that day too, the line
  // goes with them, so that group is 36px shorter than it was measured: what you read stays in place all the same.
  it.each(SIZES)("the line with the day moves up to the earlier messages of that day, and what is in sight stays, rows %s", async (_, px) => {
    realChat();
    sized(px);
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    srv.hold = true;
    await scrollTo(s, 400);
    await scrollTo(s, 60);
    const first = rows().find((r) => numberIn(r) === 900)!;
    expect(byClass(first, "chat-day"), "the first message held starts with its day").toHaveLength(1);
    const seen = inView(s).filter((r) => saidAt(r) >= view(s).top).map((r) => [said(r), saidAt(r)] as const);
    expect(seen.length).toBeGreaterThan(2);
    await release();
    const now = rows().find((r) => numberIn(r) === 900)!;
    expect(byClass(now, "chat-day"), "no line between two messages of one day").toHaveLength(0);
    for (const [k, y] of seen) {
      const same = rows().find((r) => said(r) === k);
      expect(same, `${k} still in the page`).toBeDefined();
      expect(saidAt(same!), k).toBe(y);
    }
  });

  it("a newest page that is one group (a long run): its messages in sight stay in place when earlier ones join that group", async () => {
    realChat();
    // 850 messages in turn, then a run of 150 of the Team Lead's steps a second apart: the newest 100 are one group, and
    // the 50 steps before them join it when they come (its key, its first message, changes)
    const steps = Array.from({ length: 150 }, (_, k) => message(850 + k, "agent", `Step ${850 + k} of the long run.`,
      { runId: "rLong", createdAt: T0 + 850 * 10 * MIN + k * 1000 }));
    srv.chats.set("c1", [...conversation(850), ...steps]);
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(rows()).toHaveLength(1);
    const s = scroller();
    await scrollTo(s, end(s) - 600);
    const step = (n: number) => byClass(container, "chat-msg").find((m) => m.textContent.includes(`Step ${n} of`));
    const seen = byClass(container, "chat-msg").find((m) => rect(m).bottom > view(s).top)!;
    const n = Number(/Step (\d+)/.exec(seen.textContent)![1]), y = rect(seen).top;
    await click(earlierButton()[0]);
    expect(asked().at(-1)).toEqual(["c1", { before: "m900" }]);
    expect(step(850), "the earlier steps joined the group").toBeDefined();
    expect(rect(step(n)!).top).toBe(y);
  });

  it("scrolling up to the top asks for the earlier messages, and at the chat's start the button is gone", async () => {
    realChat();
    srv.chats.set("c1", conversation(250));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    await scrollTo(s, 0);
    expect(asked()).toEqual([["c1", {}], ["c1", { before: "m150" }]]);
    expect(s.scrollTop, "what was in sight stays: the view moved down by what came above").toBeGreaterThan(0);
    const first = rows().find((r) => numberIn(r) === 150)!;
    expect(first, "the first message held before is in the page").toBeDefined();
    expect(earlierButton()).toHaveLength(1);
    await scrollTo(s, 0);
    expect(asked().at(-1)).toEqual(["c1", { before: "m50" }]);
    expect(earlierButton()).toHaveLength(0);
    await scrollTo(s, 0);
    expect(numberIn(rows()[0])).toBe(0);
    await scrollTo(s, end(s));
    await scrollTo(s, 0);
    expect(asked(), "nothing more to ask, and scrolling down never asks").toHaveLength(3);
    expect(srv.answered).toEqual([100, 100, 50]);
  });

  it("a change asks only for the messages after the oldest one that can still change; a live message shows as before", async () => {
    realChat();
    const base = conversation(996);
    const call = message(997, "tool", "", { runId: "rL", toolName: "mcp__gizai__get_task", tool: { id: "call-997", input: { id: "GA-1" } } });
    const tail = [message(996, "agent", "Answer 996: working", { runId: "rL" }), call, message(998, "agent", "Answer 998: still working", { runId: "rL" })];
    srv.chats.set("c1", [...base, ...tail]);
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(srv.answered).toEqual([100]);
    // the call's result is written into it, and the answer goes on
    srv.chats.set("c1", [...base, tail[0]!, { ...call, tool: { ...call.tool, result: "{\"ok\":true}", isError: false } }, tail[2]!,
      message(999, "agent", "Answer 999: DONE-999", { runId: "rL" })]);
    await act(async () => { srv.changed!(); });
    await settle();
    expect(asked().at(-1)).toEqual(["c1", { after: "m996" }]);
    expect(srv.answered).toEqual([100, 3]);
    expect(container.textContent).toContain("DONE-999");
    // nothing held can change any more: the next change asks after the last message
    srv.chats.get("c1")!.push(message(1000, "user", "Question 1000"));
    await act(async () => { srv.changed!(); });
    await settle();
    expect(asked().at(-1)).toEqual(["c1", { after: "m999" }]);
    expect(srv.answered).toEqual([100, 3, 1]);
    expect(rows().at(-1)!.textContent).toContain("Question 1000");
    // a message as a live event: in the chat at once, nothing asked
    await act(async () => { srv.event!({ threadId: "c1", kind: "message", message: message(1001, "agent", "Answer 1001: LIVE-1001", { runId: "r9" }) }); });
    await settle();
    expect(asked()).toHaveLength(3);
    expect(container.textContent).toContain("LIVE-1001");
    expect(scroller().scrollTop).toBe(end(scroller()));
  });

  it("going back to one of the last 5 chats shows its messages before any answer comes; a sixth drops the one opened longest ago", async () => {
    realChat();
    for (const id of ["c1", "c2", "c3", "c4", "c5", "c6"]) srv.chats.set(id, chatOf(id, 150));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    for (const id of ["c2", "c3", "c4", "c5"]) await open(id);
    expect(pages.keptChats("#0")).toEqual(["c1", "c2", "c3", "c4", "c5"]);
    srv.hold = true;
    await open("c1");
    expect(srv.waiting).toHaveLength(1);
    expect(showsChat("c1"), "c1's messages before its answer").toBe(true);
    expect(showsChat("c5")).toBe(false);
    expect(asked().at(-1), "only what changed since").toEqual(["c1", { after: "c1-m149" }]);
    srv.chats.get("c1")!.push({ ...message(150, "agent", "Answer 150: NEW-IN-C1"), id: "c1-m150", threadId: "c1" });
    await release();
    expect(pages.keptChats("#0")).toEqual(["c2", "c3", "c4", "c5", "c1"]);
    // the answer to that ask came before the message was added: the next change brings it
    srv.hold = false;
    await act(async () => { srv.changed!(); });
    await settle();
    expect(container.textContent).toContain("NEW-IN-C1");
    await open("c6");
    expect(pages.keptChats("#0")).toEqual(["c3", "c4", "c5", "c1", "c6"]);
    srv.hold = true;
    await open("c2");
    expect(asked().at(-1), "c2 no longer kept: its newest page").toEqual(["c2", {}]);
    expect(rows()).toHaveLength(0);
    expect(container.textContent, "not shown as a new chat while its page comes").not.toContain("Ask Team Lead");
    await release();
    expect(showsChat("c2")).toBe(true);
  });

  it("after the window shows another workspace, no chat shows the other workspace's messages", async () => {
    realChat();
    srv.chats.set("c1", chatOf("c1", 150));
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(showsChat("c1")).toBe(true);
    expect(pages.keptChats("#0")).toEqual(["c1"]);
    // PC's chat c1 holds other messages; the window draws every screen again on a new workspace (App's DrawerHost key)
    await act(async () => { root!.unmount(); });
    const mac: Host = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
    const pc: Host = { id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
    await act(async () => { hosts.putHosts([mac, pc]); await hosts.select("pc"); });
    srv.chats.set("c1", chatOf("pc", 150).map((m) => ({ ...m, threadId: "c1" })));
    srv.hold = true;
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(showsChat("c1"), "nothing of this computer's c1 before PC's answer").toBe(false);
    expect(asked().at(-1)).toEqual(["c1", {}]);
    await release();
    expect(showsChat("pc")).toBe(true);
    expect(showsChat("c1")).toBe(false);
    expect(pages.keptChats("pc#1")).toEqual(["c1"]);
    expect(pages.keptChats("#0")).toEqual([]);
  });

  it("marks the cards the Chief linked before the newest 100 on the Board tab, and those linked since", async () => {
    realChat();
    srv.chats.set("c1", conversation(1000));
    srv.linked.set("c1", ["GA-7", "GA-8"]);
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(chatCardsNow("c1").named).toEqual(["GA-7", "GA-8"]);
    await act(async () => { srv.event!({ threadId: "c1", kind: "message", message: message(1000, "agent", "See [GA-9](gizai:task/GA-9) and [GA-7](gizai:task/GA-7).") }); });
    await settle();
    expect(chatCardsNow("c1").named).toEqual(["GA-7", "GA-8", "GA-9"]);
  });

  // HT-9: what the Chief asked can be further back than the newest 100 messages
  const asksAt = (n: number) => { h.runs = [{ id: `m${n}`, threadId: "c1", kind: "question", title: "CSV or JSON?", tasks: ["KADE-1"], answers: [], bodyMd: "CSV or JSON?", createdAt: 0 }] as unknown as Run[]; };

  it("opens at what the Chief asked far back (#/chat?item=<id>): the messages before come until it is there, and no more", async () => {
    realChat();
    asksAt(640);
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} item="m640" />);
    expect(asked()).toEqual([["c1", {}], ["c1", { before: "m900" }], ["c1", { before: "m800" }], ["c1", { before: "m700" }]]);
    const s = scroller();
    const it = rows().find((r) => numberIn(r) === 640);
    expect(it, "what it asked is in the page").toBeDefined();
    expect(inView(s), "and in sight").toContain(it);
    expect(rowAtTop(s) === it || rect(it!).top - view(s).top <= 2 * 24 + 36, "near the top of the view").toBe(true);
    // scrolling on from there stays yours
    await scrollTo(s, s.scrollTop + 500);
    const at = s.scrollTop;
    await act(async () => { srv.changed!(); });
    await settle();
    expect(s.scrollTop).toBe(at);
  });

  it("asks once for a page that can't come, not over and over", async () => {
    realChat();
    asksAt(640);
    srv.chats.set("c1", conversation(1000));
    const page = h.api.chatMessagesPage!;
    h.api.chatMessagesPage = (id, at) => ((at as At)?.before ? Promise.reject(new Error("PC is offline")) : page(id, at));
    await mount(<ChatThread threadId="c1" agent={lead} item="m640" />);
    expect(asked()).toEqual([["c1", {}], ["c1", { before: "m900" }]]);
    expect(numberIn(rows().at(-1)!), "the newest messages show").toBe(999);
  });

  it("offers Answer on another Claude Code under a usage-limit note that is a long chat's last message", async () => {
    realChat();
    h.api.chatClis = () => Promise.resolve([{ id: "cc-work", kind: "claude_code", name: "Claude Code (work)", problem: null }]);
    // HT-106: the pills ask list_clis too, for whether you are signed in (lib/chatClis.ts)
    h.api.listClis = () => Promise.resolve([]);
    const note = message(1000, "system", "Claude Code hit its usage limit.", { runId: null,
      meta: { kind: "limit", cli: "cc-home", cliName: "Claude Code", limit: "five_hour", messageIds: ["m999"] } as ChatMessage["meta"] });
    srv.chats.set("c1", [...conversation(1000), note]);
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(buttonsNamed(container, "Answer on Claude Code (work)")).toHaveLength(1);
  });
});

// ---- HT-9: an earlier chat is there to read ----
describe("an earlier chat (HT-9)", () => {
  afterEach(() => { hosts.resetHosts(); pages.forgetKept(); });

  it("opens at its end, scrolls, and Show earlier messages brings the ones before", async () => {
    realChat();
    srv.chats.set("c1", conversation(250));
    await mount(<ChatThread threadId="c1" agent={lead} readOnly />);
    const s = scroller();
    expect(end(s) - s.scrollTop).toBeLessThan(80);
    expect(numberIn(rows().at(-1)!)).toBe(249);
    const before = numberIn(rowAtTop(s))!;
    await scrollTo(s, s.scrollTop - 2000);
    expect(numberIn(rowAtTop(s))!, "scrolled up to older messages").toBeLessThan(before - 5);
    await click(earlierButton()[0]!);
    await scrollTo(s, 0);
    await scrollTo(s, 0);
    expect(numberIn(rows()[0]!), "its very first message").toBe(0);
  });

  it("takes the keys in its conversation, as it has no text box; the chat you write in doesn't", async () => {
    realChat();
    srv.chats.set("c1", conversation(50));
    await mount(<ChatThread threadId="c1" agent={lead} readOnly />);
    const s = scroller();
    expect(doc.activeElement).toBe(s);
    expect([s.getAttribute("tabindex"), s.getAttribute("role"), s.getAttribute("aria-label")]).toEqual(["0", "region", "An earlier chat"]);
    expect(byClass(container, "composer-box")).toHaveLength(0);
    await act(async () => { root!.render(<ChatThread threadId="c1" agent={lead} />); });
    await settle();
    expect(scroller().hasAttribute("tabindex")).toBe(false);
    expect(byClass(container, "composer-box")).toHaveLength(1);
  });

  it("offers no Answer on another Claude Code, but in the chat Claude Desktop writes in", async () => {
    realChat();
    h.api.chatClis = () => Promise.resolve([{ id: "cc-work", kind: "claude_code", name: "Claude Code (work)", problem: null }]);
    // HT-106: the pills ask list_clis too, for whether you are signed in (lib/chatClis.ts)
    h.api.listClis = () => Promise.resolve([]);
    const note = message(12, "system", "Claude Code hit its usage limit.", { runId: null,
      meta: { kind: "limit", cli: "cc-home", cliName: "Claude Code", limit: "five_hour", messageIds: ["m11"] } as ChatMessage["meta"] });
    srv.chats.set("c1", [...conversation(12), note]);
    await mount(<ChatThread threadId="c1" agent={lead} readOnly />);
    expect(container.textContent).toContain("Claude Code hit its usage limit.");
    expect(buttonsNamed(container, "Answer on Claude Code (work)")).toHaveLength(0);
    const from = conversation(12).map((m) => (m.id === "m11" ? { ...m, meta: { from: "claude-desktop" } as ChatMessage["meta"] } : m));
    srv.chats.set("c2", [...from, note].map((m) => ({ ...m, id: `d-${m.id}`, threadId: "c2" })));
    await act(async () => { root!.render(<ChatThread threadId="c2" agent={lead} readOnly />); });
    await settle();
    expect(buttonsNamed(container, "Answer on Claude Code (work)")).toHaveLength(1);
  });
});

// ---- HT-28 QA: a search hit's message, shown in its chat and marked ----
// Enter on a message in the search opens #/chat?at=<id> (an earlier chat: #/chat/<chat id>?at=<id>): the chat loads the
// messages before the ones it holds, 500 a page, until the message is there, shows it near the top of the view, and marks its
// row while the address names it.
describe("a search hit's message (#/chat?at=<id>, HT-28)", () => {
  afterEach(() => { hosts.resetHosts(); pages.forgetKept(); });
  const marked = () => rows().filter((r) => cls(r).includes("marked"));
  const nearTop = (s: FakeNode, r: FakeNode) => rowAtTop(s) === r || rect(r).top - view(s).top <= 2 * 24 + 36;

  it("opens at a message far back: the 500 before come a page at a time until it is there, and it shows near the top, marked", async () => {
    realChat();
    srv.chats.set("c1", conversation(3000));
    await mount(<ChatThread threadId="c1" agent={lead} at="m1200" />);
    expect(asked()).toEqual([["c1", {}], ["c1", { before: "m2900", limit: 500 }], ["c1", { before: "m2400", limit: 500 }],
      ["c1", { before: "m1900", limit: 500 }], ["c1", { before: "m1400", limit: 500 }]]);
    expect(srv.answered).toEqual([100, 500, 500, 500, 500]);
    const s = scroller();
    const hit = rows().find((r) => numberIn(r) === 1200);
    expect(hit, "the message is in the page").toBeDefined();
    expect(inView(s), "and in sight").toContain(hit);
    expect(nearTop(s, hit!), "near the top of the view").toBe(true);
    expect(marked(), "it alone is marked").toEqual([hit]);
    // scrolling on from there stays yours
    await scrollTo(s, s.scrollTop + 500);
    const y = s.scrollTop;
    await act(async () => { srv.changed!(); });
    await settle();
    expect(s.scrollTop).toBe(y);
  });

  it("opens at a message among the newest without asking for more, also the very last one", async () => {
    realChat();
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} at="m930" />);
    expect(asked()).toEqual([["c1", {}]]);
    const s = scroller();
    const hit = rows().find((r) => numberIn(r) === 930)!;
    expect(inView(s)).toContain(hit);
    expect(nearTop(s, hit)).toBe(true);
    expect(marked()).toEqual([hit]);
    await act(async () => { root!.render(<ChatThread threadId="c1" agent={lead} at="m999" />); });
    await settle();
    const last = rows().find((r) => numberIn(r) === 999)!;
    expect(inView(s), "the last message is in sight").toContain(last);
    expect(marked()).toEqual([last]);
  });

  it("another hit in the same chat goes to that one and marks it; without one in the address nothing is marked", async () => {
    realChat();
    srv.chats.set("c1", conversation(1000));
    await mount(<ChatThread threadId="c1" agent={lead} at="m300" />);
    const s = scroller();
    expect(marked().map(numberIn)).toEqual([300]);
    await act(async () => { root!.render(<ChatThread threadId="c1" agent={lead} at="m960" />); });
    await settle();
    const hit = rows().find((r) => numberIn(r) === 960)!;
    expect(inView(s)).toContain(hit);
    expect(marked()).toEqual([hit]);
    await act(async () => { root!.render(<ChatThread threadId="c1" agent={lead} />); });
    await settle();
    expect(marked()).toEqual([]);
  });

  it("opens an earlier chat, read only, at the message, with the messages before it loaded", async () => {
    realChat();
    srv.chats.set("c1", conversation(250));
    await mount(<ChatThread threadId="c1" agent={lead} readOnly at="m40" />);
    expect(asked()).toEqual([["c1", {}], ["c1", { before: "m150", limit: 500 }]]);
    const s = scroller();
    const hit = rows().find((r) => numberIn(r) === 40)!;
    expect(inView(s)).toContain(hit);
    expect(nearTop(s, hit)).toBe(true);
    expect(marked()).toEqual([hit]);
    expect(byClass(container, "composer-box"), "no text box").toHaveLength(0);
    expect(container.textContent).toContain("An earlier chat. Read only.");
  });

  // HT-28 QA round 2: Enter on the hit the address names already leaves the address as it is; the search says to show the
  // message again (lib/palette showMessageAgain), and the chat goes back to it. The window's own listeners stand in here.
  it("Enter on the same hit again, the address unchanged, goes back to the message; another message's leaves the chat where it is", async () => {
    const on = new Map<string, Set<(e: Event) => void>>();
    const was = { add: win.addEventListener, remove: win.removeEventListener };
    Object.assign(win, {
      addEventListener: (type: string, f: (e: Event) => void) => { if (!on.has(type)) on.set(type, new Set()); on.get(type)!.add(f); },
      removeEventListener: (type: string, f: (e: Event) => void) => { on.get(type)?.delete(f); },
      dispatchEvent: (e: Event) => { for (const f of [...(on.get(e.type) ?? [])]) f(e); return true; },
    });
    try {
      realChat();
      srv.chats.set("c1", conversation(1000));
      await mount(<ChatThread threadId="c1" agent={lead} at="m300" />);
      const s = scroller();
      expect(nearTop(s, rows().find((r) => numberIn(r) === 300)!)).toBe(true);
      // you scroll away, to the chat's end
      await scrollTo(s, 1e9);
      expect(inView(s).map(numberIn)).not.toContain(300);
      const y = s.scrollTop;
      // a hit on another message: its address is on its way, this chat stays where it is
      await act(async () => { showMessageAgain("m700"); });
      await settle();
      expect(s.scrollTop).toBe(y);
      // Enter on the same hit again
      await act(async () => { showMessageAgain("m300"); });
      await settle();
      const hit = rows().find((r) => numberIn(r) === 300)!;
      expect(inView(s), "back in sight").toContain(hit);
      expect(nearTop(s, hit), "near the top of the view").toBe(true);
      expect(marked()).toEqual([hit]);
      // and a third time, after scrolling away again
      await scrollTo(s, 1e9);
      await act(async () => { showMessageAgain("m300"); });
      await settle();
      expect(inView(s).map(numberIn)).toContain(300);
    } finally {
      Object.assign(win, { addEventListener: was.add, removeEventListener: was.remove });
      delete (win as { dispatchEvent?: unknown }).dispatchEvent;
    }
  });

  it("asks once for a page that can't come, not over and over, and shows the newest messages", async () => {
    realChat();
    srv.chats.set("c1", conversation(1000));
    const page = h.api.chatMessagesPage!;
    h.api.chatMessagesPage = (id, at) => ((at as At)?.before ? Promise.reject(new Error("PC is offline")) : page(id, at));
    await mount(<ChatThread threadId="c1" agent={lead} at="m100" />);
    expect(asked()).toEqual([["c1", {}], ["c1", { before: "m900", limit: 500 }]]);
    expect(numberIn(rows().at(-1)!)).toBe(999);
    expect(marked()).toEqual([]);
  });
});

// ---- HT-60 QA: your own scroll up while the answer streams stays where you put it ----
// Jefsev (14 Dec): "when Chief is responding i cannot scroll up". The answer's next words came between your scroll and its
// event, so the main chat took your scroll for the text growing and undid it; a Coordinator's conversation undid a scroll
// of under 80px with the next words. A scroll you make (the wheel, a key, the scroll bar) now stops following at once.
// Jump to the latest shows while the chat doesn't follow and there is more below; a click on it goes to the end, where the
// chat follows again, as it does when you scroll back to within 80px of the end yourself, and when you send.
// Your input counts as yours for 0.5s (useFollow): the clock (Date only) is the test's, so "a while later" is a step of
// it. The window's listeners stand in here (pointerup ends a drag on the scroll bar), as in the HT-28 test, and so do
// Element and Node, which the keys' check reads.
describe("your own scroll up while the answer streams stays where you put it (HT-60)", () => {
  const was = { add: win.addEventListener, remove: win.removeEventListener };
  const on = new Map<string, Set<(e: unknown) => void>>();
  beforeEach(() => {
    (globalThis as { ResizeObserver?: unknown }).ResizeObserver = FakeResizeObserver;
    Object.assign(globalThis, { Element: FakeNode, Node: FakeNode });
    on.clear();
    Object.assign(win, {
      addEventListener: (type: string, f: (e: unknown) => void) => { if (!on.has(type)) on.set(type, new Set()); on.get(type)!.add(f); },
      removeEventListener: (type: string, f: (e: unknown) => void) => { on.get(type)?.delete(f); },
    });
    vi.useFakeTimers({ toFake: ["Date"] });
  });
  afterEach(() => {
    delete (globalThis as { ResizeObserver?: unknown }).ResizeObserver;
    delete (globalThis as { Element?: unknown }).Element;
    delete (globalThis as { Node?: unknown }).Node;
    Object.assign(win, { addEventListener: was.add, removeEventListener: was.remove });
  });

  const jumpButtons = () => container.all().filter((n) => n.nodeName === "BUTTON" && n.getAttribute("aria-label") === "Jump to the latest");
  /** A while goes by: your last wheel, key or touch isn't fresh any more. */
  const aWhile = (ms = 2_000) => { vi.setSystemTime(Date.now() + ms); };
  const wheel = (s: FakeNode, deltaY: number) => () => fire(s, "wheel", { deltaY });
  const key = (at: FakeNode, k: string, more: Record<string, unknown> = {}) => () => fire(at, "keydown", { key: k, ...more });
  /** What you read: the group at the top of the view, and where it is in the window. A group that comes into the page
   *  above the view is measured and the scroll makes up for it (GA-190), so scrollTop can change while the view doesn't. */
  const reading = (s: FakeNode) => { const r = rowAtTop(s); return { r, y: rect(r).top }; };
  /** What you read is still there, where it was. */
  const stays = (was: { r: FakeNode; y: number }, why?: string) => {
    expect(was.r.isConnected, why).toBe(true);
    expect(rect(was.r).top, why).toBe(was.y);
  };
  const letGo = async () => { await act(async () => { for (const f of [...(on.get("pointerup") ?? [])]) f({ type: "pointerup" }); }); await settle(); };
  /** You scroll the box to `y` with your input (an event the page hears first), and the answer's next words (`draft`) come
   *  before the scroll's event, as while it streams: the chat draws them, taller, then the scroll event comes. */
  async function youScroll(s: FakeNode, y: number, input: () => void, draft?: string) {
    await act(async () => {
      input();
      s.scrollTop = y;
      if (draft !== undefined) { h.chat = { ...h.chat, draft }; h.listeners.forEach((f) => f()); }
    });
    await settle();
  }
  /** The main chat at its end, while the Chief streams an answer under your question: 200 groups of 120px, then the answer
   *  as written so far (4 paragraphs). */
  async function chief(groups = conversation(200)) {
    layout.fixed = (n) => (cls(n).includes("chat-row") && indexOf(n) < 200 ? 120 : undefined);
    h.chat = { ...h.chat, messages: groups, working: true, draft: lines(4) };
    await mount(<ChatThread threadId="c1" agent={lead} />);
    const s = scroller();
    expect(s.scrollTop).toBe(end(s));
    expect(jumpButtons()).toHaveLength(0);
    return s;
  }

  it("a scroll up with the wheel holds while the answer streams, also a while later, and Jump to the latest shows above the text box", async () => {
    const s = await chief();
    await youScroll(s, end(s) - 300, wheel(s, -100), lines(6));
    expect(end(s) - s.scrollTop, "the view stays up where you put it, not at the end").toBeGreaterThanOrEqual(300);
    const was = reading(s);
    expect(jumpButtons(), "Jump to the latest shows").toHaveLength(1);
    await chat({ draft: lines(12) });
    aWhile();
    await chat({ draft: lines(20) });
    await chat({ draft: lines(30) });
    stays(was);
    expect(end(s) - s.scrollTop).toBeGreaterThan(300 + 20 * LINE);
    const b = jumpButtons();
    expect(b).toHaveLength(1);
    expect(b[0].getAttribute("title")).toBe("Jump to the latest");
    expect(cls(b[0])).toContain("jump-latest");
    expect(byClass(container, "chat-composer")[0].contains(b[0]), "with the text box, not in the conversation").toBe(true);
    // the answer ends while you read: still where you are
    const done = message(200, "agent", lines(30), { runId: "r100" });
    await chat({ messages: [...h.chat.messages as ChatMessage[], done], draft: "", working: false });
    stays(was, "the answer ended");
  });

  it("a small scroll up, under 80px, holds too, and Jump to the latest shows", async () => {
    const s = await chief();
    const at = end(s) - 40;
    await youScroll(s, at, wheel(s, -40), lines(5));
    expect(s.scrollTop).toBe(at);
    expect(jumpButtons()).toHaveLength(1);
    aWhile();
    await chat({ draft: lines(8) });
    await chat({ draft: lines(11) });
    expect(s.scrollTop).toBe(at);
    expect(jumpButtons()).toHaveLength(1);
  });

  it("a scroll up whose event comes after the chat grew under it (a group measured taller) holds too", async () => {
    const s = await chief();
    await act(async () => {
      wheel(s, -100)();
      s.scrollTop = end(s) - 300;
      // your question's group is measured 300px taller before the scroll's event comes: HT-39's "not your scroll"
      layout.fixed = (n) => (!cls(n).includes("chat-row") ? undefined : indexOf(n) === 199 ? 420 : 120);
    });
    await settle();
    expect(end(s) - s.scrollTop).toBeGreaterThanOrEqual(300);
    const was = reading(s);
    expect(jumpButtons()).toHaveLength(1);
    aWhile();
    await chat({ draft: lines(9) });
    stays(was);
  });

  // HT-60 QA: the Chief mostly looks things up first, so its answer streams inside its own group, under its tool rows and
  // first block: in the virtualized list, not under it. There, following puts the view at the end before the virtualizer
  // has measured the grown group, so the virtualizer takes it for a group above the view and keeps an adjustment by its
  // growth that the end clamped (@tanstack/virtual-core's _clampedAdjustment). When the next words render before your
  // scroll's event comes (the order that undid your scroll before HT-60), it tries that adjustment again: the view goes
  // back to the end, and useFollow takes that scroll down, within 0.5s of your wheel, for yours near the end, so the chat
  // follows again. With your scroll's event first, the virtualizer drops it, and the view holds (the test after this one).
  it("holds while the answer streams inside its own group (its first block came), when you scroll up inside that long answer", async () => {
    const block = message(200, "agent", "The first block of this answer.", { runId: "r100" });
    const s = await chief([...conversation(200), block]);
    await chat({ draft: lines(60) });
    expect(s.scrollTop).toBe(end(s));
    expect(byClass(rows().at(-1)!, "draft"), "the answer streams in the last group").toHaveLength(1);
    await youScroll(s, end(s) - 300, wheel(s, -100), lines(62));
    expect(end(s) - s.scrollTop).toBeGreaterThanOrEqual(300);
    // the answer's own group: where its first block is, as you read in it
    const answer = rows().at(-1)!;
    const was = { r: answer, y: rect(answer).top };
    aWhile();
    await chat({ draft: lines(70) });
    await chat({ draft: lines(80) });
    stays(was);
    expect(jumpButtons()).toHaveLength(1);
  });

  it("holds inside the answer's own group when your scroll's event comes before its next words", async () => {
    const block = message(200, "agent", "The first block of this answer.", { runId: "r100" });
    const s = await chief([...conversation(200), block]);
    await chat({ draft: lines(60) });
    expect(s.scrollTop).toBe(end(s));
    await youScroll(s, end(s) - 300, wheel(s, -100));
    expect(end(s) - s.scrollTop).toBeGreaterThanOrEqual(300);
    const answer = rows().at(-1)!;
    const was = { r: answer, y: rect(answer).top };
    await chat({ draft: lines(62) });
    aWhile();
    await chat({ draft: lines(70) });
    stays(was);
    expect(jumpButtons()).toHaveLength(1);
  });

  it.each([
    ["PageUp", "in the conversation", 700, {}],
    ["Home", "in the conversation", Infinity, {}],
    ["ArrowUp", "in the conversation", 40, {}],
    ["Shift+Space", "in the conversation", 700, { shiftKey: true }],
    ["PageUp", "on the page (the focus on its body)", 700, {}],
  ] as const)("%s %s holds too while the answer streams, and Jump to the latest shows", async (name, where, by, more) => {
    const s = await chief();
    const k = name === "Shift+Space" ? " " : name;
    const target = where.startsWith("on the page") ? body : rows().at(-1)!;
    await youScroll(s, by === Infinity ? 0 : end(s) - by, key(target, k, more), lines(6));
    if (by === Infinity) expect(s.scrollTop).toBe(0);
    else expect(end(s) - s.scrollTop).toBeGreaterThanOrEqual(by);
    const was = reading(s);
    expect(jumpButtons()).toHaveLength(1);
    aWhile();
    await chat({ draft: lines(10) });
    stays(was);
  });

  it("a key in a text box in the conversation isn't a scroll of yours: at the end, the chat goes on following", async () => {
    const s = await chief();
    const box = doc.createElement("textarea");
    s.appendChild(box);
    try {
      await act(async () => { key(box, "ArrowUp")(); key(box, "PageUp")(); key(box, "Home")(); });
      await chat({ draft: lines(8) });
      expect(s.scrollTop).toBe(end(s));
      expect(jumpButtons()).toHaveLength(0);
    } finally {
      s.removeChild(box);
    }
  });

  it("dragging the scroll bar up holds while the answer streams; dragged back to within 80px of the end, the chat follows again", async () => {
    const s = await chief();
    await youScroll(s, end(s) - 500, () => fire(s, "pointerdown"), lines(6));
    expect(end(s) - s.scrollTop).toBeGreaterThanOrEqual(500);
    const was = reading(s);
    await chat({ draft: lines(9) });
    stays(was, "while you hold the bar");
    expect(jumpButtons()).toHaveLength(1);
    await letGo();
    aWhile();
    await chat({ draft: lines(14) });
    stays(was, "once you let go");
    // you drag it back down, to 20px from the end
    await youScroll(s, end(s) - 20, () => fire(s, "pointerdown"));
    await letGo();
    expect(jumpButtons()).toHaveLength(0);
    aWhile();
    await chat({ draft: lines(20) });
    expect(s.scrollTop).toBe(end(s));
  });

  // HT-60 QA: on the phone (and a touch screen) your finger scrolls: it moves down the screen, and the chat goes up.
  it("a finger's scroll up holds while the answer streams; flicked back to within 80px of the end, the chat follows again", async () => {
    const s = await chief();
    const finger = (from: number, to: number) => () => {
      fire(s, "touchstart", { touches: [{ clientY: from }] });
      fire(s, "touchmove", { touches: [{ clientY: (from + to) / 2 }] });
      fire(s, "touchmove", { touches: [{ clientY: to }] });
    };
    await youScroll(s, end(s) - 400, finger(300, 500), lines(6));
    await act(async () => { fire(s, "touchend", { touches: [] }); });
    expect(end(s) - s.scrollTop, "the view stays up where you put it").toBeGreaterThanOrEqual(400);
    const was = reading(s);
    expect(jumpButtons(), "Jump to the latest shows").toHaveLength(1);
    aWhile();
    await chat({ draft: lines(10) });
    await chat({ draft: lines(14) });
    stays(was, "once your finger is off the screen");
    // the finger flicks the chat back down, to 30px from the end
    await youScroll(s, end(s) - 30, finger(500, 300));
    await act(async () => { fire(s, "touchend", { touches: [] }); });
    expect(jumpButtons()).toHaveLength(0);
    aWhile(600);
    await chat({ draft: lines(18) });
    expect(s.scrollTop).toBe(end(s));
  });

  it("Jump to the latest goes to the end, goes away, and the chat follows the answer again at once", async () => {
    const s = await chief();
    await youScroll(s, end(s) - 600, wheel(s, -100), lines(6));
    expect(jumpButtons()).toHaveLength(1);
    await click(jumpButtons()[0]);
    expect(s.scrollTop).toBe(end(s));
    expect(jumpButtons()).toHaveLength(0);
    await chat({ draft: lines(10) });
    expect(s.scrollTop).toBe(end(s));
    await chat({ draft: lines(16) });
    expect(s.scrollTop).toBe(end(s));
  });

  it("scrolled back down with the wheel: 120px from the end it still holds; within 80px it follows again", async () => {
    const s = await chief();
    await youScroll(s, end(s) - 400, wheel(s, -100), lines(6));
    await youScroll(s, end(s) - 120, wheel(s, 100));
    const was = reading(s);
    aWhile();
    await chat({ draft: lines(8) });
    stays(was, "not near the end yet");
    expect(jumpButtons()).toHaveLength(1);
    await youScroll(s, end(s) - 30, wheel(s, 100));
    expect(jumpButtons()).toHaveLength(0);
    aWhile(600);
    await chat({ draft: lines(12) });
    expect(s.scrollTop).toBe(end(s));
    await chat({ draft: lines(15) });
    expect(s.scrollTop).toBe(end(s));
  });

  it("a message you send while you are up takes the chat to the end, and it follows again", async () => {
    h.api.sendChat = () => Promise.resolve("c1");
    const s = await chief();
    await youScroll(s, end(s) - 600, wheel(s, -100), lines(6));
    expect(jumpButtons()).toHaveLength(1);
    await act(async () => { (h.editors.get("Message the Chief")!.onEnter as (md: string) => void)("And the CSV too?"); });
    await settle();
    expect(h.calls.filter(([k]) => k === "sendChat").map(([, a]) => a[1])).toEqual(["And the CSV too?"]);
    expect(jumpButtons()).toHaveLength(0);
    // the answer's next words
    await chat({ draft: lines(9) });
    expect(s.scrollTop).toBe(end(s));
  });

  it("opened at a message (#/chat?at=), the chat shows it, with Jump to the latest, which goes to the end", async () => {
    realChat();
    srv.chats.set("c1", conversation(100));
    await mount(<ChatThread threadId="c1" agent={lead} at="m30" />);
    const s = scroller();
    const hit = rows().find((r) => numberIn(r) === 30)!;
    expect(inView(s), "the message is in sight").toContain(hit);
    expect(jumpButtons()).toHaveLength(1);
    await click(jumpButtons()[0]);
    expect(s.scrollTop).toBe(end(s));
    expect(jumpButtons()).toHaveLength(0);
  });

  // ---- the same in a Coordinator's conversation (the side panel's HT Coordinator tab) ----
  /** HT's Coordinator's conversation at its end, while it streams an answer under your message: 40 groups of 120px. */
  async function coordinator() {
    h.runs = [{ projectId: "p-ht", key: "HT", name: "HT Coordinator", threadId: "c-ht", state: "working", working: true, handed: false }] as unknown as Run[];
    layout.fixed = (n) => (cls(n).includes("chat-row") ? 120 : undefined);
    h.chat = { ...h.chat, messages: conversation(40), working: true, draft: lines(4), hasEarlier: false, loaded: true };
    await mount(<CoordinatorChatBody projectKey="HT" />);
    const s = byClass(container, "coord-scroll")[0];
    expect(end(s)).toBeGreaterThan(4_000);
    expect(s.scrollTop).toBe(end(s));
    expect(jumpButtons()).toHaveLength(0);
    return s;
  }

  it("a Coordinator's conversation: a small wheel scroll up holds while it streams, also a while later, and Jump to the latest shows over its text box", async () => {
    const s = await coordinator();
    const at = end(s) - 40;
    await youScroll(s, at, wheel(s, -40), lines(5));
    expect(s.scrollTop).toBe(at);
    aWhile();
    await chat({ draft: lines(9) });
    await chat({ draft: lines(14) });
    expect(s.scrollTop).toBe(at);
    const b = jumpButtons();
    expect(b).toHaveLength(1);
    expect(b[0].getAttribute("title")).toBe("Jump to the latest");
    expect(byClass(container, "coord-composer")[0].contains(b[0])).toBe(true);
  });

  it("a Coordinator's conversation: PageUp in it holds too", async () => {
    const s = await coordinator();
    const at = end(s) - 500;
    await youScroll(s, at, key(rows().at(-1)!, "PageUp"), lines(6));
    aWhile();
    await chat({ draft: lines(10) });
    expect(s.scrollTop).toBe(at);
    expect(jumpButtons()).toHaveLength(1);
  });

  it("a Coordinator's conversation: Jump to the latest goes to the end and it follows again; so does your scroll back within 80px", async () => {
    const s = await coordinator();
    await youScroll(s, end(s) - 400, wheel(s, -100), lines(6));
    await click(jumpButtons()[0]);
    expect(s.scrollTop).toBe(end(s));
    expect(jumpButtons()).toHaveLength(0);
    await chat({ draft: lines(10) });
    expect(s.scrollTop).toBe(end(s));
    // up again, then back to 30px from the end
    await youScroll(s, end(s) - 400, wheel(s, -100), lines(11));
    expect(jumpButtons()).toHaveLength(1);
    await youScroll(s, end(s) - 30, wheel(s, 100));
    expect(jumpButtons()).toHaveLength(0);
    aWhile(600);
    await chat({ draft: lines(15) });
    expect(s.scrollTop).toBe(end(s));
  });

  it("a Coordinator's conversation: a message you send while you are up takes it to the end", async () => {
    h.api.messageCoordinator = () => Promise.resolve();
    const s = await coordinator();
    await youScroll(s, end(s) - 400, wheel(s, -100), lines(6));
    expect(jumpButtons()).toHaveLength(1);
    await act(async () => { (h.editors.get("Message HT Coordinator")!.onEnter as (md: string) => void)("Also the CSV?"); });
    await settle();
    // HT-71: with the box's files (none here)
    expect(h.calls.filter(([k]) => k === "messageCoordinator").map(([, a]) => a)).toEqual([["p-ht", "Also the CSV?", []]]);
    expect(jumpButtons()).toHaveLength(0);
    await chat({ draft: lines(9) });
    expect(s.scrollTop).toBe(end(s));
  });
});

// ---- HT-82 QA: an ask under the chat's last answer, and its address ----
describe("the asks under the chat's last answer (HT-82)", () => {
  const ask = (title: string): ChatMessage["item"] => ({ kind: "question", title, taskIds: [], tasks: [], answers: ["Postgres", "SQLite"], recommended: 1,
    waiting: true });
  /** Ten messages, the Chief's at m4 asking "Which format?", then its last answer m10 asking "Which database?". */
  const asking = () => [...conversation(10).map((m) => (m.id === "m4" ? { ...m, item: ask("Which format?") } : m)),
    message(10, "agent", "Postgres or SQLite for the portal?", { item: ask("Which database?") })];
  const asked = (id: string, title: string, since: number): Waiting => ({ id, kind: "question", title: "The Chief asks", text: title, answers: ["Postgres", "SQLite"],
    recommended: 1, since, links: [] });
  /** Card 1 on hold, its why `lines` lines long. */
  const hold = (lines: number): Waiting => ({ id: "hold:t1", kind: "hold", project: { id: "p1", name: "billing" }, card: { id: "BILL-1", title: "Card 1" },
    title: "BILL-1 is on hold", text: "x".repeat(CHARS * lines), since: 5, links: [] });
  /** What waits, as waiting() and waitingItems() give it, and each ask as chatItem reads it: it waits. */
  const waits = (list: Waiting[]) => {
    const items = list.filter((w) => w.kind === "question").map((w) => ({ id: w.id, threadId: "c1", kind: "question", title: w.text, taskIds: [], tasks: [],
      answers: w.answers, recommended: 1, waiting: true, bodyMd: w.text, createdAt: 0 }));
    h.reads = (fetch, deps) => /chatItem/.test(fetch) ? items.find((i) => i.id === deps[0]) ?? null : /\bwaits\(/.test(fetch) ? items
      : /\bwaiting\b/.test(fetch) ? list : undefined;
  };
  const section = () => byClass(container, "waiting-for-you")[0];
  const askBlocks = (root: FakeNode) => root.all().filter((n) => n.nodeName === "SECTION" && cls(n).includes("ask-block"));
  const labels = (ns: FakeNode[]) => ns.map((n) => n.getAttribute("aria-label"));
  const rowOf = (id: string) => rows().find((r) => r.all().some((n) => n.nodeName === "SECTION" && n.getAttribute("aria-label") === id));
  const pillButton = (label: string) => byClass(container, "waiting-pill")[0]!.all().find((n) => n.nodeName === "BUTTON" && n.getAttribute("aria-label") === label)!;

  it("Waiting for you leaves out the last answer's ask; the pill still counts it, and its up and down go to its block in the chat; the sheet's ask isn't in the pill", async () => {
    h.chat = { ...h.chat, messages: asking() };
    waits([asked("m4", "Which format?", 1), hold(2), asked("m10", "Which database?", 9)]);
    await mount(<ChatThread threadId="c1" agent={lead} />);
    // Waiting for you above the text box starts closed: open it
    await click(pillButton("Show what waits"));
    // the older ask is in the sheet above the text box (Claude's), and one line in the chat; the last answer's is only in the chat
    expect(labels(askBlocks(section()!))).toEqual([]);
    expect(labels(byClass(container, "ask-sheet"))).toEqual(["Which format?"]);
    expect(cls(askBlocks(rowOf("Which format?")!)[0]!)).toContain("docked");
    expect(section()!.all().some((n) => n.getAttribute("aria-label") === "BILL-1 is on hold")).toBe(true);
    expect(labels(askBlocks(rowOf("Which database?")!))).toEqual(["Which database?"]);
    // the pill counts what waits besides the sheet's ask
    expect(byClass(container, "wf-count")[0]!.textContent).toBe("2 waiting for you");
    // its block in the chat has its place among what waits: the second
    const inChat = askBlocks(rowOf("Which database?")!)[0]!;
    expect(inChat.getAttribute("data-waiting")).toBe("1");
    // the line of the older ask in the chat has none
    expect(askBlocks(rowOf("Which format?")!)[0]!.getAttribute("data-waiting")).toBeNull();
    await click(pillButton("Next"));
    expect(byClass(container, "wf-step")[0]!.textContent).toBe("2 of 2");
    const now = askBlocks(rowOf("Which database?")!)[0]!;
    expect(now.getAttribute("aria-current")).toBe("true");
    expect(cls(now)).toContain("current");
    expect(inView(scroller()!)).toContain(rowOf("Which database?"));
  });

  it("with nothing else waiting, no section at all, and no pill: the ask is in the sheet", async () => {
    h.chat = { ...h.chat, messages: asking() };
    waits([asked("m10", "Which database?", 9)]);
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(section()).toBeUndefined();
    expect(byClass(container, "waiting-pill")).toEqual([]);
    expect(labels(byClass(container, "ask-sheet"))).toEqual(["Which database?"]);
  });

  it("the text box takes your own answer to the sheet's ask (T3 Code's): its words say so, Send says Send answer, and Enter answers it", async () => {
    h.api.sendChat = () => Promise.resolve("c1");
    h.chat = { ...h.chat, messages: asking() };
    waits([asked("m10", "Which database?", 9)]);
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(h.editors.has("Message the Chief")).toBe(false);
    const box = h.editors.get("Type your own answer")!;
    expect(box.placeholder).toBe("Type your own answer, or pick one above");
    // the text you type shows Send, by its words
    await act(async () => { (box.onChange as (md: string) => void)("MySQL, we already run it"); });
    await settle();
    const send = byClass(container, "composer-send")[0]!;
    expect([send.getAttribute("aria-label"), send.textContent]).toEqual(["Send answer", "Send answer"]);
    await act(async () => { (h.editors.get("Type your own answer")!.onEnter as (md: string) => void)("MySQL, we already run it"); });
    await settle();
    expect(h.calls.filter(([k]) => k === "sendChat").map(([, a]) => a)).toEqual([["c1", "MySQL, we already run it", null, [], "m10"]]);
  });

  it("with no ask in the sheet the text box is the Chief's again", async () => {
    h.chat = { ...h.chat, messages: asking() };
    waits([hold(2)]);
    await mount(<ChatThread threadId="c1" agent={lead} />);
    expect(byClass(container, "ask-sheet")).toEqual([]);
    expect(h.editors.get("Message the Chief")!.placeholder).toBe("Ask the Chief. @ names a project");
  });

  it("its address (#/chat?item=<id>) shows the chat's last message in view when Waiting for you under it fills the view (a phone's)", async () => {
    h.phone = true;
    h.chat = { ...h.chat, messages: asking() };
    // the hold's why is 60 lines: 1,200px, more than the 800px view
    waits([hold(60), asked("m10", "Which database?", 9)]);
    await mount(<ChatThread threadId="c1" agent={lead} item="m10" />);
    const s = scroller()!;
    const it = rowOf("Which database?")!;
    expect(it, "the message is in the page").toBeDefined();
    expect(inView(s), "and in sight").toContain(it);
    expect(rect(it).top - view(s).top, "at the top of the view").toBeGreaterThanOrEqual(0);
    expect(rect(it).top - view(s).top).toBeLessThanOrEqual(2 * PAD + 36);
    expect(s.scrollTop, "not at the chat's end").toBeLessThan(end(s));
    // what loads under it later doesn't push it out
    await chat({ messages: asking() });
    expect(inView(s)).toContain(rowOf("Which database?"));
  });

  it("on a computer Waiting for you is in the corner, not under it: the address opens the chat at its end, the message in view", async () => {
    h.chat = { ...h.chat, messages: asking() };
    waits([hold(60), asked("m10", "Which database?", 9)]);
    await mount(<ChatThread threadId="c1" agent={lead} item="m10" />);
    const s = scroller()!;
    expect(s.scrollTop).toBe(end(s));
    expect(inView(s)).toContain(rowOf("Which database?"));
    expect(byClass(container, "waiting-corner")).toHaveLength(1);
  });

  it("its address still opens the chat at its end when the message is in view there", async () => {
    h.chat = { ...h.chat, messages: asking() };
    waits([hold(2), asked("m10", "Which database?", 9)]);
    await mount(<ChatThread threadId="c1" agent={lead} item="m10" />);
    const s = scroller()!;
    expect(s.scrollTop).toBe(end(s));
    expect(inView(s)).toContain(rowOf("Which database?"));
  });
});
