// HT-188 QA: a chat's background jobs on screen (ChatJobs.tsx), in the Chief's chat (ChatThread) and in a Coordinator's
// conversation (CoordinatorChatBody), as the window draws them:
// - an answer that is done with a job still running: no working line, no Stop beside Send, and one quiet row, "Background job:
//   Watch CI · 12 min", whose time counts up as the working line's, with Stop job; a message sent then is an ordinary one;
// - Stop job calls stop_chat_job with that thread and job, says "Stopping…" until the list no longer has it, and a call that
//   fails gives the button back and shows why as the chat's other errors;
// - two jobs give two rows; five give three and "and 2 more", which opens the rest;
// - each conversation shows its own thread's jobs; an older Hersir on the other computer (no chat_jobs: the call is refused, or
//   answers nothing) shows none and says nothing;
// - the job that wakes the chat: the row goes and the normal working line shows; the row's styles are neither teal nor gold.
// With a real Hersir behind it, in a browser, at a phone's width and wider: e2e/web/chat-jobs.spec.ts.
// React renders the real components into the stand-in DOM of WaitingHide.test.tsx (copied: there is no DOM library in the
// project). The api never answers, but for the jobs; useChat and the clock are stores the test changes.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChatJob, ChatMessage, CoordinatorState, Member } from "../../types";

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
  // a size, so the chat draws its messages (the virtual list draws what is in sight)
  offsetHeight = 600;
  offsetWidth = 760;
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

// ---- the backend as it is now ----
const MIN = 60_000;
const NOW = 1_797_069_600_000;
const h = vi.hoisted(() => ({
  /** What chat_jobs answers: a list, nothing (null), or an error's words. */
  jobs: [] as ChatJob[] | null | string,
  asked: 0,
  /** Each stop_chat_job: its thread and job. */
  stops: [] as [string, string][],
  /** What stop_chat_job does: its answer. */
  stop: (() => Promise.resolve()) as () => Promise<void>,
  changed: new Set<() => void>(),
  now: 0,
  chat: { messages: [] as unknown[], working: false, queue: [] as unknown[], step: null as unknown },
  subs: new Set<() => void>(),
  n: 0,
}));
vi.mock("../../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) out[k] = typeof v !== "function" ? v : () => new Promise(() => {});
  out.chatJobs = () => { h.asked++; return typeof h.jobs === "string" ? Promise.reject(h.jobs) : Promise.resolve(structuredClone(h.jobs)); };
  out.stopChatJob = (threadId: string, jobId: string) => { h.stops.push([threadId, jobId]); return h.stop(); };
  out.onChatChanged = (f: () => void) => { h.changed.add(f); return Promise.resolve(() => { h.changed.delete(f); }); };
  return out;
});
const store = async () => {
  const R = await import("react");
  return () => R.useSyncExternalStore((f: () => void) => { h.subs.add(f); return () => { h.subs.delete(f); }; }, () => h.n);
};
vi.mock("./useChat", async () => {
  const use = await store();
  return { useChat: () => { use(); return { ...h.chat, draft: "", tool: null, pending: [], error: null, setWorking: () => {}, reload: () => {}, hasEarlier: false,
    showEarlier: () => {}, loadingEarlier: false, linkedCards: null, held: null, loaded: true }; }, useChatLive: () => [] };
});
vi.mock("../../lib/windowFocus", async (orig) => {
  const use = await store();
  return { ...(await orig<Record<string, unknown>>()), useClock: () => { use(); return h.now; } };
});
vi.mock("../../lib/coordinators", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useCoordinators: () => COORDINATORS }));
vi.mock("../../lib/waiting", async (orig) => ({ ...(await orig<Record<string, unknown>>()), useWaiting: () => [], useWaitingItems: () => [],
  useWaitingRead: () => ({ list: [], read: [] }) }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: () => Promise.resolve() }));
vi.mock("../MarkdownEditor", () => ({ MarkdownEditor: () => null }));
vi.mock("../../lib/useDropZone", () => ({ useDropZone: () => false }));
vi.mock("../phone/usePhone", () => ({ PHONE_QUERY: "(max-width: 599px)", usePhoneLayout: () => false, useVisualViewport: () => {} }));
vi.mock("../../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../../lib/useData", () => ({ useData: () => ({ data: null, error: null, reload: () => {}, setData: () => {} }), onWrites: () => () => {} }));

const COORDINATORS: CoordinatorState[] = [
  { projectId: "p-ht", key: "HT", name: "HT Coordinator", threadId: "c-ht", state: "idle", working: false, handed: false },
  { projectId: "p-api", key: "API", name: "API Coordinator", threadId: "c-api", state: "idle", working: false, handed: false },
];
const { createRoot } = await import("react-dom/client");
const { ChatThread } = await import("./ChatThread");
const { CoordinatorChatBody } = await import("./CoordinatorChat");

const lead = { actorId: "lead", name: "Chief", kind: "agent", roleKey: "lead", handle: "lead", status: "active", isLead: false, allowedTools: [],
  chatEnabled: true } as Member;
const job = (jobId: string, o: Partial<ChatJob> = {}): ChatJob => ({ threadId: "main", jobId, what: `Watch ${jobId}`, startedAt: NOW - 12 * MIN, ...o });
const msg = (id: string, role: string, bodyMd: string): ChatMessage => ({ id, threadId: "main", role, authorName: role === "user" ? "You" : "Chief", bodyMd,
  runId: role === "user" ? null : `run-${id}`, createdAt: NOW - 13 * MIN, toolName: null, tool: null });
const DONE = [msg("u1", "user", "Watch CI for me"), msg("a1", "agent", "I watch it.")];

const MAIN = <ChatThread threadId="main" agent={lead} />;
const HT = <CoordinatorChatBody projectKey="HT" />;
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
const settle = () => act(async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); });
async function draw(el: React.ReactElement) {
  if (!root) {
    container = doc.createElement("div");
    body.appendChild(container);
    root = createRoot(container as unknown as HTMLElement);
  }
  await act(async () => { root!.render(el); });
  await settle();
}
/** The chat and the clock as they are now. */
const show = async (chat: Partial<typeof h.chat> = {}) => { await act(async () => { Object.assign(h.chat, chat); h.n++; for (const f of [...h.subs]) f(); }); await settle(); };
/** The backend's chat-changed, with the list as it is now. */
const changed = async (jobs: typeof h.jobs) => { h.jobs = jobs; await act(async () => { for (const f of [...h.changed]) f(); }); await settle(); };
const all = (c: string) => container.all().filter((n) => n.nodeType === 1 && cls(n).includes(c));
const buttons = (label: string) => container.all().filter((n) => n.nodeName === "BUTTON" && (n.textContent === label || n.getAttribute("aria-label") === label));
const click = async (n: FakeNode | undefined) => { expect(n, "the button to click").toBeTruthy(); await act(async () => { fire(n!, "click"); }); await settle(); };
/** The rows as a person reads them, without their button. */
const rows = () => all("chat-job-words").map((n) => n.textContent);

beforeEach(() => {
  Object.assign(h, { jobs: [], asked: 0, stops: [], stop: () => Promise.resolve(), now: NOW });
  h.chat = { messages: DONE, working: false, queue: [], step: null };
});
afterEach(async () => {
  await act(async () => { root?.unmount(); });
  container.parentNode?.removeChild(container);
  root = null;
});

describe.each([["the Chief's chat", MAIN, "main"], ["a Coordinator's conversation", HT, "c-ht"]])("a background job in %s", (_, el, threadId) => {
  const mine = (id: string, o: Partial<ChatJob> = {}) => job(id, { threadId, ...o });

  it("an answer that is done looks done: one row, no working line, no Stop beside Send, and the time counts up", async () => {
    h.jobs = [mine("CI")];
    await draw(el);
    expect(rows()).toEqual(["Background job: Watch CI · 12 min"]);
    expect(buttons("Stop job")).toHaveLength(1);
    expect(all("chat-working")).toEqual([]);
    expect(buttons("Stop")).toEqual([]);
    expect(buttons("Send")).toHaveLength(1);
    // as the working line's time: seconds first
    await changed([mine("CI", { startedAt: NOW - 58_000 })]);
    const read = [];
    for (const s of [0, 1, 2, 3]) { h.now = NOW + s * 1000; await show(); read.push(rows()[0]); }
    expect(read).toEqual(["58 s", "59 s", "1 min", "1 min 1 s"].map((t) => `Background job: Watch CI · ${t}`));
  });

  it("the row is in the conversation, after its messages; the whole text is its title; one without words says Background job", async () => {
    const long = `Watch ${"the checks of pull request 585 ".repeat(6)}`.trim();
    h.jobs = [mine("a", { what: long }), mine("b", { what: "" })];
    await draw(el);
    expect(rows()).toEqual([`Background job: ${long} · 12 min`, "Background job · 12 min"]);
    expect(all("chat-job-words")[0]!.getAttribute("title")).toBe(long);
    const order = container.all();
    const at = order.indexOf(all("chat-jobs")[0]!);
    expect(all("chat-group")).toHaveLength(2);
    for (const g of all("chat-group")) expect(order.indexOf(g)).toBeLessThan(at);
    expect(at).toBeLessThan(order.indexOf(buttons("Send")[0]!));
  });

  it("Stop job stops that job of that thread, says Stopping… until the list changes, and the row goes", async () => {
    h.jobs = [mine("CI"), mine("build")];
    await draw(el);
    await click(buttons("Stop job")[1]);
    expect(h.stops).toEqual([[threadId, "build"]]);
    // the call returned, the job is still listed: the button goes on saying so, and another click asks nothing
    const busy = container.all().filter((n) => n.nodeName === "BUTTON" && n.textContent.includes("Stopping…"));
    expect(busy).toHaveLength(1);
    await click(busy[0]);
    expect(h.stops).toHaveLength(1);
    expect(rows()).toHaveLength(2);
    expect(buttons("Stop job")).toHaveLength(1);
    await changed([mine("CI")]);
    expect(rows()).toEqual(["Background job: Watch CI · 12 min"]);
    expect(container.textContent).not.toContain("Stopping…");
    await changed([]);
    expect(all("chat-jobs")).toEqual([]);
  });

  it("a stop that fails gives the button back and says why in the red banner", async () => {
    h.jobs = [mine("CI")];
    h.stop = () => Promise.reject("The job didn't stop.");
    await draw(el);
    await click(buttons("Stop job")[0]);
    expect(buttons("Stop job")).toHaveLength(1);
    const alert = container.all().find((n) => n.getAttribute("role") === "alert");
    expect(alert?.textContent).toBe("The job didn't stop.");
    expect(cls(alert!)).toContain("bad");
  });

  it("two jobs give two rows; five give three and 'and 2 more', which opens the rest", async () => {
    h.jobs = ["a", "b"].map((id) => mine(id));
    await draw(el);
    expect(rows()).toHaveLength(2);
    expect(all("chat-jobs-more")).toEqual([]);
    await changed(["a", "b", "c", "d", "e"].map((id) => mine(id)));
    expect(rows()).toEqual(["a", "b", "c"].map((id) => `Background job: Watch ${id} · 12 min`));
    await click(buttons("and 2 more")[0]);
    expect(rows()).toHaveLength(5);
    await click(buttons("Show fewer")[0]);
    expect(rows()).toHaveLength(3);
  });

  it("shows its own thread's jobs only", async () => {
    h.jobs = [job("chiefs"), job("hts", { threadId: "c-ht" }), job("apis", { threadId: "c-api" })];
    await draw(el);
    expect(rows()).toEqual([`Background job: Watch ${threadId === "main" ? "chiefs" : "hts"} · 12 min`]);
  });

  it("a message sent while a job runs is an ordinary message with its working line, and the row stays", async () => {
    h.jobs = [mine("CI")];
    await draw(el);
    await show({ messages: [...DONE, msg("u2", "user", "How is it?")], working: true, step: { startedAt: NOW - 3000, step: "thinking", stepSince: NOW - 3000 } });
    expect(all("chat-working").map((n) => n.textContent)).toEqual(["Thinking · 3 s"]);
    expect(all("chat-queue")).toEqual([]);
    expect(rows()).toHaveLength(1);
  });

  it("the job that wakes the chat: its row goes and the new answer has the normal working line", async () => {
    h.jobs = [mine("CI")];
    await draw(el);
    expect(all("chat-working")).toEqual([]);
    Object.assign(h.chat, { working: true, step: { startedAt: NOW - 2000, step: "writing", stepSince: NOW - 2000 } });
    await changed([]);
    await show();
    expect(all("chat-job")).toEqual([]);
    expect(all("chat-working").map((n) => n.textContent)).toEqual(["Writing · 2 s"]);
  });

  it("a computer on an older Hersir, without chat_jobs, shows nothing and no error", async () => {
    for (const answer of ["Hersir on PC doesn't know chat_jobs.", null]) {
      h.jobs = answer;
      await draw(el);
      await changed(answer);
      expect(h.asked).toBeGreaterThan(0);
      expect(all("chat-jobs")).toEqual([]);
      expect(container.all().filter((n) => n.getAttribute("role") === "alert")).toEqual([]);
    }
  });
});

describe("the row's look", async () => {
  // read from disk (vitest hands a .css import back empty); node:fs through a computed specifier, as StepWords.test.tsx does
  const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
  const css = (f: string): string => fs.readFileSync(new URL(f, import.meta.url), "utf8");
  const rules = (f: string) => [...css(f).replace(/\/\*[\s\S]*?\*\//g, "").matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter((m) => m[1]!.includes(".chat-job")).map((m) => m[0]);

  it("is muted: --text-3, neither teal nor gold, here and on a phone; what the job is is cut, its time and button aren't", () => {
    const own = rules("../../styles/components.css"), phone = rules("../../web/web.css");
    expect(own.length).toBeGreaterThan(5);
    expect(phone.length).toBeGreaterThan(2);
    for (const r of [...own, ...phone]) expect(r).not.toMatch(/--live|--needs|teal|gold/);
    expect(own.find((r) => /\.chat-jobs \{/.test(r))).toContain("color: var(--text-3)");
    expect(own.find((r) => /\.chat-job-what \{/.test(r))).toMatch(/text-overflow: ellipsis; white-space: nowrap/);
    expect(own.find((r) => /\.chat-job-time \{/.test(r))).toContain("flex: none");
    expect(phone.find((r) => /\.chat-job \.btn \{/.test(r))).toContain("height: var(--tap)");
  });
});
