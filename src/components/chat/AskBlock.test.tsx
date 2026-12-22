// HT-82 QA: one block for every ask of the Chief's or a Coordinator's (components/chat/AskBlock.tsx).
// - It stands out: section.ask-block with a 3px accent line, the accent's soft background and an icon (a question mark for a
//   question, a shield with a check for an approval), from today's tokens.
// - Its head: the title, "Question · The Chief asks" (or "Approval · HT Coordinator asks"), its cards as chips, and × Dismiss.
// - Its text keeps an answer's room: paragraphs, lists and bold labels as in the chat, no rule takes their margins away.
// - Its ready answers as numbered rows (1, 2, 3, at least 40 high, the full width, a hover and a focus look), "Recommended"
//   on the asker's pick, and a last row "Type your own answer". A click, or 1 to 3 with the focus on a row, sends that answer
//   for that ask (the chat's onAnswer, else in the chat with the Chief); while it sends, that row says "Sending…" and the
//   others wait. Dismiss dismisses it. Type your own answer opens #/chat?item=<id> and puts the cursor in the text box.
// - Once it no longer waits it folds to one line: "You answered: …", "You dismissed it", "Closed by HT Coordinator: …"; a
//   click opens it again, to read, and folds it again. It reads its state again (chatItem) after a write to the chat, so an
//   ask answered elsewhere, or closed by its asker, folds by itself.
// React renders the real block, with the real api, useData and share, into a stand-in DOM (WaitingHide.test.tsx's: there is
// no DOM library in the project); Tauri's invoke answers from what the test keeps, and its "rows-changed" events are the
// test's. The CSS is read from disk.
import { act, type ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatAsk, ChatItem, Waiting } from "../../types";

// ---- a stand-in DOM, as much of it as React DOM and the block use ----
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
  /** Only a class (".xterm"); any other selector finds nothing. */
  closest(sel: string): FakeNode | null {
    const c = /^\.([\w-]+)$/.exec(sel)?.[1];
    for (let x: FakeNode | null = this; c && x; x = x.parentNode) if ((x.getAttribute("class") ?? "").split(" ").includes(c)) return x;
    return null;
  }
  scrollIntoView() {}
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
// the window's own events (Type your own answer sends one), kept in order
const winListeners = new Map<string, ((e: Event) => void)[]>();
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1,
  addEventListener: (type: string, f: (e: Event) => void) => { winListeners.set(type, [...(winListeners.get(type) ?? []), f]); },
  removeEventListener: (type: string, f: (e: Event) => void) => { winListeners.set(type, (winListeners.get(type) ?? []).filter((x) => x !== f)); },
  dispatchEvent: (e: Event) => { h.events.push(e as CustomEvent); (winListeners.get(e.type) ?? []).forEach((f) => f(e)); return true; },
  setTimeout: (f: () => void, ms?: number) => setTimeout(f, ms), clearTimeout: (id: ReturnType<typeof setTimeout>) => clearTimeout(id),
  requestAnimationFrame: rAF, cancelAnimationFrame: cAF, ResizeObserver: NoResizeObserver,
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
vi.stubGlobal("requestAnimationFrame", rAF);
vi.stubGlobal("cancelAnimationFrame", cAF);
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** An event at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up). `more`:
 *  a key's `key` and its modifiers. Returns whether a handler prevented its default. */
function fire(target: FakeNode, type: string, more: Partial<{ key: string; code: string; ctrlKey: boolean; altKey: boolean; metaKey: boolean; shiftKey: boolean }> = {}) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false,
    ...more, preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
  return e.defaultPrevented;
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");

// ---- what Tauri answers, and what the block asked of it ----
const h = vi.hoisted(() => ({
  /** chat_item's answer for each ask; none: the command fails (a Hersir from before HT-81). */
  items: {} as Record<string, unknown>,
  /** get_task's answer for each card id; none: the card is gone. */
  tasks: {} as Record<string, unknown>,
  /** Every command, with its arguments, in order. */
  calls: [] as [string, unknown][],
  /** send_chat and dismiss_item answer when the test says (a gate), else at once. */
  sendGate: null as Promise<unknown> | null,
  dismissGate: null as Promise<unknown> | null,
  /** The listeners on "rows-changed": a write to a table. */
  heard: new Set<(e: { payload: { table: string } }) => void>(),
  /** Where the router went. */
  went: [] as unknown[],
  /** The window's events. */
  events: [] as CustomEvent[],
  /** What the chat's onAnswer got, when a test gives one. */
  answered: [] as [string, string][],
}));
vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {},
  invoke: (cmd: string, args?: Record<string, unknown>) => {
    h.calls.push([cmd, args]);
    switch (cmd) {
      case "chat_item": {
        const it = h.items[args!.id as string];
        return it ? Promise.resolve(structuredClone(it)) : Promise.reject(new Error("unknown command chat_item"));
      }
      case "main_chat": return Promise.resolve({ id: "c1", title: "Chat with the Chief" });
      case "send_chat": return h.sendGate ?? Promise.resolve("c1");
      case "dismiss_item": return h.dismissGate ?? Promise.resolve(null);
      case "get_task": {
        const t = h.tasks[args!.id as string];
        return t ? Promise.resolve(t) : Promise.reject(new Error("no such card"));
      }
      case "pull_requests_for": return Promise.resolve([]);
      default: return Promise.resolve(null);
    }
  },
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (event: string, f: (e: { payload: { table: string } }) => void) => {
    if (event === "rows-changed") h.heard.add(f);
    return Promise.resolve(() => { h.heard.delete(f); });
  },
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: () => Promise.resolve() }));
vi.mock("../../router", async (orig) => ({ ...(await orig<object>()), go: (r: unknown) => { h.went.push(r); } }));
vi.mock("../../lib/besideChat", async (orig) => ({ ...(await orig<object>()), useBesideChat: () => null }));
vi.mock("../ItemHoverCard", async (orig) => ({ ...(await orig<object>()), useItemHover: () => ({ chip: {}, card: null, hide: () => {} }) }));

const { createRoot } = await import("react-dom/client");
const { AskBlock, AskContext } = await import("./AskBlock");
const { WaitingForYou } = await import("./WaitingForYou");

// ---- fixtures ----
// each test its own ask ids: share.ts keeps answers by command and arguments for the whole file
let seq = 0;
let ID = "";
const ANSWERS = ["Postgres", "SQLite", "Ask me later"];
/** What chat_item answers for an ask of the Chief's that waits: three ready answers, the second the Chief's pick. */
const itemOf = (id: string, more: Partial<ChatItem> = {}): ChatItem => ({ id, threadId: "c1", bodyMd: "Postgres or SQLite for the portal?", createdAt: 1,
  kind: "question", title: "Which database?", taskIds: ["t1"], tasks: ["HT-61"], answers: ANSWERS, answeredAt: null, dismissedAt: null, waiting: true,
  answer: null, closed: null, recommended: 2, ...more });
/** What the message in the chat says it asks (its `item`). */
const SEED: ChatAsk = { kind: "question", title: "Which database?", taskIds: ["t1"], tasks: ["HT-61"], answers: ANSWERS, waiting: true, recommended: 2 };
const TEXT = "Postgres or SQLite for the portal?";

let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
/** The promises and timers due run, a few rounds. */
async function settle() {
  await act(async () => { for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0)); });
}
async function mount(el: ReactNode) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(el); });
  await settle();
}
async function unmount() {
  if (!root) return;
  await act(async () => { root!.unmount(); });
  container.parentNode?.removeChild(container);
  root = null;
}
/** The animation frames due run, as the browser draws. */
async function frames() {
  await act(async () => { const due = [...queued.values()]; queued.clear(); due.forEach((f) => f()); });
}
/** A write to `table` comes from the backend ("rows-changed"); the reads it touches read again at the next frame. */
async function write(table: string) {
  await act(async () => { [...h.heard].forEach((f) => f({ payload: { table } })); });
  await frames();
  await settle();
}
const click = async (n: FakeNode | undefined) => {
  if (!n) throw new Error("nothing to click");
  await act(async () => { fire(n, "click"); });
  await settle();
};
const key = async (n: FakeNode | undefined, k: string, mods: Partial<{ ctrlKey: boolean; altKey: boolean; metaKey: boolean; shiftKey: boolean }> = {}) => {
  if (!n) throw new Error("no row");
  let prevented = false;
  // where the key is, as the browser says it: a digit's is Digit1…
  await act(async () => { prevented = fire(n, "keydown", { key: k, code: /^\d$/.test(k) ? `Digit${k}` : k, ...mods }); });
  await settle();
  return prevented;
};

// ---- what shows ----
const all = () => container.all().filter((n) => n.nodeType === 1);
const byClass = (c: string, inside: FakeNode = container) => inside.all().filter((n) => n.nodeType === 1 && cls(n).includes(c));
const one = (c: string, inside?: FakeNode) => byClass(c, inside)[0];
const block = () => all().find((n) => n.nodeName === "SECTION" && cls(n).includes("ask-block"));
const rows = () => byClass("ask-row");
const answerRows = () => rows().filter((r) => !cls(r).includes("ask-own"));
const own = () => rows().find((r) => cls(r).includes("ask-own"));
const dismiss = () => all().find((n) => n.nodeName === "BUTTON" && (n.getAttribute("aria-label") ?? "").startsWith("Dismiss"));
const fold = () => one("ask-fold");
const sent = () => h.calls.filter(([c]) => c === "send_chat").map(([, a]) => a);
const off = (n: FakeNode) => n.hasAttribute("disabled");
const icon = (n: FakeNode | undefined) => n?.all().find((x) => x.nodeName === "svg")?.getAttribute("class") ?? "";

beforeEach(() => {
  ID = `ask-${++seq}`;
  queued.clear();
  Object.assign(h, { items: { [ID]: itemOf(ID) }, tasks: { t1: { id: "t1", identifier: "HT-61", title: "Export" } }, calls: [], sendGate: null, dismissGate: null,
    went: [], events: [], answered: [] });
});
afterEach(async () => { await unmount(); });

describe("a Chief's ask: a block that stands out, with its head, cards, text and rows", () => {
  it("its head: the question-mark icon, the title, Question · The Chief asks, the card as a chip and × Dismiss", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    const b = block()!;
    expect(b).toBeDefined();
    expect(b.getAttribute("aria-label")).toBe("Which database?");
    expect(cls(b)).not.toContain("folded");
    expect(icon(one("ask-icon"))).toContain("lucide-circle-question-mark");
    expect(one("ask-title")?.textContent).toBe("Which database?");
    expect(one("ask-who")?.textContent).toBe("Question · The Chief asks");
    // the cards it is about as chips (AskLinks: the card as it is now)
    expect(byClass("item-chip").map((c) => c.textContent)).toEqual(["HT-61 · Export"]);
    expect(dismiss()?.getAttribute("aria-label")).toBe("Dismiss Which database?");
    expect(dismiss()?.parentNode && cls(dismiss()!.parentNode!)).toContain("ask-head");
  });

  it("its text inside the block, then the ready answers as rows numbered 1, 2, 3 in the asker's order, then Type your own answer", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    expect(one("ask-text")?.textContent).toBe(TEXT);
    expect(answerRows().map((r) => one("ask-n", r)?.textContent)).toEqual(["1", "2", "3"]);
    expect(answerRows().map((r) => one("ask-words", r)?.textContent)).toEqual(ANSWERS);
    expect(rows().every((r) => r.nodeName === "BUTTON" && !off(r))).toBe(true);
    expect(rows().at(-1)).toBe(own());
    expect(one("ask-words", own())?.textContent).toBe("Type your own answer");
    // the head, then the text, then the rows
    const order = block()!.childNodes.map((n) => cls(n)[0]);
    expect(order).toEqual(["ask-head", "ask-text", "ask-rows"]);
  });

  it("Recommended only on the asker's pick (recommended 2: the second row)", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    expect(answerRows().map((r) => one("ask-pick", r)?.textContent ?? null)).toEqual([null, "Recommended", null]);
    expect(own()!.all().some((n) => cls(n).includes("ask-pick"))).toBe(false);
  });

  it("no pick: no row says Recommended", async () => {
    h.items[ID] = itemOf(ID, { recommended: null });
    await mount(<AskBlock id={ID} who="The Chief asks" seed={{ ...SEED, recommended: null }} text={TEXT} />);
    expect(byClass("ask-pick")).toHaveLength(0);
  });

  it("an approval of a Coordinator's: the shield with a check, Approval · HT Coordinator asks", async () => {
    h.items[ID] = itemOf(ID, { kind: "approval", title: "Merge HT-61 now?", answers: ["Merge it", "Wait for CI"], recommended: 1 });
    await mount(<AskBlock id={ID} who="HT Coordinator asks" seed={{ kind: "approval" }} />);
    expect(icon(one("ask-icon"))).toContain("lucide-shield-check");
    expect(one("ask-title")?.textContent).toBe("Merge HT-61 now?");
    expect(one("ask-who")?.textContent).toBe("Approval · HT Coordinator asks");
    // without a text of its own, the ask's (chatItem's bodyMd)
    expect(one("ask-text")?.textContent).toBe(TEXT);
    expect(answerRows().map((r) => [one("ask-n", r)?.textContent, one("ask-words", r)?.textContent, one("ask-pick", r)?.textContent ?? null]))
      .toEqual([["1", "Merge it", "Recommended"], ["2", "Wait for CI", null]]);
  });

  it("under Waiting for you: its cards from the links it was given, with Hide for later before ×", async () => {
    const hidden: string[] = [];
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} at={0} current
      links={[{ card: { id: "HT-61", title: "Export" }, pullRequest: { number: 316, title: "Export", added: 1, removed: 0, files: 1, url: "https://github.com/acme/hersir/pull/316", provider: "github" } }]}
      onHide={() => hidden.push(ID)} />);
    expect(byClass("item-chip").map((c) => c.textContent)).toEqual(["HT-61 · Export"]);
    expect(byClass("wf-pull-link").map((c) => c.textContent)).toEqual(["Pull request #316"]);
    expect(h.calls.some(([c]) => c === "get_task")).toBe(false);
    expect(block()!.getAttribute("data-waiting")).toBe("0");
    expect(block()!.getAttribute("aria-current")).toBe("true");
    const head = one("ask-head")!;
    expect(head.childNodes.filter((n) => n.nodeName === "BUTTON").map((n) => n.getAttribute("aria-label"))).toEqual(["Hide for later", "Dismiss Which database?"]);
    await click(head.childNodes.find((n) => n.getAttribute("aria-label") === "Hide for later"));
    expect(hidden).toEqual([ID]);
  });

  it("before chatItem answers (a Hersir from before HT-81): who asks as its title, the label under it, and still its rows", async () => {
    delete h.items[ID];
    await mount(<AskBlock id={ID} who="HT Coordinator asks" seed={{ kind: "question", answers: ["Yes", "No"], waiting: true }} text="Go on?" />);
    expect(one("ask-title")?.textContent).toBe("HT Coordinator asks");
    expect(one("ask-who")?.textContent).toBe("Question");
    expect(answerRows().map((r) => one("ask-words", r)?.textContent)).toEqual(["Yes", "No"]);
    expect(own()).toBeDefined();
  });
});

describe("a row sends that answer for that ask", () => {
  it("a click on row 2 sends SQLite through the chat's onAnswer; while it sends, that row says Sending… and the others wait", async () => {
    let done!: () => void;
    const gate = new Promise<void>((r) => { done = r; });
    const onAnswer = (id: string, text: string) => { h.answered.push([id, text]); return gate; };
    await mount(<AskContext.Provider value={{ onAnswer }}><AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} /></AskContext.Provider>);
    await click(answerRows()[1]);
    expect(h.answered).toEqual([[ID, "SQLite"]]);
    expect(sent()).toEqual([]);
    const [r1, r2, r3] = answerRows();
    expect(one("ask-words", r2)?.textContent).toBe("Sending…");
    expect(r2!.getAttribute("aria-busy")).toBe("true");
    expect(cls(r2!)).toContain("sending");
    expect([off(r1!), off(r2!), off(r3!), off(own()!)]).toEqual([true, false, true, true]);
    expect(off(dismiss()!)).toBe(true);
    // the other rows wait: a click on row 1 sends nothing, nor does a second click on row 2
    await click(r1);
    await click(r2);
    expect(h.answered).toEqual([[ID, "SQLite"]]);
    await act(async () => { done(); });
    await settle();
    // it returned, but the ask still waits (the chat hasn't said otherwise): the row still says Sending…
    expect(one("ask-words", answerRows()[1])?.textContent).toBe("Sending…");
    // the chat answers it: the block folds to the answer
    h.items[ID] = itemOf(ID, { waiting: false, answer: "SQLite", answeredAt: 5 });
    await write("chat_messages");
    expect(fold()?.textContent).toBe("You answered: SQLite");
    expect(rows()).toHaveLength(0);
  });

  it("without a chat around it (a Coordinator's own conversation), the answer goes in the chat with the Chief, naming the ask", async () => {
    await mount(<AskBlock id={ID} who="HT Coordinator asks" seed={SEED} text={TEXT} />);
    await click(answerRows()[0]);
    expect(h.calls.map(([c]) => c).filter((c) => c === "main_chat" || c === "send_chat")).toEqual(["main_chat", "send_chat"]);
    expect(sent()).toEqual([{ threadId: "c1", text: "Postgres", cli: null, files: [], answersItem: ID }]);
  });

  it("a send that fails says why in the block, and the rows work again", async () => {
    h.sendGate = Promise.reject(new Error("The Chief is offline"));
    h.sendGate.catch(() => {});
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    await click(answerRows()[0]);
    expect(one("wf-error")?.textContent).toBe("The Chief is offline");
    expect(one("wf-error")?.getAttribute("role")).toBe("alert");
    expect(answerRows().map((r) => one("ask-words", r)?.textContent)).toEqual(ANSWERS);
    expect(answerRows().some(off)).toBe(false);
  });

  it.each([["1", "Postgres"], ["2", "SQLite"], ["3", "Ask me later"]])("with the focus on a row, the key %s sends answer %s", async (k, answer) => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    expect(answerRows().map((r) => r.getAttribute("aria-keyshortcuts"))).toEqual(["1", "2", "3"]);
    const prevented = await key(answerRows()[0], k);
    expect(prevented).toBe(true);
    expect(sent()).toEqual([{ threadId: "c1", text: answer, cli: null, files: [], answersItem: ID }]);
  });

  it("the key works on any row of the block, Type your own answer too", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    await key(own(), "2");
    expect(sent().map((a) => (a as { text: string }).text)).toEqual(["SQLite"]);
  });

  it("a number without an answer, another key, or a key with Ctrl, Alt or Cmd sends nothing and leaves the key alone", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    const r = answerRows()[0];
    expect(await key(r, "4")).toBe(false);
    expect(await key(r, "0")).toBe(false);
    expect(await key(r, "a")).toBe(false);
    expect(await key(r, "Enter")).toBe(false);
    expect(await key(r, "1", { ctrlKey: true })).toBe(false);
    expect(await key(r, "2", { altKey: true })).toBe(false);
    expect(await key(r, "3", { metaKey: true })).toBe(false);
    expect(sent()).toEqual([]);
    expect(h.calls.some(([c]) => c === "main_chat")).toBe(false);
  });
});

describe("Dismiss and Type your own answer", () => {
  it("× dismisses the ask; while it does, the rows wait; then it folds to You dismissed it", async () => {
    let done!: () => void;
    h.dismissGate = new Promise<void>((r) => { done = () => r(); });
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    await click(dismiss());
    expect(h.calls.filter(([c]) => c === "dismiss_item")).toEqual([["dismiss_item", { id: ID }]]);
    expect(dismiss()!.getAttribute("aria-busy")).toBe("true");
    expect(rows().every(off)).toBe(true);
    await act(async () => { done(); });
    h.items[ID] = itemOf(ID, { waiting: false, dismissedAt: 9 });
    await write("chat_messages");
    expect(fold()?.textContent).toBe("You dismissed it");
    expect(sent()).toEqual([]);
  });

  it("Type your own answer opens the chat at the ask (#/chat?item=<id>) and asks for the cursor in the text box; nothing is sent", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    await click(own());
    expect(h.went).toEqual([{ page: "chat", item: ID }]);
    expect(h.events.map((e) => [e.type, e.detail])).toEqual([["hersir:focus-chat-box", ID]]);
    expect(sent()).toEqual([]);
    expect(h.calls.some(([c]) => c === "dismiss_item")).toBe(false);
  });
});

describe("the sheet above the text box (Claude's): the waiting ask of the main chat", () => {
  const sheet = (onAnswer = (id: string, text: string) => { h.answered.push([id, text]); return Promise.resolve(); }) =>
    mount(<><input className="the-box" aria-label="The text box" /><AskContext.Provider value={{ onAnswer }}><AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} sheet more={2} /></AskContext.Provider></>);

  it("is the block with the sheet's class, says how many more wait, and has its rows", async () => {
    await sheet();
    expect(cls(block()!)).toContain("ask-sheet");
    expect(one("ask-more")?.textContent).toBe("2 more waiting");
    expect(answerRows().map((r) => one("ask-words", r)?.textContent)).toEqual(ANSWERS);
  });

  it("has no text field of its own (T3 Code's): your own answer goes in the chat's text box", async () => {
    await sheet();
    expect(rows()).toHaveLength(3);
    expect(own()).toBeUndefined();
    expect(block()!.all().some((n) => n.nodeName === "INPUT")).toBe(false);
  });

  it("a number key outside the text box sends that answer; in the text box it only types", async () => {
    await sheet();
    await key(one("the-box"), "1");
    expect(h.answered).toEqual([]);
    await key(body, "2");
    expect(h.answered).toEqual([[ID, "SQLite"]]);
  });

  // T3 Code's ⌥1, as Ctrl+1 (Cmd+1 on macOS): Alt+1 to Alt+4 are the side panel's (ChatSide.tsx)
  it("Ctrl+1 to Ctrl+9 send that answer, also while you type in the text box; its rows show those keys", async () => {
    await sheet();
    expect(answerRows().map((r) => one("ask-n", r)?.textContent)).toEqual(["Ctrl+1", "Ctrl+2", "Ctrl+3"]);
    expect(answerRows()[0]!.getAttribute("aria-keyshortcuts")).toBe("Control+1 1");
    for (const mods of [{ altKey: true }, { metaKey: true }, { ctrlKey: true, shiftKey: true }, { ctrlKey: true, altKey: true }]) {
      expect(await key(one("the-box"), "1", mods), JSON.stringify(mods)).toBe(false);
    }
    expect(h.answered).toEqual([]);
    expect(await key(one("the-box"), "2", { ctrlKey: true })).toBe(true);
    expect(h.answered).toEqual([[ID, "SQLite"]]);
  });

  it("on macOS they are Cmd+1 to Cmd+9 (⌘1), and Ctrl+1 does nothing", async () => {
    const was = globalThis.navigator;
    vi.stubGlobal("navigator", { userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_0) AppleWebKit/605.1.15" });
    try {
      await sheet();
      expect(answerRows().map((r) => one("ask-n", r)?.textContent)).toEqual(["⌘1", "⌘2", "⌘3"]);
      expect(answerRows()[0]!.getAttribute("aria-keyshortcuts")).toBe("Meta+1 1");
      await key(one("the-box"), "1", { ctrlKey: true });
      expect(h.answered).toEqual([]);
      await key(one("the-box"), "1", { metaKey: true });
      expect(h.answered).toEqual([[ID, "Postgres"]]);
    } finally { vi.stubGlobal("navigator", was); }
  });

  it("in a terminal Ctrl+1 goes to the shell, not to the sheet", async () => {
    await mount(<><div className="xterm"><input className="term-in" aria-label="Terminal" /></div>
      <AskContext.Provider value={{ onAnswer: (id, text) => { h.answered.push([id, text]); return Promise.resolve(); } }}>
        <AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} sheet more={0} /></AskContext.Provider></>);
    expect(await key(one("term-in"), "1", { ctrlKey: true })).toBe(false);
    expect(h.answered).toEqual([]);
  });

  it("in the chat, a block's rows show the number alone: it works with the focus on a row", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    expect(answerRows().map((r) => one("ask-n", r)?.textContent)).toEqual(["1", "2", "3"]);
    expect(answerRows()[0]!.getAttribute("aria-keyshortcuts")).toBe("1");
  });

  it("the chevron folds it to its head, so the chat shows above it, and opens it again", async () => {
    await sheet();
    const toggle = one("ask-sheet-fold")!;
    expect(toggle.getAttribute("aria-expanded")).toBe("true");
    await click(toggle);
    expect(one("ask-text")).toBeUndefined();
    expect(rows()).toHaveLength(0);
    expect(one("ask-sheet-fold")!.getAttribute("aria-expanded")).toBe("false");
    // folded, the number keys send nothing
    await key(body, "1");
    expect(h.answered).toEqual([]);
    await click(one("ask-sheet-fold"));
    expect(answerRows()).toHaveLength(3);
  });

  it("in the chat, the ask the sheet holds is one line there that says so, with no rows", async () => {
    await mount(<AskContext.Provider value={{ docked: (id) => id === ID }}><AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} /></AskContext.Provider>);
    expect(cls(block()!)).toContain("docked");
    expect(block()!.textContent).toBe("Which database? · Waiting for your answer below");
    expect(rows()).toHaveLength(0);
  });
});

describe("once it no longer waits, one line that opens it again", () => {
  it("answered: You answered: Postgres, with no rows, no text and no Dismiss", async () => {
    h.items[ID] = itemOf(ID, { waiting: false, answer: "Postgres", answeredAt: 5 });
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    const b = block()!;
    expect(cls(b)).toContain("folded");
    expect(b.all().filter((n) => n.nodeName === "BUTTON")).toEqual([fold()]);
    expect(fold()!.getAttribute("aria-expanded")).toBe("false");
    expect(fold()!.textContent).toBe("You answered: Postgres");
    expect(rows()).toHaveLength(0);
    expect(one("ask-text")).toBeUndefined();
    expect(dismiss()).toBeUndefined();
  });

  it("dismissed: You dismissed it", async () => {
    h.items[ID] = itemOf(ID, { waiting: false, dismissedAt: 9 });
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    expect(fold()?.textContent).toBe("You dismissed it");
  });

  it("closed by the Coordinator that asked: Closed by HT Coordinator: It merged", async () => {
    h.items[ID] = itemOf(ID, { waiting: false, dismissedAt: 9, closed: { by: "HT Coordinator", reason: "It merged" } });
    await mount(<AskBlock id={ID} who="HT Coordinator asks" seed={SEED} />);
    expect(fold()?.textContent).toBe("Closed by HT Coordinator: It merged");
  });

  it("a click on the line opens it to read: the line on top, the head, the text and the rows, which send nothing; a click folds it again", async () => {
    h.items[ID] = itemOf(ID, { waiting: false, answer: "Postgres", answeredAt: 5 });
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    await click(fold());
    const b = block()!;
    expect(cls(b)).not.toContain("folded");
    expect(cls(b)).toContain("read");
    expect(fold()!.getAttribute("aria-expanded")).toBe("true");
    expect(fold()!.textContent).toBe("You answered: Postgres");
    expect(b.childNodes[0]).toBe(fold());
    expect(one("ask-title")?.textContent).toBe("Which database?");
    expect(one("ask-text")?.textContent).toBe(TEXT);
    expect(answerRows().map((r) => one("ask-words", r)?.textContent)).toEqual(ANSWERS);
    expect(answerRows().map((r) => one("ask-pick", r)?.textContent ?? null)).toEqual([null, "Recommended", null]);
    expect(answerRows().every(off)).toBe(true);
    expect(own()).toBeUndefined();
    expect(dismiss()).toBeUndefined();
    await click(answerRows()[0]);
    await key(answerRows()[0], "1");
    expect(sent()).toEqual([]);
    await click(fold());
    expect(cls(block()!)).toContain("folded");
    expect(rows()).toHaveLength(0);
  });

  it("opened to read, the answer you gave has its radio filled (picked) and the others don't", async () => {
    h.items[ID] = itemOf(ID, { waiting: false, answer: ANSWERS[1], answeredAt: 5 });
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    await click(fold());
    expect(answerRows().map((r) => cls(r).includes("picked"))).toEqual([false, true, false]);
    expect(answerRows().every((r) => one("ask-radio", r) !== undefined)).toBe(true);
  });

  it("from what it was given while chatItem can't answer (a Hersir from before HT-81): answered folds to You answered it", async () => {
    delete h.items[ID];
    await mount(<AskBlock id={ID} who="The Chief asks" seed={{ ...SEED, waiting: false, answeredAt: 5 }} text={TEXT} />);
    expect(fold()?.textContent).toBe("You answered it");
  });
});

describe("it reads its state again when the chat changes", () => {
  it("answered elsewhere: it waits, then a write to the chat folds it by itself; a write to the cards alone doesn't read it again", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} />);
    const reads = () => h.calls.filter(([c, a]) => c === "chat_item" && (a as { id: string }).id === ID).length;
    expect(reads()).toBe(1);
    expect(answerRows()).toHaveLength(3);
    h.items[ID] = itemOf(ID, { waiting: false, answer: "SQLite", answeredAt: 7 });
    await write("tasks");
    expect(reads()).toBe(1);
    expect(answerRows()).toHaveLength(3);
    await write("chat_messages");
    expect(reads()).toBe(2);
    expect(fold()?.textContent).toBe("You answered: SQLite");
  });

  it("closed by its asker while you look at it: it folds to Closed by …", async () => {
    await mount(<AskBlock id={ID} who="HT Coordinator asks" seed={SEED} />);
    expect(own()).toBeDefined();
    h.items[ID] = itemOf(ID, { waiting: false, dismissedAt: 9, closed: { by: "HT Coordinator", reason: "You merged HT-61, so this no longer matters" } });
    await write("chat_threads");
    expect(fold()?.textContent).toBe("Closed by HT Coordinator: You merged HT-61, so this no longer matters");
  });
});

describe("its text keeps an answer's room", () => {
  const MD = "**My pick:** Postgres, as the portal grows.\n\n**The other ways:**\n\n- SQLite: one file\n- Both: later\n\n**What I need:** your yes.";

  it("paragraphs, a list and bold labels stay paragraphs and a list in the answer's prose, inside the block", async () => {
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={MD} />);
    const prose = one("prose", one("ask-text"))!;
    expect(prose).toBeDefined();
    expect(prose.childNodes.filter((n) => n.nodeType === 1).map((n) => n.nodeName)).toEqual(["P", "P", "UL", "P"]);
    expect(prose.all().filter((n) => n.nodeName === "STRONG").map((n) => n.textContent)).toEqual(["My pick:", "The other ways:", "What I need:"]);
  });

  it("two paragraphs are two <p> in .ask-text .prose, also in the HTML Waiting for you draws, and not inside .waiting-block", () => {
    const w: Waiting = { id: `wf-${ID}`, kind: "question", title: "The Chief asks", text: "First paragraph.\n\nSecond paragraph.", answers: ["Yes", "No"], recommended: 1,
      since: 1, links: [] };
    const html = renderToStaticMarkup(<WaitingForYou list={[w]} step={0} onAnswer={async () => {}} />);
    expect(html).toContain('<section class="ask-block current"');
    expect(html).not.toContain("waiting-block");
    expect(html).toContain('<div class="ask-text"><div class="prose"><p>First paragraph.</p>\n<p>Second paragraph.</p></div></div>');
  });
});

// ---- the look, from the style sheets ----
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../styles/${path}`, import.meta.url), "utf8");
const css = read("components.css");
const tokens = read("tokens.css");
/** The style rules of a sheet: each selector of a list on its own, with its declarations (SideFigmaLook.test.ts's). */
function rules(text: string): { selector: string; decl: Map<string, string> }[] {
  const out: { selector: string; decl: Map<string, string> }[] = [];
  const flat = text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/@media[^{]*\{([\s\S]*?\})\s*\}/g, "$1");
  for (const m of flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const decl = new Map((m[2] ?? "").split(";").map((d) => d.split(":")).filter((d) => d.length > 1)
      .map(([k, ...v]) => [(k ?? "").trim(), v.join(":").trim().replace(/\s+/g, " ")] as [string, string]));
    for (const s of (m[1] ?? "").split(",")) out.push({ selector: s.trim().replace(/\s+/g, " "), decl });
  }
  return out;
}
const decl = (selector: string): Map<string, string> => {
  const found = rules(css).filter((r) => r.selector === selector);
  if (!found.length) throw new Error(`no ${selector} in components.css`);
  return new Map(found.flatMap((r) => [...r.decl]));
};
const pick = (d: Map<string, string>, ...keys: string[]) => Object.fromEntries(keys.map((k) => [k, d.get(k)]));
// the block's own rules (not HT-4's .ask-scrim and .ask-actions, the Ask dialog's)
const BLOCK = /\.ask-(block|head|icon|what|title|who|text|rows|row|n|words|pick|own|fold)\b/;

describe("the look (components.css)", () => {
  it("stands out as a card, like the text box (T3 Code's look): a faint outline, 14px corners and --raised", () => {
    expect(pick(decl(".ask-block"), "border", "border-radius", "background"))
      .toEqual({ border: "1px solid color-mix(in srgb, var(--text) 9%, transparent)", "border-radius": "var(--radius-xl)", background: "var(--raised)" });
    expect(decl(".ask-icon").get("color")).toBe("var(--text-2)");
  });

  it("in the sheet only the question's text scrolls: the head and the answers stay in sight, the sheet at most half the window", () => {
    expect(pick(decl(".chat-composer .ask-sheet"), "max-height", "overflow-y")).toEqual({ "max-height": "50vh", "overflow-y": "auto" });
    expect(decl(".chat-composer .ask-sheet > *").get("flex")).toBe("none");
    expect(pick(decl(".chat-composer .ask-sheet > .ask-text"), "flex", "min-height", "overflow-y")).toEqual({ flex: "0 1 auto", "min-height": "60px", "overflow-y": "auto" });
  });

  it("only today's tokens: every var() the block's rules use is in tokens.css", () => {
    const used = new Set(rules(css).filter((r) => BLOCK.test(r.selector)).flatMap((r) => [...r.decl.values()].flatMap((v) => [...v.matchAll(/var\((--[\w-]+)/g)].map((m) => m[1]!))));
    expect(used.size).toBeGreaterThan(5);
    for (const t of used) expect(new RegExp(`(^|\\s)${t}:`).test(tokens), t).toBe(true);
  });

  it("the rows: the full width, at least 36 high, a pointer, a hover look with --hover and a focus look; the key on the right", () => {
    expect(pick(decl(".ask-row"), "width", "min-height", "cursor")).toEqual({ width: "100%", "min-height": "36px", cursor: "pointer" });
    expect(decl(".ask-row:hover:not(:disabled)").get("background")).toContain("var(--hover)");
    expect(decl(".ask-row:focus-visible").get("outline")).toBe("2px solid var(--focus)");
    expect(pick(decl(".ask-n"), "min-width", "order")).toEqual({ "min-width": "20px", order: "1" });
  });

  it("its text keeps an answer's room: its prose as the chat's answer's, and no rule of the block takes a margin of its paragraphs, lists or labels", () => {
    for (const s of ["", " > :first-child", " > :last-child"]) {
      expect(Object.fromEntries(decl(`.ask-text .prose${s}`)), s).toEqual(Object.fromEntries(decl(`.chat-msg.agent .prose${s}`)));
    }
    const offending = rules(css).filter((r) => BLOCK.test(r.selector) && [...r.decl.keys()].some((k) => k.startsWith("margin")))
      // allowed: the prose's own first and last child (as the answer's), the links row's top, and the error line, which isn't the ask's text
      .filter((r) => !/^\.ask-text \.prose > :(first|last)-child$/.test(r.selector) && !/\.ask-what > \.wf-links$/.test(r.selector)
        && r.selector !== ".ask-block .wf-error");
    expect(offending.map((r) => r.selector)).toEqual([]);
    // .prose itself keeps the room between paragraphs and lists
    expect(decl(".prose p").get("margin")).toBe("8px 0");
    expect(decl(".prose ul").get("margin")).toBe("8px 0");
  });

  it("the old block's `.waiting-block p { margin: 0 }` is the only one of Waiting for you or an ask that takes it, and an ask is never inside .waiting-block", async () => {
    // `.ask p` is the Ask dialog's (`.ask-scrim > .ask`, HT-4), a class the block never has
    const zero = rules(css).filter((r) => /(^|\s)(p|ul|ol|li|strong|b)$/.test(r.selector) && r.decl.get("margin") === "0" && /waiting|ask|wf-/.test(r.selector));
    expect(zero.map((r) => r.selector)).toEqual([".ask p", ".waiting-block p"]);
    await mount(<AskBlock id={ID} who="The Chief asks" seed={SEED} text={TEXT} at={0} current={false} onHide={() => {}} />);
    expect(all().filter((n) => cls(n).includes("ask") || cls(n).includes("waiting-block"))).toEqual([]);
  });
});

// Chief questions (tickets/chief-questions.md): a line under an answer; several picks, ticked and then sent together; several
// questions, one at a time, sent together as a line each. What is sent is what the Chief hears (lib/asks answerText).
describe("Chief questions: lines under answers, several picks, several questions", () => {
  const onAnswer = (id: string, text: string) => { h.answered.push([id, text]); return Promise.resolve(); };
  const words = (r: FakeNode) => r.childNodes.find((n) => cls(n).includes("ask-words"));
  const label = (r: FakeNode) => words(r)?.childNodes.find((n) => n.nodeType === 3)?.nodeValue;
  const button = (name: string) => all().find((n) => n.nodeName === "BUTTON" && n.textContent === name);
  const ticked = () => answerRows().map((r) => r.getAttribute("aria-pressed") === "true");
  const asking = (questions: ChatItem["questions"]) => {
    h.items[ID] = itemOf(ID, { questions });
    return mount(<AskContext.Provider value={{ onAnswer }}><AskBlock id={ID} who="The Chief asks" seed={{ ...SEED, questions }} text={TEXT} /></AskContext.Provider>);
  };
  const DB = { question: "", recommended: 1, multiple: false, answers: [
    { label: "Postgres", description: "Runs beside the app" }, { label: "SQLite", description: "One file, no server" }, { label: "Ask me later" }] };

  it("a line under an answer, quieter, inside its words; an answer without one is as before; a click still sends the label", async () => {
    await asking([DB]);
    const [r1, r2, r3] = answerRows();
    expect([label(r1!), label(r2!), label(r3!)]).toEqual(ANSWERS);
    expect(one("ask-desc", r1)?.textContent).toBe("Runs beside the app");
    expect(one("ask-desc", r2)?.textContent).toBe("One file, no server");
    expect(one("ask-desc", r3)).toBeUndefined();
    expect(words(r3!)?.childNodes).toHaveLength(1);
    expect(one("ask-pick", r1)?.textContent).toBe("Recommended");
    await click(r2);
    expect(h.answered).toEqual([[ID, "SQLite"]]);
  });

  it("several picks: tick boxes; a click ticks or takes the tick back; Send 2 answers sends them joined by commas", async () => {
    await asking([{ ...DB, multiple: true }]);
    expect(cls(one("ask-rows")!)).toContain("several-picks");
    expect(cls(one("ask-radio", answerRows()[0])!)).toContain("ask-box");
    expect(ticked()).toEqual([false, false, false]);
    expect(off(button("Send 0 answers")!)).toBe(true);
    await click(answerRows()[2]);
    await click(answerRows()[0]);
    await click(answerRows()[1]);
    await click(answerRows()[1]);
    expect(ticked()).toEqual([true, false, true]);
    expect(icon(one("ask-radio", answerRows()[0]))).toContain("lucide-check");
    expect(h.answered).toEqual([]);
    await click(button("Send 2 answers"));
    expect(h.answered).toEqual([[ID, "Postgres, Ask me later"]]);
    // read again once answered: both picks are marked
    h.items[ID] = itemOf(ID, { questions: [{ ...DB, multiple: true }], waiting: false, answer: "Postgres, Ask me later", answeredAt: 5 });
    await write("chat_messages");
    await click(fold());
    expect(answerRows().map((r) => cls(r).includes("picked"))).toEqual([true, false, true]);
  });

  it("several questions: one at a time; a pick goes on, Back goes back with the pick kept, Send answers sends a line each", async () => {
    await asking([{ ...DB, question: "Which database?" },
      { question: "Which jobs run first?", recommended: null, multiple: true, answers: [{ label: "Import" }, { label: "Export" }, { label: "Mail" }] }]);
    expect(one("ask-step")?.textContent).toBe("Question 1 of 2");
    expect(one("ask-question")?.textContent).toBe("Question 1 of 2Which database?");
    expect(button("Next")).toBeDefined();
    expect(off(button("Next")!)).toBe(true);
    expect(button("Send answers")).toBeUndefined();
    await click(answerRows()[0]);
    expect(one("ask-step")?.textContent).toBe("Question 2 of 2");
    expect(answerRows().map(label)).toEqual(["Import", "Export", "Mail"]);
    expect(off(button("Send answers")!)).toBe(true);
    await click(button("Back"));
    expect(one("ask-step")?.textContent).toBe("Question 1 of 2");
    expect(ticked()).toEqual([true, false, false]);
    await click(button("Next"));
    await click(answerRows()[2]);
    await click(answerRows()[0]);
    expect(h.answered).toEqual([]);
    await click(button("Send answers"));
    expect(h.answered).toEqual([[ID, "Which database? Postgres\nWhich jobs run first? Import, Mail"]]);
  });

  it("previews: beside the rows, the one of the answer pointed at or focused, named; before that the recommended one", async () => {
    await asking([{ ...DB, recommended: 2, answers: [
      { label: "Postgres", preview: "`postgres://db`" }, { label: "SQLite", preview: "**One file**" }, { label: "Ask me later" }] }]);
    const pane = () => one("ask-preview");
    expect(one("ask-choose")?.childNodes.map((n) => cls(n)[0])).toEqual(["ask-rows", "ask-preview"]);
    expect(pane()?.getAttribute("aria-label")).toBe("Preview: SQLite");
    expect(one("ask-preview-of", pane())?.textContent).toBe("SQLite");
    expect(one("prose", pane())?.textContent).toBe("One file");
    await act(async () => { fire(answerRows()[0]!, "mouseover"); });
    expect(one("ask-preview-of", pane())?.textContent).toBe("Postgres");
    expect(one("prose", pane())?.textContent).toBe("postgres://db");
    await act(async () => { fire(answerRows()[2]!, "focusin"); });
    expect(one("ask-preview-of", pane())?.textContent).toBe("Ask me later");
    expect(one("prose", pane())).toBeUndefined();
    expect(pane()?.textContent).toBe("Ask me laterNo preview");
    // pointing at a row picks nothing; a click still sends its label
    expect(h.answered).toEqual([]);
    await click(answerRows()[0]);
    expect(h.answered).toEqual([[ID, "Postgres"]]);
  });

  it("previews: none in the ask, no pane; with several questions, each question's own, from its first one with a preview", async () => {
    await asking([DB]);
    expect(one("ask-choose")).toBeUndefined();
    expect(one("ask-preview")).toBeUndefined();
    await unmount();
    await asking([{ ...DB, question: "Which database?", recommended: null, answers: [{ label: "Postgres" }, { label: "SQLite", preview: "one file" }] },
      { question: "Which port?", answers: [{ label: "5432", preview: "the default" }, { label: "6543" }] }]);
    expect(one("ask-preview-of")?.textContent).toBe("SQLite");
    await act(async () => { fire(answerRows()[0]!, "mouseover"); });
    expect(one("ask-preview-of")?.textContent).toBe("Postgres");
    // the pointer on answer 2 as it is picked: question 2's answer 2 has no preview, and it starts again from its own
    await act(async () => { fire(answerRows()[1]!, "mouseover"); });
    await click(answerRows()[1]);
    expect(one("ask-step")?.textContent).toBe("Question 2 of 2");
    expect(one("ask-preview-of")?.textContent).toBe("5432");
    expect(one("prose", one("ask-preview"))?.textContent).toBe("the default");
  });

  it("in the sheet, Ctrl+2 (Cmd+2 on macOS) picks as a click does: it ticks, and sends nothing", async () => {
    h.items[ID] = itemOf(ID, { questions: [{ ...DB, multiple: true }] });
    await mount(<><input className="the-box" aria-label="The text box" /><AskContext.Provider value={{ onAnswer }}>
      <AskBlock id={ID} who="The Chief asks" seed={{ ...SEED, questions: [{ ...DB, multiple: true }] }} text={TEXT} sheet /></AskContext.Provider></>);
    await key(one("the-box"), "2", { ctrlKey: true, metaKey: true });
    await key(one("the-box"), "2", { ctrlKey: true });
    await key(one("the-box"), "2", { metaKey: true });
    expect(ticked()).toEqual([false, true, false]);
    expect(h.answered).toEqual([]);
  });
});
