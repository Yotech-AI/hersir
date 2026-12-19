// HT-152 QA (design/pwa-2/README.md, *The chat* 9; Figma Giz-AI W1 to W3): Waiting for you on a phone, a place of its own.
// - W1, the list (WaitingList): "3 things on PC" and a row per thing with the needs dot, who and which card, how long ago
//   and what it is; each row opens the thing (#/waiting/<id>). Nothing waits: "Nothing waits for you on PC", no rows.
// - W2, one thing open (WaitingItem): Back to the list and who asks in the top bar; the thing as HT-151's block: the Chief's
//   answers as buttons, Allow / Always allow / Deny, a card in Review as the card's block that opens its page.
// - Answering sends what the chat sends (the main chat's sendChat as the answer to the item; answerPermission), goes back
//   to the list (goBack), which drops it and says what was sent (W3); the Places bar's count drops it too.
// - A thing that no longer waits says so.
// React renders (react-dom/client) into the stand-in DOM of PhoneBlocks.test.tsx. The api is faked: each call is kept and
// answers what the test says; useWaiting answers the test's list.
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Task, Waiting } from "../../types";

// ---- a stand-in DOM, as much of it as React DOM uses (from pages/TasksWorkDotLive.test.tsx) ----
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
  scrollHeight = 0;
  clientHeight = 0;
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
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1, location: { hash: "#/chat" },
  addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; },
  matchMedia: () => ({ matches: true, addEventListener() {}, removeEventListener() {} }) };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
vi.stubGlobal("requestAnimationFrame", (f: () => void) => { f(); return 0; });
vi.stubGlobal("CustomEvent", class { constructor(public type: string, public init?: unknown) {} });
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

/** An event at `target`, through the listeners on the way as a browser calls them (capture down, then bubble up). */
function fire(target: FakeNode, type: string) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, shiftKey: false, ctrlKey: false, metaKey: false, altKey: false,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ").filter(Boolean);
const has = (n: FakeNode, c: string) => cls(n).includes(c);

// ---- the api, faked: every call kept; an answer the test didn't give never comes ----
const h = vi.hoisted(() => ({
  calls: [] as [string, unknown[]][],
  answers: {} as Record<string, (...a: unknown[]) => unknown>,
  back: [] as unknown[],
  list: null as Waiting[] | null,
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => {
      h.calls.push([k, a]);
      const f = h.answers[k];
      return f ? Promise.resolve().then(() => f(...a)) : new Promise(() => {});
    };
  }
  return out;
});
vi.mock("./usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => true, useVisualViewport: () => {} }));
vi.mock("../../lib/hosts", async (orig) => {
  const real = await orig<typeof import("../../lib/hosts")>();
  return { ...real, useWorkspace: () => ({ shown: { id: "pc", name: "PC" } }) as unknown as ReturnType<typeof real.useWorkspace> };
});
vi.mock("../MarkdownView", () => ({ MarkdownView: ({ md }: { md: string }) => md }));
vi.mock("../../lib/waiting", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useWaiting: (on: boolean) => (on ? h.list : []) }));
vi.mock("./back", async (orig) => ({ ...(await orig<Record<string, unknown>>()), goBack: (r: unknown) => { h.back.push(r); } }));

const { createRoot } = await import("react-dom/client");
const { WaitingList, WaitingItem } = await import("./PhoneWaiting");
const { PlacesBar } = await import("./PhoneShell");

// ---- drawing ----
let roots: { unmount: () => void }[] = [];
async function settle() { await act(async () => { for (let i = 0; i < 30; i++) await Promise.resolve(); }); }
async function draw(el: React.ReactNode): Promise<FakeNode> {
  const box = doc.createElement("div");
  body.appendChild(box);
  const root = createRoot(box as unknown as Element);
  roots.push(root);
  await act(async () => { root.render(el); });
  await settle();
  return box;
}
const find = (box: FakeNode, f: (n: FakeNode) => boolean) => box.all().filter((n) => n.nodeType === 1 && f(n));
const buttons = (box: FakeNode) => find(box, (n) => n.nodeName === "BUTTON");
const byText = (box: FakeNode, text: string) => buttons(box).find((b) => b.textContent === text);
const byClass = (box: FakeNode, c: string) => find(box, (n) => has(n, c));
async function tap(n: FakeNode) { await act(async () => { fire(n, "click"); }); await settle(); }
/** Each row of the list: its link, its dot, who and which card, how long ago and its text. */
const rows = (box: FakeNode) => byClass(box, "pw-row").map((r) => ({
  to: r.getAttribute("href"),
  dot: byClass(r, "status-dot")[0]?.getAttribute("data-status") ?? null,
  who: byClass(r, "pw-who")[0]?.textContent,
  ago: byClass(r, "pw-ago")[0]?.textContent,
  text: byClass(r, "pw-text")[0]?.textContent,
}));
const note = (box: FakeNode) => { const n = byClass(box, "pw-note")[0]!; return n.hasAttribute("hidden") ? null : n.textContent; };
/** The Places bar's Waiting: its name for screen readers, and its count with the needs dot, or null without one. */
const waitingPlace = (box: FakeNode) => {
  const a = find(box, (n) => n.getAttribute("data-place") === "waiting")[0]!;
  const count = byClass(a, "place-count")[0];
  return { name: a.getAttribute("aria-label"), count: count ? count.textContent : null, dot: count ? byClass(count, "status-dot")[0]?.getAttribute("data-status") : null };
};

afterEach(async () => {
  await act(async () => { for (const r of roots) r.unmount(); });
  roots = []; body.childNodes = []; h.calls = []; h.answers = {}; h.back = []; h.list = null;
});

const MIN = 60_000;
const ago = (m: number) => Date.now() - m * MIN;
// each test its own ids: what was answered on the phone stays left out for a while (answered.ts), across tests too
let n = 0;
const fresh = () => {
  n += 1;
  const question: Waiting = { id: `q${n}`, kind: "question", title: "The Chief asks", card: { id: "HT-129", title: "Design the PWA" },
    text: "Deploy **HT-129** now, or wait for QA?", answers: ["Deploy now", "Wait for QA"], since: ago(5), links: [] };
  const permission: Waiting = { id: `permission:run-${n}:req-1`, kind: "permission", title: "Frontend asks to run a command",
    card: { id: "HT-131", title: "The phone's blocks" }, commands: ["npm run build:web"], since: ago(60), links: [] };
  const review: Waiting = { id: `review:t${n}`, kind: "review", title: "billing has a card to review", card: { id: "HT-128", title: "Pick the PWA's icons" },
    since: ago(0), links: [] };
  return { question, permission, review };
};

describe("W1: Waiting for you, the list", () => {
  it("the count on PC and a row per thing: the needs dot, who · card, how long ago, what it is; each opens the thing", async () => {
    const { question, permission, review } = fresh();
    h.list = [question, permission, review];
    const box = await draw(<WaitingList ask host="PC" />);
    expect(byClass(box, "pw-count")[0]!.textContent).toBe("3 things on PC");
    expect(find(box, (x) => x.getAttribute("aria-label") === "Waiting for you" && x.nodeName === "UL")).toHaveLength(1);
    expect(rows(box)).toEqual([
      { to: `#/waiting/${question.id}`, dot: "needs", who: "The Chief asks · HT-129", ago: "5 min", text: "Deploy HT-129 now, or wait for QA?" },
      { to: `#/waiting/${encodeURIComponent(permission.id)}`, dot: "needs", who: "Frontend asks · HT-131", ago: "1 h", text: "Run npm run build:web in HT-131's worktree?" },
      { to: `#/waiting/${encodeURIComponent(review.id)}`, dot: "needs", who: "Ready for your review · HT-128", ago: "just now", text: "Pick the PWA's icons" },
    ]);
    expect(note(box)).toBeNull();
  });

  it("the newest at the bottom: the order the computer's Waiting for you gives", async () => {
    const a = fresh(), b = fresh();
    h.list = [a.permission, a.question, b.question];
    const box = await draw(<WaitingList ask host="PC" />);
    expect(rows(box).map((r) => r.to)).toEqual([a.permission, a.question, b.question].map((w) => `#/waiting/${encodeURIComponent(w.id)}`));
  });

  it("nothing waits: it says so, with no rows; not known yet, or the computer can't be asked: nothing yet", async () => {
    h.list = [];
    let box = await draw(<WaitingList ask host="PC" />);
    expect(byClass(box, "pw-count")[0]!.textContent).toBe("Nothing waits for you on PC");
    expect(rows(box)).toEqual([]);
    h.list = null;
    box = await draw(<WaitingList ask host="PC" />);
    expect(byClass(box, "pw-count")).toEqual([]);
    box = await draw(<WaitingList ask={false} host="PC" />);
    expect(byClass(box, "pw-count")).toEqual([]);
  });
});

describe("the Places bar: Waiting's count", () => {
  it("the count with the needs dot while things wait; none when nothing waits", async () => {
    const { question, permission } = fresh();
    h.list = [question, permission];
    expect(waitingPlace(await draw(<PlacesBar place="chat" ask />))).toEqual({ name: "Waiting for you: 2", count: "2", dot: "needs" });
    h.list = [];
    expect(waitingPlace(await draw(<PlacesBar place="chat" ask />)).count).toBeNull();
  });
});

describe("W2 and W3: one thing open, and answered", () => {
  it("the Chief's question: Back and who asks on top, its card and when, its answers as buttons", async () => {
    const { question } = fresh();
    h.list = [question];
    const box = await draw(<WaitingItem id={question.id} ask />);
    const top = find(box, (x) => x.nodeName === "HEADER")[0]!;
    expect(find(top, (x) => x.getAttribute("aria-label") === "Back")).toHaveLength(1);
    expect(top.textContent).toBe("The Chief asks");
    const block = byClass(box, "pb-ask")[0]!;
    expect(block.textContent).toContain("HT-129 · asked 5 min ago");
    expect(block.textContent).toContain("Deploy **HT-129** now, or wait for QA?");
    const group = find(box, (x) => x.getAttribute("aria-label") === "Answers")[0]!;
    expect(group.childNodes.map((b) => b.textContent)).toEqual(["Deploy now", "Wait for QA"]);
  });

  it("Back goes to the list", async () => {
    const { question } = fresh();
    h.list = [question];
    const box = await draw(<WaitingItem id={question.id} ask />);
    await tap(find(box, (x) => x.getAttribute("aria-label") === "Back")[0]!);
    expect(h.back).toEqual([{ page: "waiting" }]);
  });

  it("an answer sends what the chat sends, goes back to the list, which drops it and says what was sent; the count drops it", async () => {
    const { question, permission } = fresh();
    h.list = [question, permission];
    h.answers.mainChat = () => ({ id: "c1" });
    h.answers.sendChat = () => "c1";
    const box = await draw(<WaitingItem id={question.id} ask />);
    await tap(byText(box, "Wait for QA")!);
    // the chat's own way: the main chat, the answer's text, as the answer to the item
    expect(h.calls.filter(([k]) => k === "sendChat").map(([, a]) => a)).toEqual([["c1", "Wait for QA", null, [], question.id]]);
    expect(h.back).toEqual([{ page: "waiting" }]);
    // W3: the computer's list still has it until it is read again; the phone leaves it out at once
    const list = await draw(<WaitingList ask host="PC" />);
    expect(rows(list).map((r) => r.who)).toEqual(["Frontend asks · HT-131"]);
    expect(byClass(list, "pw-count")[0]!.textContent).toBe("1 thing on PC");
    expect(note(list)).toBe("Sent to the Chief: Wait for QA.");
    expect(waitingPlace(await draw(<PlacesBar place="waiting" ask />))).toEqual({ name: "Waiting for you: 1", count: "1", dot: "needs" });
  });

  it("a permission question: who, what and where, Allow / Always allow / Deny; Deny answers the run and the list drops it", async () => {
    const { question, permission } = fresh();
    h.list = [question, permission];
    h.answers.answerPermission = () => undefined;
    const box = await draw(<WaitingItem id={permission.id} ask />);
    expect(find(box, (x) => x.nodeName === "HEADER")[0]!.textContent).toBe("Frontend asks");
    const block = byClass(box, "pb-permission")[0]!;
    expect(block.textContent).toContain("HT-131 · asked 1 h ago");
    expect(block.textContent).toContain("npm run build:web");
    expect(block.textContent).toContain("In HT-131's worktree on PC");
    for (const b of ["Allow", "Always allow", "Deny"]) expect(byText(box, b), b).toBeTruthy();
    await tap(byText(box, "Deny")!);
    expect(h.calls.filter(([k]) => k === "answerPermission").map(([, a]) => a)).toEqual([[`run-${n}`, "req-1", "deny"]]);
    expect(h.back).toEqual([{ page: "waiting" }]);
    const list = await draw(<WaitingList ask host="PC" />);
    expect(rows(list).map((r) => r.who)).toEqual(["The Chief asks · HT-129"]);
    expect(note(list)).toBe("Denied: Frontend goes on without it.");
  });

  it("a card in Review: the card's block, which opens the card's page", async () => {
    const { review } = fresh();
    h.list = [review];
    h.answers.itemId = (_k: unknown, id: unknown) => `id-${String(id)}`;
    h.answers.getTask = () => ({ id: "t1", identifier: "HT-128", title: "Pick the PWA's icons", stateName: "Review", stateCategory: "started",
      hold: false, withLead: false } as unknown as Task);
    h.answers.pullRequestsFor = () => [];
    const box = await draw(<WaitingItem id={review.id} ask />);
    expect(find(box, (x) => x.nodeName === "HEADER")[0]!.textContent).toBe("Ready for your review");
    const card = byClass(box, "pb-card")[0]!;
    expect(card.getAttribute("href")).toBe("#/task/HT-128");
    expect(card.textContent).toContain("Pick the PWA's icons");
  });

  it("a thing that no longer waits says so", async () => {
    const { question } = fresh();
    h.list = [question];
    const box = await draw(<WaitingItem id="permission:gone:req-9" ask />);
    expect(byClass(box, "pw-gone")[0]!.textContent).toBe("This no longer waits for you.");
  });
});
