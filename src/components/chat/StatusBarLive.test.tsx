// HT-25 QA: the status bar on top of the chat as the window runs it. The real StatusBar, src/api.ts and lib/useData.ts render
// with React itself (react-dom/client) into a small stand-in DOM, as in pages/WriteReloads.test.tsx: there is no DOM library
// in the project. Only Tauri is faked: `invoke` answers status_bar with what the backend has now, and `listen` keeps the
// listeners so the test sends `rows-changed` as the backend does: a run's start sends "runs", its end "tasks"
// (src-tauri/src/runs.rs; src-tauri/tests/it/ht25_status_bar_test.rs checks the backend's side).
// - A run that starts and ends changes the chip without a reload: the same bar reads status_bar again, nothing else.
// - It measures its chips (each chip's width here: 7 px a character and 20 px around) and shows what fits in its room: at
//   a 900 px wide window the sheet's many projects fold their idle ones into "+5 idle", and what shows fits.
// - The list getting shorter (a project done or archived) draws the bar again without an error.
// - HT-36: beside a project that runs or waits, idle ones never get a chip: they are always in "+N idle", also with room.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ProjectStatus } from "../../types";

// ---- a stand-in DOM, as much of it as React DOM and the bar use (from pages/WriteReloads.test.tsx) ----
const HTML = "http://www.w3.org/1999/xhtml";
/** The room the bar has: the `.sb-room`'s width. */
let room = 2000;
class FakeNode {
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, ((e: unknown) => void)[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  nodeValue: string | null = null;
  dataset: Record<string, string> = {};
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
  get className() { return this.attrs.get("class") ?? ""; }
  set className(v: string) { this.attrs.set("class", v); }
  has(cls: string) { return this.className.split(/\s+/).includes(cls); }
  get clientWidth() { return this.has("sb-room") ? room : 0; }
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
  addEventListener(type: string, f: (e: unknown) => void) { this.listeners.set(type, [...(this.listeners.get(type) ?? []), f]); }
  removeEventListener(type: string, f: (e: unknown) => void) { this.listeners.set(type, (this.listeners.get(type) ?? []).filter((x) => x !== f)); }
  contains(n: FakeNode | null) { for (let x = n; x; x = x.parentNode) if (x === this) return true; return false; }
  /** A chip is as wide as its text: 7 px a character and 20 px of padding, dot and line. */
  getBoundingClientRect() {
    const width = this.has("sb-chip") ? this.textContent.length * 7 + 20 : 0;
    return { top: 0, left: 0, right: width, bottom: 0, width, height: 0 };
  }
  /** "a > b" and "a": by class names only, as the bar asks. */
  querySelectorAll(sel: string): FakeNode[] {
    const [outer, inner] = sel.split(">").map((s) => s.trim().replace(/^\./, ""));
    const all = this.all().slice(1);
    return inner === undefined ? all.filter((n) => n.has(outer)) : all.filter((n) => n.has(inner) && n.parentNode?.has(outer));
  }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
const win = {
  document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1, innerWidth: 900, innerHeight: 800, location: { hash: "#/chat" },
  Node: { [Symbol.hasInstance]: (x: unknown) => x instanceof FakeNode },
  HTMLElement: { [Symbol.hasInstance]: (x: unknown) => (x as FakeNode | null)?.nodeType === 1 },
  getComputedStyle: () => ({ getPropertyValue: () => "" }),
  addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; },
};
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

// ---- Tauri, faked: the backend's calls and its events ----
const h = vi.hoisted(() => ({
  calls: [] as string[],
  /** What status_bar answers now. */
  bar: [] as unknown[],
  events: new Map<string, Set<(e: { payload: unknown }) => void>>(),
}));
vi.mock("@tauri-apps/api/core", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  invoke: (cmd: string) => { h.calls.push(cmd); return Promise.resolve(cmd === "status_bar" ? structuredClone(h.bar) : null); },
}));
vi.mock("@tauri-apps/api/event", async (orig) => ({
  ...(await orig<Record<string, unknown>>()),
  listen: (name: string, f: (e: { payload: unknown }) => void) => {
    const set = h.events.get(name) ?? new Set();
    h.events.set(name, set);
    set.add(f);
    return Promise.resolve(() => { set.delete(f); });
  },
}));
let frames = new Map<number, (t: number) => void>();
let nextFrame = 1;
vi.stubGlobal("requestAnimationFrame", (f: (t: number) => void) => { const id = nextFrame++; frames.set(id, f); return id; });
vi.stubGlobal("cancelAnimationFrame", (id: number) => { frames.delete(id); });
function runFrame() { const due = frames; frames = new Map(); for (const f of due.values()) f(0); }

const { createRoot } = await import("react-dom/client");
const { StatusBar } = await import("./StatusBar");
const { fit, isRunning } = await import("../../lib/statusBar");

const MIN = 60_000;
const chip = (name: string, state: ProjectStatus["state"], more: Partial<ProjectStatus> = {}): ProjectStatus => ({
  project: { id: `p-${name}`, name }, state, activeCards: 0, waiting: 0, ...more,
});
const working = (name: string, cards: number, minutes: number): ProjectStatus => chip(name, "working", { cliKind: "claude_code", account: "Claude Code",
  model: "claude-opus-5-5", effort: "high", sinceMs: Date.now() - minutes * MIN - 5_000, activeCards: cards });

let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
let errors: unknown[] = [];
async function settle() {
  await act(async () => { for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0)); });
}
async function mount(compact = false, onOpen?: (projectId: string | null) => void) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement, { onUncaughtError: (e) => { errors.push(e); }, onCaughtError: (e) => { errors.push(e); } });
  await act(async () => { root!.render(<StatusBar compact={compact} onOpen={onOpen} />); });
  await settle();
}
/** What the backend sends after a write to `table`, a frame, and every answer in. */
async function write(table: string) {
  await act(async () => { for (const f of [...(h.events.get("rows-changed") ?? [])]) f({ payload: { table } }); });
  await settle();
  await act(async () => { runFrame(); });
  await settle();
}
const bar = () => container.all().find((n) => n.has("status-bar"))!;
/** The chips on show, as a person reads them. */
const shown = () => bar().childNodes.map((c) => c.childNodes.map((x) => x.textContent).filter(Boolean).join(" · "));
const kinds = () => bar().childNodes.map((c) => c.className.replace(/^sb-chip ?/, ""));
const widths = () => bar().childNodes.reduce((a, c) => a + c.getBoundingClientRect().width, 0);

beforeEach(() => {
  h.calls = [];
  room = 2000;
  errors = [];
  frames = new Map();
});
afterEach(async () => {
  await act(async () => { root?.unmount(); });
  root = null;
  body.removeChild(container);
});

describe("a run that starts and ends", () => {
  it("changes its chip without a reload: the bar reads status_bar again on the notices a run sends", async () => {
    h.bar = [chip("shop-web", "idle"), chip("website", "idle")];
    await mount();
    expect(shown()).toEqual(["2 projects · all idle"]);

    // a run starts on shop-web: the backend sends "runs"
    h.bar = [working("shop-web", 1, 0), chip("website", "idle")];
    h.calls = [];
    await write("runs");
    expect(h.calls).toEqual(["status_bar"]);
    expect(shown()).toEqual(["shop-web · 1 min · 1 card", "+1 idle"]);
    expect(kinds()).toEqual(["working", "sb-fold"]);

    // a second card starts
    h.bar = [working("shop-web", 2, 3), chip("website", "idle")];
    await write("runs");
    expect(shown()[0]).toBe("shop-web · 3 min · 2 cards");

    // both end: the backend sends "tasks"
    h.bar = [chip("shop-web", "idle"), chip("website", "idle")];
    h.calls = [];
    await write("tasks");
    expect(h.calls).toEqual(["status_bar"]);
    expect(shown()).toEqual(["2 projects · all idle"]);
    expect(container.all().filter((n) => n.has("sb-room")), "one bar, drawn again in place on the same page").toHaveLength(1);
    expect(errors).toEqual([]);
  });

  // HT-36: the project leaves "+N idle" for a chip of its own when its run starts, and goes back when it ends
  it("beside a busy project: leaves '+2 idle' for a chip of its own, then goes back into the fold, without a reload", async () => {
    const opened: (string | null)[] = [];
    h.bar = [chip("shop-api", "review", { waiting: 2 }), chip("blog", "idle"), chip("docs", "idle")];
    await mount(false, (id) => opened.push(id));
    expect(shown()).toEqual(["shop-api · 2 to review", "+2 idle"]);
    expect(bar().childNodes.at(-1)!.getAttribute("title")).toBe("blog: idle\ndocs: idle");

    // a run starts on blog: working comes before review in the bar's order
    h.bar = [working("blog", 1, 0), chip("shop-api", "review", { waiting: 2 }), chip("docs", "idle")];
    h.calls = [];
    await write("runs");
    expect(h.calls).toEqual(["status_bar"]);
    expect(shown()).toEqual(["blog · 1 min · 1 card", "shop-api · 2 to review", "+1 idle"]);
    expect(kinds()).toEqual(["working", "review", "sb-fold"]);
    expect(bar().childNodes.at(-1)!.getAttribute("title"), "blog left the fold").toBe("docs: idle");

    // the run ends and nothing waits in blog: back into the fold
    h.bar = [chip("shop-api", "review", { waiting: 2 }), chip("blog", "idle"), chip("docs", "idle")];
    h.calls = [];
    await write("tasks");
    expect(h.calls).toEqual(["status_bar"]);
    expect(shown()).toEqual(["shop-api · 2 to review", "+2 idle"]);
    expect(kinds()).toEqual(["review", "sb-fold"]);
    expect(bar().childNodes.at(-1)!.getAttribute("title")).toBe("blog: idle\ndocs: idle");
    await act(async () => { clickOn(bar().childNodes.at(-1)!); });
    expect(opened, "the fold chip still opens the Projects tab").toEqual([null]);
    expect(container.all().filter((n) => n.has("sb-room")), "one bar, drawn again in place").toHaveLength(1);
    expect(errors).toEqual([]);
  });

  it("is read again when the Chief asks something or a card goes on hold, not on a write it doesn't show", async () => {
    h.bar = [working("shop-web", 1, 2)];
    await mount();
    h.calls = [];
    h.bar = [chip("shop-web", "asks", { waiting: 1, activeCards: 1 })];
    await write("chat_messages");
    expect(h.calls).toEqual(["status_bar"]);
    expect(shown()).toEqual(["shop-web · asks"]);
    h.calls = [];
    await write("comments");
    expect(h.calls, "a comment changes nothing on the bar").toEqual([]);
  });
});

describe("what fits", () => {
  // the sheet's "Many projects: idle ones fold": four that do something, five idle
  const many = () => [chip("website", "asks", { waiting: 1 }), working("shop-web", 3, 10), working("hersir", 1, 120), chip("shop-api", "review", { waiting: 2 }),
    ...["blog", "docs", "shop-admin", "mail", "infra"].map((n) => chip(n, "idle"))];

  it("folds the idle ones into '+5 idle' when only those don't fit, and what shows fits its room", async () => {
    // here the four busy chips in full take 577 px (801 px with the CLI and model before HT-66), the idle ones 429 px more
    room = 900;
    h.bar = many();
    await mount();
    await settle();
    expect(shown()).toEqual(["website · asks", "shop-web · 10 min · 3 cards", "hersir · 2 h · 1 card",
      "shop-api · 2 to review", "+5 idle"]);
    expect(widths()).toBeLessThanOrEqual(room - 4);
    expect(bar().childNodes.at(-1)!.getAttribute("title"), "the folded ones are named in its title").toBe(
      "blog: idle\ndocs: idle\nshop-admin: idle\nmail: idle\ninfra: idle");
    expect(errors).toEqual([]);
  });

  it("at a 900 px wide window goes to names and counts, the idle ones in '+5 idle', and what shows fits its room", async () => {
    // a 900 px window: the top bar's free room for the bar, beside the menu button, Chat, the Chief's chip, its settings and Open
    room = 520;
    h.bar = many();
    await mount();
    await settle();
    expect(shown()).toEqual(["website · 1", "shop-web · 3", "hersir · 1", "shop-api · 2", "+5 idle"]);
    expect(widths()).toBeLessThanOrEqual(room - 4);
    expect(errors).toEqual([]);
  });

  it("in less room folds the last busy ones into '+N more'", async () => {
    room = 300;
    h.bar = many();
    await mount();
    await settle();
    expect(shown()).toEqual(["website · 1", "shop-web · 3", "+7 more"]);
    expect(shown()[0], "the project that asks stays first").toBe("website · 1");
    expect(widths()).toBeLessThanOrEqual(room - 4);
    expect(bar().all().some((n) => n.has("sb-model")), "compact: no model").toBe(false);
  });

  it("with room for all chips shows the busy ones in full and still folds the idle ones into '+5 idle' (HT-36)", async () => {
    room = 2000;
    h.bar = many();
    await mount();
    expect(shown()).toEqual(["website · asks", "shop-web · 10 min · 3 cards", "hersir · 2 h · 1 card",
      "shop-api · 2 to review", "+5 idle"]);
    expect(kinds()).not.toContain("idle");
  });

  it("one working, one in review and three idle, at a 1600 px wide window: the two chips in full and '+3 idle', no idle chip", async () => {
    // a 1600 px window: the 900 px window's 520 px and 700 px more
    room = 1220;
    h.bar = [working("shop-web", 3, 10), chip("shop-api", "review", { waiting: 2 }), ...["blog", "docs", "mail"].map((n) => chip(n, "idle"))];
    await mount();
    await settle();
    expect(shown()).toEqual(["shop-web · 10 min · 3 cards", "shop-api · 2 to review", "+3 idle"]);
    expect(kinds()).toEqual(["working", "review", "sb-fold"]);
    expect(bar().childNodes.at(-1)!.getAttribute("title"), "the idle ones named in its title").toBe("blog: idle\ndocs: idle\nmail: idle");
    expect(errors).toEqual([]);
  });

  it("at a 900 px wide window with many busy projects goes compact and folds the last ones into '+N more', idle ones counted in", async () => {
    room = 520;
    h.bar = [chip("website", "asks", { waiting: 1 }), chip("billing", "hold", { waiting: 1 }), working("shop-web", 3, 10), working("hersir", 1, 120),
      working("mobile", 2, 30), chip("crm", "testing", { sinceMs: Date.now() - 5 * MIN, activeCards: 1 }), chip("shop-api", "review", { waiting: 2 }),
      chip("wiki", "review", { waiting: 1 }), ...["blog", "docs", "mail"].map((n) => chip(n, "idle"))];
    await mount();
    await settle();
    expect(shown()).toEqual(["website · 1", "billing · 1", "shop-web · 3", "hersir · 1", "mobile · 2", "crm · 1", "+5 more"]);
    expect(kinds()).toEqual(["asks", "hold", "working", "working", "working", "testing", "sb-fold"]);
    expect(bar().childNodes.at(-1)!.getAttribute("title"), "the busy ones and the idle ones it folds")
      .toBe("shop-api: 2 to review\nwiki: 1 to review\nblog: idle\ndocs: idle\nmail: idle");
    expect(widths(), "nothing overlaps: what shows fits its room").toBeLessThanOrEqual(room - 4);
    expect(bar().all().some((n) => n.has("sb-model")), "compact: no model").toBe(false);
    expect(errors).toEqual([]);
  });

  it("with the side panel open shows names and counts only, the idle ones in '+5 idle'", async () => {
    room = 2000;
    h.bar = many();
    await mount(true);
    expect(shown()).toEqual(["website · 1", "shop-web · 3", "hersir · 1", "shop-api · 2", "+5 idle"]);
  });

  it("a window resized between 900 and 1600 px: measures again, never an idle chip, and what shows fits", async () => {
    const observers: (() => void)[] = [];
    const g = globalThis as { ResizeObserver?: unknown };
    g.ResizeObserver = class { constructor(readonly f: () => void) { observers.push(f); } observe() {} disconnect() {} };
    try {
      room = 1220;
      h.bar = many();
      await mount();
      const FULL = ["website · asks", "shop-web · 10 min · 3 cards", "hersir · 2 h · 1 card",
        "shop-api · 2 to review", "+5 idle"];
      expect(shown()).toEqual(FULL);
      const resize = async (w: number) => {
        room = w;
        await act(async () => { for (const f of observers) f(); });
        await settle();
        expect(widths(), `${w} px`).toBeLessThanOrEqual(room - 4);
        expect(kinds(), `${w} px: no idle chip`).not.toContain("idle");
        return shown();
      };
      expect(await resize(520)).toEqual(["website · 1", "shop-web · 3", "hersir · 1", "shop-api · 2", "+5 idle"]);
      expect(await resize(300)).toEqual(["website · 1", "shop-web · 3", "+7 more"]);
      expect(await resize(900)).toEqual(FULL);
      for (let w = 520; w <= 1220; w += 50) {
        const now = await resize(w);
        expect(now.at(-1), `${w} px`).toBe("+5 idle");
        expect(now, `${w} px`).toHaveLength(5);
      }
      expect(observers.length, "it watched the room").toBeGreaterThan(0);
      expect(errors).toEqual([]);
    } finally {
      delete g.ResizeObserver;
    }
  });
});

// HT-66 QA: a chip is its dot, its name, and its time and cards: the CLI's letter ("C") and "Opus 5.5 · High" are gone, 16
// characters a running chip, 112 px here. The bar measures the chips as they show, so at the same width more of them show
// in full beside "+N idle" than before: each test checks the bar now, and what fit() made of the same chips with those 16
// characters more.
describe("shorter chips (HT-66)", () => {
  const BEFORE = ("C" + "Opus 5.5 · High").length * 7;
  /** Each chip's width in full, as the bar measured it out of sight. */
  const measured = (form: "sb-full" | "sb-small") => container.all().find((n) => n.has(form))!.childNodes.map((c) => c.getBoundingClientRect().width);
  const foldW = () => container.all().find((n) => n.has("sb-fold-w"))!.childNodes[0].getBoundingClientRect().width;
  /** What the bar made of the same chips with the CLI's letter and the model on the running ones, as before HT-66. */
  const before = (list: ProjectStatus[], room: number) => fit(list, measured("sb-full").map((w, i) => w + (isRunning(list[i]) ? BEFORE : 0)),
    measured("sb-small"), foldW(), room, false);
  const four = () => [working("shop-web", 3, 10), working("hersir", 1, 120), working("mobile", 2, 30), working("crm", 1, 5), chip("blog", "idle"), chip("docs", "idle")];

  it("at a 900 px room four running projects show in full beside '+2 idle', where with the CLI and model they went to names and counts", async () => {
    room = 900;
    h.bar = four();
    await mount();
    await settle();
    expect(shown()).toEqual(["shop-web · 10 min · 3 cards", "hersir · 2 h · 1 card", "mobile · 30 min · 2 cards", "crm · 5 min · 1 card", "+2 idle"]);
    expect(widths(), "what shows fits its room").toBeLessThanOrEqual(room - 4);
    expect(bar().all().some((n) => n.has("sb-cli") || n.has("sb-model")), "no CLI letter, model or effort").toBe(false);
    expect(before(four(), room - 4), "before HT-66, at the same width").toEqual({ shown: [0, 1, 2, 3], compact: true, fold: { n: 2, idle: true } });
    expect(errors).toEqual([]);
  });

  it("at a 1220 px room (a 1600 px window) six running projects show in full beside '+2 idle', where before they went compact", async () => {
    room = 1220;
    const six = () => [...four().slice(0, 4), working("billing", 1, 45), working("wiki", 2, 3), chip("blog", "idle"), chip("docs", "idle")];
    h.bar = six();
    await mount();
    await settle();
    expect(shown()).toEqual(["shop-web · 10 min · 3 cards", "hersir · 2 h · 1 card", "mobile · 30 min · 2 cards", "crm · 5 min · 1 card",
      "billing · 45 min · 1 card", "wiki · 3 min · 2 cards", "+2 idle"]);
    expect(widths()).toBeLessThanOrEqual(room - 4);
    expect(before(six(), room - 4).compact, "before HT-66, at the same width").toBe(true);
    expect(errors).toEqual([]);
  });

  it("with the side-panel button at the end: the sheet's four busy chips in full at a 700 px room, and they still fit beside it", async () => {
    // the sheet's many projects: 577 px in full with the "+N more" chip's 69 px and the button's 37 px, 801 px before HT-66
    room = 700;
    const sheet = [chip("website", "asks", { waiting: 1 }), working("shop-web", 3, 10), working("hersir", 1, 120), chip("shop-api", "review", { waiting: 2 }),
      ...["blog", "docs", "shop-admin", "mail", "infra"].map((n) => chip(n, "idle"))];
    h.bar = sheet;
    await mount();
    await act(async () => { root!.render(<StatusBar end={<button type="button" className="sb-panel">P</button>} />); });
    await settle();
    expect(shown()).toEqual(["website · asks", "shop-web · 10 min · 3 cards", "hersir · 2 h · 1 card", "shop-api · 2 to review", "+5 idle", "P"]);
    expect(kinds().at(-1), "the button stays at the bar's end").toBe("sb-panel");
    expect(widths() + 37, "the chips and the button fit the room").toBeLessThanOrEqual(room - 4);
    expect(before(sheet, room - 4 - 37).compact, "before HT-66, at the same width").toBe(true);
    expect(errors).toEqual([]);
  });

  it("a run's model or CLI that changes alone leaves the chip as it was", async () => {
    room = 900;
    h.bar = [working("shop-web", 3, 10), chip("blog", "idle")];
    await mount();
    expect(shown()).toEqual(["shop-web · 10 min · 3 cards", "+1 idle"]);
    h.bar = [{ ...working("shop-web", 3, 10), cliKind: "codex", account: "Codex", model: "gpt-5-codex", effort: "medium" }, chip("blog", "idle")];
    await write("runs");
    expect(shown()).toEqual(["shop-web · 10 min · 3 cards", "+1 idle"]);
    expect(bar().childNodes[0].getAttribute("title"), "its title follows the new run").toBe("shop-web: working, Codex, gpt-5-codex · Medium, 10 min · 3 cards");
    expect(errors).toEqual([]);
  });
});

describe("a project that goes away", () => {
  it("draws the bar again with one chip fewer, without an error", async () => {
    h.bar = [working("shop-web", 1, 2), chip("shop-api", "review", { waiting: 2 }), chip("website", "idle")];
    await mount();
    expect(shown()).toHaveLength(3);
    // website is marked done: the bar has one chip fewer
    h.bar = [working("shop-web", 1, 2), chip("shop-api", "review", { waiting: 2 })];
    await write("projects");
    expect(errors.map(String)).toEqual([]);
    expect(shown()).toEqual(["shop-web · 2 min · 1 card", "shop-api · 2 to review"]);
  });
});

// HT-25 QA, second round: the bar measures again for each new list, also while it is folded, and the side panel's switch
// measures again too. Widths as above: 7 px a character and 20 px around; the bar's own border takes 4 px of its room.
describe("a new list while the bar is folded", () => {
  const many = () => [chip("website", "asks", { waiting: 1 }), working("shop-web", 3, 10), working("hersir", 1, 120), chip("shop-api", "review", { waiting: 2 }),
    ...["blog", "docs", "shop-admin", "mail", "infra"].map((n) => chip(n, "idle"))];
  const SHEET_FOLDED = ["website · asks", "shop-web · 10 min · 3 cards", "hersir · 2 h · 1 card",
    "shop-api · 2 to review", "+5 idle"];

  it("a busy project that goes away: measures again for the shorter list, the idle ones still in '+5 idle', and what shows fits", async () => {
    room = 900;
    h.bar = many();
    await mount();
    expect(shown()).toEqual(SHEET_FOLDED);
    // shop-web (188 px wide in full) is archived: there is room for idle ones now, and still they stay folded (HT-36)
    h.bar = many().filter((s) => s.project.name !== "shop-web");
    await write("projects");
    expect(errors.map(String)).toEqual([]);
    expect(shown()).toEqual(["website · asks", "hersir · 2 h · 1 card", "shop-api · 2 to review", "+5 idle"]);
    expect(widths()).toBeLessThanOrEqual(room - 4);
  });

  it("the project that asks goes away while chips fold into '+N more': the next ones take its place, none twice", async () => {
    room = 300;
    h.bar = many();
    await mount();
    expect(shown()).toEqual(["website · 1", "shop-web · 3", "+7 more"]);
    h.bar = many().slice(1);
    await write("projects");
    expect(errors.map(String)).toEqual([]);
    expect(shown()).toEqual(["shop-web · 3", "hersir · 1", "+6 more"]);
    expect(widths()).toBeLessThanOrEqual(room - 4);
  });

  it("the order changes (another project asks): the chips follow the new order, the one that asks first", async () => {
    room = 900;
    h.bar = many();
    await mount();
    // website's question is answered and it goes idle; shop-api asks now
    h.bar = [chip("shop-api", "asks", { waiting: 1 }), working("shop-web", 3, 10), working("hersir", 1, 120),
      ...["website", "blog", "docs", "shop-admin", "mail", "infra"].map((n) => chip(n, "idle"))];
    await write("chat_messages");
    expect(errors.map(String)).toEqual([]);
    expect(shown()[0]).toBe("shop-api · asks");
    expect(kinds()[0]).toBe("asks");
    const names = shown().filter((s) => !s.startsWith("+")).map((s) => s.split(" · ")[0]);
    expect(new Set(names).size, "no chip twice").toBe(names.length);
    expect(shown().at(-1)).toMatch(/^\+\d+ idle$/);
    expect(widths()).toBeLessThanOrEqual(room - 4);
  });

  it("a project added: one more folds into '+6 idle'", async () => {
    room = 900;
    h.bar = many();
    await mount();
    h.bar = [...many(), chip("wiki", "idle")];
    await write("projects");
    expect(errors.map(String)).toEqual([]);
    expect(shown()).toEqual([...SHEET_FOLDED.slice(0, 4), "+6 idle"]);
  });

  it("the side panel opens and closes: names and counts, then the full chips and '+5 idle' again", async () => {
    room = 900;
    h.bar = many();
    await mount();
    expect(shown()).toEqual(SHEET_FOLDED);
    await act(async () => { root!.render(<StatusBar compact />); });
    await settle();
    expect(shown()).toEqual(["website · 1", "shop-web · 3", "hersir · 1", "shop-api · 2", "+5 idle"]);
    expect(widths()).toBeLessThanOrEqual(room - 4);
    await act(async () => { root!.render(<StatusBar compact={false} />); });
    await settle();
    expect(shown()).toEqual(SHEET_FOLDED);
    expect(errors.map(String)).toEqual([]);
  });

  it("every project goes away, then comes back idle: 'Add a project', then '2 projects · all idle'", async () => {
    room = 900;
    h.bar = many();
    await mount();
    h.bar = [];
    await write("projects");
    expect(shown()).toEqual(["Add a project"]);
    h.bar = [chip("shop-web", "idle"), chip("website", "idle")];
    await write("projects");
    expect(shown()).toEqual(["2 projects · all idle"]);
    h.bar = many();
    await write("projects");
    expect(shown()).toEqual(SHEET_FOLDED);
    expect(errors.map(String)).toEqual([]);
  });
});

// HT-26 QA: beside a chat with a side panel (ChatPage gives onOpen: openProjectsTab) a click on a chip opens the side panel's
// Projects tab with that project opened; the fold chip and the all-idle chip open the tab alone (null). Without onOpen the
// chips stay text, as on the phone.
/** A click as React hears it: the listeners on the way up from the chip, its root's among them. */
function clickOn(target: FakeNode) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  const e = { type: "click", target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, preventDefault() {}, stopPropagation() {} };
  for (const n of path) for (const f of n.listeners.get("click") ?? []) f(e);
}
const chipOf = (name: string) => bar().childNodes.find((c) => c.all().some((x) => x.has("sb-name") && x.textContent === name))!;

describe("a click on a chip (HT-26)", () => {
  it("opens the Projects tab on that project: the chips are buttons", async () => {
    const opened: (string | null)[] = [];
    h.bar = [working("shop-web", 3, 10), chip("website", "review", { waiting: 2 }), chip("blog", "idle")];
    await mount(false, (id) => opened.push(id));
    expect(bar().childNodes.map((c) => [c.nodeName, c.getAttribute("type")])).toEqual([["BUTTON", "button"], ["BUTTON", "button"], ["BUTTON", "button"]]);
    await act(async () => { clickOn(chipOf("website")); });
    await act(async () => { clickOn(chipOf("shop-web").childNodes[1]); });
    expect(opened).toEqual(["p-website", "p-shop-web"]);
    expect(errors).toEqual([]);
  });

  it("with the side panel open the compact chips open it too, and '+1 idle' the tab alone", async () => {
    const opened: (string | null)[] = [];
    h.bar = [working("shop-web", 3, 10), chip("blog", "idle")];
    await mount(true, (id) => opened.push(id));
    expect(shown()).toEqual(["shop-web · 3", "+1 idle"]);
    await act(async () => { clickOn(chipOf("shop-web")); });
    await act(async () => { clickOn(bar().childNodes.at(-1)!); });
    expect(opened).toEqual(["p-shop-web", null]);
  });

  it("'+N idle' with room for every chip is a button that opens the tab alone (HT-36)", async () => {
    const opened: (string | null)[] = [];
    room = 2000;
    h.bar = [working("shop-web", 3, 10), chip("website", "review", { waiting: 2 }), chip("blog", "idle"), chip("docs", "idle")];
    await mount(false, (id) => opened.push(id));
    const fold = bar().childNodes.at(-1)!;
    expect([fold.nodeName, fold.getAttribute("type"), fold.textContent, fold.getAttribute("title")]).toEqual(["BUTTON", "button", "+2 idle", "blog: idle\ndocs: idle"]);
    await act(async () => { clickOn(fold); });
    await act(async () => { clickOn(chipOf("website")); });
    expect(opened).toEqual([null, "p-website"]);
  });

  it("the fold chip and the all-idle chip open the tab with no project opened", async () => {
    const opened: (string | null)[] = [];
    room = 900;
    h.bar = [chip("website", "asks", { waiting: 1 }), working("shop-web", 3, 10), working("hersir", 1, 120), chip("shop-api", "review", { waiting: 2 }),
      ...["blog", "docs", "shop-admin", "mail", "infra"].map((n) => chip(n, "idle"))];
    await mount(false, (id) => opened.push(id));
    await settle();
    const fold = bar().childNodes.at(-1)!;
    expect([fold.nodeName, fold.textContent]).toEqual(["BUTTON", "+5 idle"]);
    await act(async () => { clickOn(fold); });
    expect(opened).toEqual([null]);
    await act(async () => { root?.unmount(); });
    body.removeChild(container);
    room = 2000;
    h.bar = [chip("blog", "idle"), chip("docs", "idle")];
    await mount(false, (id) => opened.push(id));
    expect(shown()).toEqual(["2 projects · all idle"]);
    expect(bar().childNodes[0].nodeName).toBe("BUTTON");
    await act(async () => { clickOn(bar().childNodes[0]); });
    expect(opened).toEqual([null, null]);
  });

  it("without onOpen (the phone, a chat without its side panel) the chips stay text", async () => {
    h.bar = [working("shop-web", 3, 10), chip("blog", "idle")];
    await mount();
    expect(bar().childNodes.map((c) => c.nodeName)).toEqual(["SPAN", "SPAN"]);
  });
});
