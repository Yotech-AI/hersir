// GA-328 QA: the screens of Hersir on your other computers against GA-317's design (design/hersir-cloud.md, sheet B on a
// host and sheet C on a device, "Every text, word for word") and 5.8's commands, which are mocked here: each state shows
// from RemoteStatus, Host, Pairing and RepoElsewhere, and each control sends its command with its arguments. The texts are
// the design's, typed out here rather than taken from src/lib/remote.ts, so a changed word fails. React itself renders
// (react-dom/client) into a small stand-in DOM, as in pages/TasksSearchKeep.test.tsx; clicks, typing and keys go through
// React's own listeners. The window's workspace is the real store (lib/hosts.ts) on the mocked commands. Dark and light:
// the styles GA-328 adds use only the theme's variables, each set in both themes (as CloudSettings.test.tsx checks sheet A).
import { act, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CloudComputer, Host, Pairing, RemoteAction, RemoteDevice, RemoteStatus, RepoElsewhere } from "../types";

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
  declare disabled?: boolean;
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
  focus() { (doc as unknown as { activeElement: FakeNode }).activeElement = this; }
  blur() {}
  getBoundingClientRect() { return { top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0 }; }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  /** The selectors the dialogs use: a tag, [attr], tag:not([attr]), comma-separated. */
  matches(sel: string): boolean {
    return sel.split(",").map((s) => s.trim()).some((s) => {
      const m = /^([a-z]*)(?:\[([\w-]+)\])?(?::not\(\[([\w-]+)\]\))?$/i.exec(s);
      if (!m) return false;
      const [, tag, has, not] = m;
      if (tag && this.nodeName !== tag.toUpperCase()) return false;
      if (has && !this.hasAttribute(has)) return false;
      if (not && (this.hasAttribute(not) || (not === "disabled" && this.disabled))) return false;
      return this.nodeType === 1;
    });
  }
  querySelectorAll(sel: string) { return this.all().slice(1).filter((n) => n.matches(sel)); }
  querySelector(sel: string) { return this.querySelectorAll(sel)[0] ?? null; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
  getElementById(id: string) { return this.all().find((n) => n.getAttribute("id") === id) ?? null; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);
(doc as unknown as { oninput: null }).oninput = null;
const win = { document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1,
  addEventListener() {}, removeEventListener() {}, dispatchEvent() { return true; },
  matchMedia: () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, hidden: false });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
// "this Mac" in Add a computer and the repository note
vi.stubGlobal("navigator", { platform: "MacIntel", userAgent: "Mozilla/5.0 (Macintosh)" });
// the window's address (lib/hosts.ts puts ?hersir.host beside the route)
const loc = { pathname: "/", search: "", hash: "#/tasks" };
vi.stubGlobal("location", loc);
// HT-43: the chip opens Settings with the router's go (window.location.hash)
Object.assign(win, { location: loc });
vi.stubGlobal("history", { state: null, replaceState(_s: unknown, _t: string, url: string) {
  const u = new URL(url, "http://x"); loc.pathname = u.pathname; loc.search = u.search; loc.hash = u.hash;
} });
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

function fire(target: FakeNode, type: string, extra: Record<string, unknown> = {}) {
  const path: FakeNode[] = [];
  for (let x: FakeNode | null = target; x; x = x.parentNode) path.push(x);
  let stopped = false;
  const e = { type, target, bubbles: true, button: 0, defaultPrevented: false, timeStamp: 0, ...extra,
    preventDefault() { e.defaultPrevented = true; }, stopPropagation() { stopped = true; } };
  for (const n of [...path].reverse()) for (const l of n.listeners.get(type) ?? []) if (l.capture && !stopped) l.f(e);
  for (const n of path) for (const l of n.listeners.get(type) ?? []) if (!l.capture && !stopped) l.f(e);
}
const cls = (n: FakeNode) => (n.getAttribute("class") ?? "").split(" ");
const text = (n: FakeNode) => n.textContent.replace(/\s+/g, " ").trim();

// ---- the commands, mocked: each call recorded; an answer by name (a value, or a function of the arguments; a throw is
// Tauri's refusal); a command without an answer never settles. Events by name. ----
const h = vi.hoisted(() => ({
  calls: [] as [string, unknown[]][],
  answers: {} as Record<string, unknown>,
  events: new Map<string, (x: unknown) => void>(),
  /** GA-384: the window's events by the name Tauri sends them, each with everyone listening (api.ts's own listen). */
  tauri: new Map<string, Set<(m: { payload: unknown }) => void>>(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, f: (m: { payload: unknown }) => void) => {
    const all = h.tauri.get(name) ?? new Set();
    h.tauri.set(name, all.add(f));
    return Promise.resolve(() => { all.delete(f); });
  },
  emit: () => Promise.resolve(),
}));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    if (typeof v !== "function") { out[k] = v; continue; }
    if (/^on[A-Z]/.test(k)) {
      out[k] = (cb: (x: unknown) => void) => {
        h.events.set(k, cb);
        // GA-384: remote-changed also goes through api.ts's own onRemoteChanged, so a test can send the event by the name
        // and with the payload the backend sends (backend() below), to everyone listening, as Tauri does
        const own = k === "onRemoteChanged" ? (v as (f: (x: unknown) => void) => Promise<() => void>)(cb) : null;
        return Promise.resolve(() => { if (h.events.get(k) === cb) h.events.delete(k); void own?.then((un) => un()); });
      };
      continue;
    }
    out[k] = (...a: unknown[]) => {
      h.calls.push([k, a]);
      const ans = h.answers[k];
      if (ans === undefined) return new Promise(() => {});
      try { return Promise.resolve(typeof ans === "function" ? (ans as (...x: unknown[]) => unknown)(...a) : ans); }
      catch (e) { return Promise.reject(e); }
    };
  }
  return out;
});

const { createRoot } = await import("react-dom/client");
const hosts = await import("../lib/hosts");
const { ComputersSettings } = await import("./ComputersSettings");
const { HostChip } = await import("./HostChip");
const { HostOffline, HostBand, HostOnly, ChangeOnHost } = await import("./HostOffline");
const { AddComputer } = await import("./AddComputer");
const { RemoteSettings } = await import("./RemoteSettings");
const { PairDialog } = await import("./PairDialog");
const { RepoElsewhereNote } = await import("./ProjectForm");
const { editorElsewhere, terminalElsewhere } = await import("../lib/remote");
// Vitest hands a .css file back empty, even with ?raw, so the styles are read from disk (as CloudSettings.test.tsx does);
// node:fs comes in through a computed specifier, as the build type-checks tests without Node's types.
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const readCss = (path: string): string => fs.readFileSync(new URL(`../styles/${path}`, import.meta.url), "utf8");
const appCss = readCss("app.css");
const tokensCss = readCss("tokens.css");

// ---- the screen ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
const settle = async () => { await act(async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); }); };
async function mount(el: ReactNode) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  act(() => { root!.render(el); });
  await settle();
}
const calls = (k: string) => h.calls.filter(([c]) => c === k).map(([, a]) => a);
/** The commands sent, without the store's own setHostRefusal (api.ts's refusal switch, not a command). */
const sent = () => h.calls.map(([c]) => c).filter((c) => c !== "setHostRefusal");
const buttons = (t: string) => container.all().filter((n) => n.nodeName === "BUTTON" && text(n) === t);
const button = (t: string) => { const b = buttons(t); expect(b, `the button ${t}`).toHaveLength(1); return b[0]; };
const labelled = (l: string) => container.all().filter((n) => n.getAttribute("aria-label") === l);
const byClass = (c: string) => container.all().filter((n) => cls(n).includes(c));
const shown = () => text(container);
const isDisabled = (n: FakeNode) => !!n.disabled || n.hasAttribute("disabled");
async function click(n: FakeNode) {
  if (n.nodeName === "INPUT") {
    n.type = n.getAttribute("type") ?? n.type;
    if (n.type === "checkbox") n.checked = !n.checked;
    if (n.type === "radio") n.checked = true;
  }
  act(() => { fire(n, "click"); });
  await settle();
}
async function typeInto(n: FakeNode, value: string) {
  act(() => { n.type = n.getAttribute("type") ?? "text"; n.value = value; fire(n, "input"); });
  await settle();
}
async function key(n: FakeNode, k: string) { act(() => { fire(n, "keydown", { key: k }); }); await settle(); }
/** The checkbox in the label that says `words`. */
const checkbox = (words: string) => {
  const l = container.all().find((n) => n.nodeName === "LABEL" && text(n) === words);
  expect(l, `the checkbox ${words}`).toBeDefined();
  return l!.all().find((n) => n.nodeName === "INPUT")!;
};
const lucide = (n: FakeNode) => n.all().filter((x) => x.nodeName === "svg").map((x) => cls(x).find((c) => c.startsWith("lucide-") && c !== "lucide-icon"));

// ---- the data ----
const at = (hh: number, mm: number, daysAgo = 0) => { const d = new Date(); d.setDate(d.getDate() - daysAgo); d.setHours(hh, mm, 0, 0); return d.getTime(); };
const PROJECTS: Host["projects"] = [
  { id: "p-euqr", key: "EUQR", name: "EU QR", color: "#6f97ff", repoUrl: "https://github.com/yotech/euqr" },
  { id: "p-ga", key: "GA", name: "Giz AI", color: "#3fb8a0", repoUrl: null },
  { id: "p-hc", key: "HC", name: "Hersir Cloud", color: null, repoUrl: null },
];
const mac = (projects = 1): Host => ({ id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null,
  projects: projects ? [{ id: "p-site", key: "SITE", name: "Website", color: null, repoUrl: null }] : [] });
const pc = (over: Partial<Host> = {}): Host => ({ id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 3, message: null, projects: PROJECTS, ...over });
const laptop = (over: Partial<Host> = {}): Host => ({ id: "laptop", name: "Laptop", state: "offline", offlineSince: at(18, 40, 1), inbox: 2, message: null,
  projects: [{ id: "p-old", key: "OLD", name: "Old site", color: null, repoUrl: null }], ...over });
/** The window's workspace: these hosts, the window on `on`. */
async function workspace(list: Host[], on?: string) {
  hosts.resetHosts();
  loc.search = ""; loc.hash = "#/tasks";
  h.answers.hosts = list;
  h.answers.hostSelect = null;
  hosts.startHosts();
  await settle();
  if (on) { await act(async () => { await hosts.select(on); }); }
  h.calls.length = 0;
}
const device = (over: Partial<RemoteDevice>): RemoteDevice => ({ id: "d-mac", name: "MacBook", kind: "desktop", scope: "full", connected: true,
  lastSeenAt: Date.now(), pairedAt: at(9, 0, 9), push: false, ...over });
const status = (over: Partial<RemoteStatus> = {}): RemoteStatus => ({ on: true, keepAwake: true, signedIn: true, plan: true, devices: [], problem: null, pairing: null, request: null, ...over });
/** GA-384: the backend sends `event` with `payload`, as lib.rs's app.emit does: everyone listening hears it. */
async function backend(event: string, payload: unknown) {
  const all = [...(h.tauri.get(event) ?? [])];
  expect(all.length, `someone listens to ${event}`).toBeGreaterThan(0);
  act(() => { for (const f of all) f({ payload }); });
  await settle();
}

beforeEach(() => { h.calls.length = 0; h.answers = {}; h.events.clear(); h.tauri.clear(); hosts.resetHosts(); });
afterEach(async () => {
  if (root) { await act(async () => { root!.unmount(); }); root = null; container.parentNode?.removeChild(container); }
});

// =====================================================================================================================
describe("sheet B · Use from other devices, on a host (RemoteSettings, Settings → Hersir Cloud)", () => {
  // on the host: this computer is PC
  const onPc = () => workspace([{ ...mac(), name: "PC" }]);

  it("B1 · off: the section's words, the switch off, Keep PC awake and Add a device disabled", async () => {
    await onPc();
    h.answers.remoteStatus = status({ on: false });
    await mount(<RemoteSettings />);
    expect(shown()).toContain("Use from other devices");
    // GA-393: the section's text and the hints are one line each
    expect(shown()).toContain("Work on PC's projects from your other computers and your phone.");
    const use = checkbox("Use PC's projects from my other computers and my phone");
    expect(use.checked).toBe(false);
    expect(isDisabled(use)).toBe(false);
    expect(shown()).toContain("Through Hersir Cloud, end to end encrypted. PC must stay on.");
    expect(isDisabled(checkbox("Keep PC awake while this is on"))).toBe(true);
    expect(shown()).toContain("On by default without a battery. Hersir can't wake a computer that sleeps.");
    expect(isDisabled(button("Add a device"))).toBe(true);
  });

  it("B1 → B2 · the switch saves at once (remote_set) and shows what the host answers: on, no devices yet", async () => {
    await onPc();
    h.answers.remoteStatus = status({ on: false });
    h.answers.remoteSet = (s: { on?: boolean }) => status({ on: !!s.on });
    await mount(<RemoteSettings />);
    await click(checkbox("Use PC's projects from my other computers and my phone"));
    expect(calls("remoteSet")).toEqual([[{ on: true }]]);
    expect(checkbox("Use PC's projects from my other computers and my phone").checked).toBe(true);
    expect(shown()).toContain("No devices yet. Add your MacBook or your phone: each one joins with a code PC shows.");
    expect(isDisabled(button("Add a device"))).toBe(false);
    expect(isDisabled(checkbox("Keep PC awake while this is on"))).toBe(false);
  });

  it("B3 · devices connected and not: kind, connected now or when last seen, what each may do, Last actions and Remove…", async () => {
    await onPc();
    h.answers.remoteStatus = status({ devices: [device({}), device({ id: "d-iphone", name: "iPhone (Safari)", kind: "web", scope: "board", connected: false, lastSeenAt: at(7, 5) })] });
    await mount(<RemoteSettings />);
    const rows = labelled("Your devices")[0].all().filter((n) => n.nodeName === "LI");
    expect(rows.map((r) => text(r).replace(/Last actions.*$/, "").trim())).toEqual([
      "MacBook · desktop · connected now · Everything",
      "iPhone (Safari) · phone · today 07:05 · Board and chat only",
    ]);
    // a success dot with the words, for the connected one only (decision 2: not teal)
    expect(rows.map((r) => r.all().some((n) => cls(n).includes("remote-dot")))).toEqual([true, false]);
    expect(lucide(rows[0])).toContain("lucide-laptop");
    expect(lucide(rows[1])).toContain("lucide-smartphone");
    expect(labelled("MacBook's last actions")).toHaveLength(1);
    expect(labelled("Remove MacBook…")).toHaveLength(1);
    expect(text(labelled("Remove iPhone (Safari)…")[0])).toBe("Remove…");
  });

  it("B4 · can't be turned on: signed out and no plan disable the switch with the reason as its hint; unreachable is a warning line", async () => {
    for (const [problem, disabled] of [
      [{ kind: "signed_out", message: "Sign in to Hersir Cloud first: Hersir Cloud above." }, true],
      [{ kind: "plan", message: "Hersir Cloud's plan ended on 9 Dec 2026: use PC on PC itself, or renew." }, true],
    ] as const) {
      await onPc();
      h.answers.remoteStatus = status({ on: false, signedIn: problem.kind !== "signed_out", plan: false, problem });
      await mount(<RemoteSettings />);
      expect(isDisabled(checkbox("Use PC's projects from my other computers and my phone"))).toBe(disabled);
      expect(shown()).toContain(problem.message);
      expect(byClass("warning")).toHaveLength(0);
      await act(async () => { root!.unmount(); }); root = null;
    }
    await onPc();
    const message = "Hersir Cloud can't be reached, so your devices can't reach PC now. Hersir keeps trying.";
    h.answers.remoteStatus = status({ problem: { kind: "offline", message } });
    await mount(<RemoteSettings />);
    expect(isDisabled(checkbox("Use PC's projects from my other computers and my phone"))).toBe(false);
    const warn = byClass("warning");
    expect(warn.map(text)).toEqual([message]);
    expect(lucide(warn[0])).toEqual(["lucide-triangle-alert"]);
  });

  it("GA-401 · app.hersir.dev serving files that aren't in a signed release: web_mismatch's sentence as a warning line, word for word, until remote-changed says it's gone", async () => {
    await onPc();
    const message = "app.hersir.dev serves files that aren't in Hersir 1.2.0's signed release. Remove your phones until this is explained.";
    h.answers.remoteStatus = status({ problem: { kind: "web_mismatch", message } });
    await mount(<RemoteSettings />);
    expect(isDisabled(checkbox("Use PC's projects from my other computers and my phone"))).toBe(false);
    const warn = byClass("warning");
    expect(warn.map(text)).toEqual([message]);
    expect(lucide(warn[0])).toEqual(["lucide-triangle-alert"]);
    // the next check passes: the backend's remote-changed has no problem, and the line goes
    act(() => { h.events.get("onRemoteChanged")!(status()); });
    await settle();
    expect(byClass("warning")).toHaveLength(0);
    expect(shown()).not.toContain("Remove your phones");
  });

  it("follows remote-changed (a device connecting elsewhere)", async () => {
    await onPc();
    h.answers.remoteStatus = status();
    await mount(<RemoteSettings />);
    act(() => { h.events.get("onRemoteChanged")!(status({ devices: [device({})] })); });
    await settle();
    expect(shown()).toContain("MacBook · desktop · connected now · Everything");
  });

  it("B6 · Add a device: the ask with the QR code, the HP- code, the line and how long it works; Cancel ends the pairing", async () => {
    await onPc();
    h.answers.remoteStatus = status();
    const p: Pairing = { pairingId: "pair-1", qr: "https://app.hersir.dev/pair#p=pair-1&h=pc&s=abc", code: "HP-7K2Q-M4XD-9TRP", expiresAt: at(23, 59), joined: null, problem: null };
    h.answers.remotePairStart = p;
    h.answers.remotePairCancel = null;
    await mount(<RemoteSettings />);
    await click(button("Add a device"));
    expect(calls("remotePairStart")).toEqual([[]]);
    const ask = container.all().find((n) => n.getAttribute("role") === "dialog")!;
    expect(text(ask.all().find((n) => n.nodeName === "H2")!)).toBe("Add a device to PC");
    expect(text(ask)).toContain("Open Hersir on your other computer and choose Add a computer, or scan this with your phone's camera. It works for 5 minutes.");
    expect(text(ask)).toContain("Or type this code");
    expect(text(labelled("Pairing code")[0])).toBe("HP-7K2Q-M4XD-9TRP");
    expect(text(ask)).toContain("Works until 23:59.");
    const qr = labelled("QR code to pair with PC")[0];
    expect(qr.getAttribute("data-qr")).toBe(p.qr);
    expect(qr.all().some((n) => n.nodeName === "path" && (n.getAttribute("d") ?? "").length > 100)).toBe(true);
    await click(button("Cancel"));
    expect(container.all().some((n) => n.getAttribute("role") === "dialog")).toBe(false);
    expect(calls("remotePairCancel")).toEqual([["pair-1"]]);
  });

  it("B6 · an expired code says so and Show a new code asks for another", async () => {
    await onPc();
    h.answers.remoteStatus = status();
    let n = 0;
    h.answers.remotePairStart = () => ({ pairingId: `pair-${++n}`, qr: "https://app.hersir.dev/pair#x", code: `HP-${n}`, expiresAt: n === 1 ? Date.now() - 1000 : Date.now() + 300_000, joined: null, problem: null });
    await mount(<RemoteSettings />);
    await click(button("Add a device"));
    expect(shown()).toContain("This code has expired.");
    expect(labelled("Pairing code")).toHaveLength(0);
    await click(button("Show a new code"));
    expect(calls("remotePairStart")).toHaveLength(2);
    expect(text(labelled("Pairing code")[0])).toBe("HP-2");
  });

  it("B6 · a refusal from Hersir Cloud shows its sentence", async () => {
    await onPc();
    h.answers.remoteStatus = status();
    h.answers.remotePairStart = () => { throw "Turn on Use from other devices first."; };
    await mount(<RemoteSettings />);
    await click(button("Add a device"));
    expect(container.all().filter((n) => n.getAttribute("role") === "alert").map(text)).toEqual(["Turn on Use from other devices first."]);
  });

  // GA-381 (GA-375's #2): Board and chat only didn't hold, so pairing offers no What it may do choice: a new device is
  // full, and the dialog says what it can do, with the host's name, word for word.
  // GA-384: the host sends no remote-pairing; a device that joins comes in remote-changed, the status with the pairing again,
  // `joined` set. Sent here by that name, through api.ts's own listen, to everyone listening.
  it("B7 · a device joining (remote-changed): the question and what it can do, with no choice; Add answers remote_pair_answer with full", async () => {
    await onPc();
    h.answers.remoteStatus = status();
    const p: Pairing = { pairingId: "pair-1", qr: "https://app.hersir.dev/pair#x", code: "HP-1", expiresAt: Date.now() + 300_000, joined: null, problem: null };
    h.answers.remotePairStart = p;
    const joined = device({ id: "d-new", name: "iPhone (Safari)", kind: "web", scope: "full" });
    h.answers.remotePairAnswer = () => status({ devices: [joined] });
    await mount(<RemoteSettings />);
    await click(button("Add a device"));
    // another pairing's is not this one's
    await backend("remote-changed", status({ pairing: { ...p, pairingId: "other", joined: { deviceId: "x", name: "Someone", kind: "web" } } }));
    expect(shown()).not.toContain("Add Someone to PC?");
    await backend("remote-changed", status({ pairing: { ...p, joined: { deviceId: "d-new", name: "iPhone (Safari)", kind: "web" } } }));
    expect(shown()).toContain("Add iPhone (Safari) to PC?");
    const ask = container.all().find((n) => n.getAttribute("role") === "dialog")!;
    expect(ask.all().filter((n) => n.nodeName === "P").map(text)).toContain(
      "This device can do what you can do on PC, apart from what only PC itself does: the terminal, the editor, folders, accounts, backups and updates.");
    // no choice: no What it may do, no Board and chat only, nothing to pick
    expect(text(ask)).not.toContain("What it may do");
    expect(text(ask)).not.toContain("Board and chat only");
    expect(text(ask)).not.toContain("Everything above");
    expect(ask.all().filter((n) => n.nodeName === "INPUT" || n.nodeName === "SELECT" || n.getAttribute("role") === "radiogroup")).toEqual([]);
    expect(ask.all().filter((n) => n.nodeName === "BUTTON").map(text)).toEqual(["Cancel", "Add"]);
    await click(button("Add"));
    expect(calls("remotePairAnswer")).toEqual([["pair-1", true, "full"]]);
    // the dialog closes, the device is listed, and the answered pairing isn't cancelled
    expect(container.all().some((n) => n.getAttribute("role") === "dialog")).toBe(false);
    expect(shown()).toContain("iPhone (Safari) · phone · connected now · Everything");
    expect(calls("remotePairCancel")).toEqual([]);
  });

  it("B7 · the sentence names the host the device joins, as the question does", async () => {
    await onPc();
    h.answers.remoteStatus = status();
    h.answers.remotePairStart = { pairingId: "pair-2", qr: "https://app.hersir.dev/pair#x", code: "HP-2", expiresAt: Date.now() + 300_000,
      joined: { deviceId: "d-x", name: "Laptop", kind: "desktop" }, problem: null } satisfies Pairing;
    await mount(<PairDialog host="Studio" onDone={() => {}} />);
    expect(shown()).toContain("Add Laptop to Studio?");
    expect(shown()).toContain("This device can do what you can do on Studio, apart from what only Studio itself does: the terminal, the editor, folders, accounts, backups and updates.");
    expect(shown()).not.toContain("PC");
  });

  it("B3 · the device list offers no way to change what a device may do (GA-381)", async () => {
    await onPc();
    h.answers.remoteStatus = status({ devices: [device({}), device({ id: "d-iphone", name: "iPhone (Safari)", kind: "web", scope: "board", connected: false, lastSeenAt: at(7, 5) })] });
    await mount(<RemoteSettings />);
    const rows = labelled("Your devices")[0].all().filter((n) => n.nodeName === "LI");
    expect(rows).toHaveLength(2);
    for (const r of rows) {
      expect(r.all().filter((n) => n.nodeName === "INPUT" || n.nodeName === "SELECT" || n.getAttribute("role") === "radiogroup" || n.getAttribute("role") === "menu")).toEqual([]);
      expect(r.all().filter((n) => n.nodeName === "BUTTON").map(text)).toEqual(["Last actions", "Remove…"]);
    }
  });

  it("B7 · Cancel on the question says no (remote_pair_answer with add false)", async () => {
    await onPc();
    h.answers.remoteStatus = status();
    const p: Pairing = { pairingId: "pair-9", qr: "https://app.hersir.dev/pair#x", code: "HP-9", expiresAt: Date.now() + 300_000,
      joined: { deviceId: "d-x", name: "Laptop", kind: "desktop" }, problem: null };
    h.answers.remotePairStart = p;
    h.answers.remotePairAnswer = () => status();
    await mount(<RemoteSettings />);
    await click(button("Add a device"));
    expect(shown()).toContain("Add Laptop to PC?");
    await click(button("Cancel"));
    expect(calls("remotePairAnswer")).toEqual([["pair-9", false, "full"]]);
  });

  // ---- GA-384: Add a device reads the pairing from remote-changed, sent by that name with the status as the backend sends it ----
  const waiting = (over: Partial<Pairing> = {}): Pairing => ({ pairingId: "pair-1", qr: "https://app.hersir.dev/pair#x", code: "HP-1",
    expiresAt: Date.now() + 300_000, joined: null, problem: null, ...over });
  const iphone: Pairing["joined"] = { deviceId: "d-new", name: "iPhone (Safari)", kind: "web" };
  const dialog = () => container.all().filter((n) => n.getAttribute("role") === "dialog");
  /** The sentence of a pairing that ended, beside its Show a new code (one, in the dialog). */
  const ended = () => {
    const box = byClass("pair-expired");
    expect(box).toHaveLength(1);
    expect(dialog()[0].contains(box[0])).toBe(true);
    expect(box[0].all().filter((n) => n.nodeName === "BUTTON").map(text)).toEqual(["Show a new code"]);
    return box[0].all().filter((n) => n.nodeName === "SPAN").map(text);
  };
  const askingFor = async (first: Pairing) => {
    await onPc();
    h.answers.remoteStatus = status();
    h.answers.remotePairCancel = null;
    h.answers.remotePairStart = first;
    await mount(<RemoteSettings />);
    await click(button("Add a device"));
    expect(text(labelled("Pairing code")[0])).toBe(first.code);
  };

  it("GA-384 · B7 · Cancel on a device that joined (remote-changed) says no: remote_pair_answer with add false", async () => {
    await askingFor(waiting());
    h.answers.remotePairAnswer = () => status();
    await backend("remote-changed", status({ pairing: waiting({ joined: iphone }) }));
    expect(text(dialog()[0].all().find((n) => n.nodeName === "H2")!)).toBe("Add iPhone (Safari) to PC?");
    expect(dialog()[0].all().filter((n) => n.nodeName === "BUTTON").map(text)).toEqual(["Cancel", "Add"]);
    await click(button("Cancel"));
    expect(calls("remotePairAnswer")).toEqual([["pair-1", false, "full"]]);
    expect(dialog()).toHaveLength(0);
    expect(calls("remotePairCancel")).toEqual([]);
  });

  it("GA-384 · a remote-changed with another pairing, or none, changes nothing in the dialog: the code stays", async () => {
    await askingFor(waiting());
    const theCode = () => {
      expect(dialog()).toHaveLength(1);
      expect(text(dialog()[0].all().find((n) => n.nodeName === "H2")!)).toBe("Add a device to PC");
      expect(text(labelled("Pairing code")[0])).toBe("HP-1");
      expect(buttons("Show a new code")).toHaveLength(0);
      expect(buttons("Add")).toHaveLength(0);
    };
    // no pairing: a device connecting elsewhere (the settings behind the dialog follow it)
    await backend("remote-changed", status({ devices: [device({})] }));
    theCode();
    expect(shown()).toContain("MacBook · desktop · connected now · Everything");
    // another pairing, joined or ended
    await backend("remote-changed", status({ pairing: waiting({ pairingId: "pair-0", code: "HP-0", joined: { deviceId: "x", name: "Someone", kind: "web" } }) }));
    theCode();
    expect(shown()).not.toContain("Someone");
    await backend("remote-changed", status({ pairing: waiting({ pairingId: "pair-0", problem: "A device joined with a code that doesn't match. Show a new code and try again." }) }));
    theCode();
    expect(shown()).not.toContain("doesn't match");
    // its own pairing still waiting
    await backend("remote-changed", status({ pairing: waiting() }));
    theCode();
    expect(calls("remotePairAnswer")).toEqual([]);
  });

  it("GA-384 · a pairing problem the backend sends shows its sentence, and Show a new code asks for another", async () => {
    await askingFor(waiting());
    h.answers.remotePairStart = waiting({ pairingId: "pair-2", code: "HP-2" });
    // pairing::DEVICE_MISMATCH, word for word
    await backend("remote-changed", status({ pairing: waiting({ problem: "A device joined with a code that doesn't match. Show a new code and try again." }) }));
    expect(ended()).toEqual(["A device joined with a code that doesn't match. Show a new code and try again."]);
    expect(labelled("Pairing code")).toHaveLength(0);
    expect(labelled("QR code to pair with PC")).toHaveLength(0);
    expect(buttons("Add")).toHaveLength(0);
    await click(button("Show a new code"));
    expect(calls("remotePairStart")).toHaveLength(2);
    expect(text(labelled("Pairing code")[0])).toBe("HP-2");
    expect(shown()).not.toContain("doesn't match");
    // the old pairing's later news is not the new one's
    await backend("remote-changed", status({ pairing: waiting({ joined: iphone }) }));
    expect(shown()).not.toContain("Add iPhone (Safari) to PC?");
    expect(text(labelled("Pairing code")[0])).toBe("HP-2");
  });

  it("GA-384 · a code that ran out after a device joined: its sentence takes the question's place, and nothing is answered", async () => {
    await askingFor(waiting());
    await backend("remote-changed", status({ pairing: waiting({ joined: iphone }) }));
    expect(shown()).toContain("Add iPhone (Safari) to PC?");
    // pairing::tick sets CODE_EXPIRED once the 5 minutes are over, joined or not
    await backend("remote-changed", status({ pairing: waiting({ joined: iphone, problem: "This code has expired." }) }));
    expect(shown()).not.toContain("Add iPhone (Safari) to PC?");
    expect(ended()).toEqual(["This code has expired."]);
    expect(buttons("Add")).toHaveLength(0);
    expect(calls("remotePairAnswer")).toEqual([]);
  });

  it("GA-384 · while it asks for a new code, the old pairing's join is not taken", async () => {
    await askingFor(waiting());
    await backend("remote-changed", status({ pairing: waiting({ problem: "This code has expired." }) }));
    h.answers.remotePairStart = () => new Promise(() => {});
    await click(button("Show a new code"));
    expect(shown()).toContain("Asking Hersir Cloud for a code…");
    await backend("remote-changed", status({ pairing: waiting({ joined: iphone }) }));
    expect(shown()).toContain("Asking Hersir Cloud for a code…");
    expect(shown()).not.toContain("Add iPhone (Safari) to PC?");
  });

  it("GA-384 · the pairing's id in another case is the same pairing (the backend keeps it lowercase)", async () => {
    await askingFor(waiting({ pairingId: "0193B0C4-PAIR" }));
    h.answers.remotePairAnswer = () => status();
    await backend("remote-changed", status({ pairing: waiting({ pairingId: "0193b0c4-pair", joined: iphone }) }));
    expect(shown()).toContain("Add iPhone (Safari) to PC?");
    await click(button("Add"));
    expect(calls("remotePairAnswer")).toEqual([["0193b0c4-pair", true, "full"]]);
  });

  it("B8 · Last actions: newest first, each in words with its card or chat; another command by its own name", async () => {
    await onPc();
    h.answers.remoteStatus = status({ devices: [device({})] });
    const log: RemoteAction[] = [
      { at: at(9, 0), cmd: "move_task", target: "GA-325" },
      { at: at(11, 30), cmd: "start_run", target: "GA-328" },
      { at: at(10, 15), cmd: "approve_pending_action", target: "Release 0.22" },
      { at: at(8, 0), cmd: "set_task_labels", target: "GA-310" },
      { at: at(7, 0), cmd: "send_chat", target: "Release 0.22" },
    ];
    h.answers.remoteDeviceLog = log;
    await mount(<RemoteSettings />);
    await click(labelled("MacBook's last actions")[0]);
    expect(calls("remoteDeviceLog")).toEqual([["d-mac"]]);
    expect(shown()).toContain("What MacBook did on PC in the last 30 days, newest first.");
    const list = labelled("MacBook's last actions").find((n) => n.nodeName === "UL")!;
    expect(list.childNodes.map(text)).toEqual([
      "today 11:30Ran GA-328", "today 10:15Approved a call Release 0.22", "today 09:00Moved GA-325", "today 08:00set_task_labels GA-310",
      "today 07:00Wrote to the Chief in Release 0.22",
    ]);
    await click(button("Close"));
    expect(container.all().some((n) => n.getAttribute("role") === "dialog")).toBe(false);
  });

  it("B8 · a device that did nothing yet: Nothing yet.", async () => {
    await onPc();
    h.answers.remoteStatus = status({ devices: [device({})] });
    h.answers.remoteDeviceLog = [];
    await mount(<RemoteSettings />);
    await click(labelled("MacBook's last actions")[0]);
    expect(shown()).toContain("Nothing yet.");
  });

  it("B9 · Remove… asks, and Remove sends remote_remove_device and shows what is left", async () => {
    await onPc();
    h.answers.remoteStatus = status({ devices: [device({}), device({ id: "d-iphone", name: "iPhone (Safari)", kind: "web", connected: false, lastSeenAt: at(7, 5) })] });
    h.answers.remoteRemoveDevice = () => status({ devices: [device({ id: "d-iphone", name: "iPhone (Safari)", kind: "web", connected: false, lastSeenAt: at(7, 5) })] });
    await mount(<RemoteSettings />);
    await click(labelled("Remove MacBook…")[0]);
    const ask = container.all().find((n) => n.getAttribute("role") === "alertdialog")!;
    expect(text(ask)).toContain("Remove MacBook?");
    expect(text(ask)).toContain("It is disconnected and signed out of Hersir Cloud at once, and can no longer use PC.");
    expect(calls("remoteRemoveDevice")).toEqual([]);
    await click(ask.all().find((n) => n.nodeName === "BUTTON" && text(n) === "Remove")!);
    expect(calls("remoteRemoveDevice")).toEqual([["d-mac"]]);
    expect(labelled("Remove MacBook…")).toHaveLength(0);
    expect(labelled("Remove iPhone (Safari)…")).toHaveLength(1);
  });

  it("a Hersir without Remote (remote_status unknown) shows nothing; another failure says it can't be shown", async () => {
    await onPc();
    h.answers.remoteStatus = () => { throw "command remote_status not found"; };
    await mount(<RemoteSettings />);
    expect(shown()).toBe("");
    await act(async () => { root!.unmount(); }); root = null;
    h.answers.remoteStatus = () => { throw "The keychain is locked."; };
    await mount(<RemoteSettings />);
    expect(shown()).toContain("It can't be shown now.");
    expect(shown()).toContain("The keychain is locked.");
  });
});

// =====================================================================================================================
// HT-43: the rail is gone. Its computers are the first section of Settings → Hersir Cloud (ComputersSettings), and the chip
// "On PC" at the top left (HostChip) says which other computer the window shows. The rail's words for a state are the
// lib/remote.ts words (hostWord), capitalised; the count shows as the rail's badge did, only while the computer can be used.
describe("HT-43 · Settings → Hersir Cloud → Computers (ComputersSettings), where the rail was", () => {
  const rows = () => labelled("Computers")[0].childNodes;
  const part = (r: FakeNode, c: string) => r.all().find((n) => cls(n).includes(c));
  const words = (r: FakeNode) => [text(part(r, "host-row-name")!), text(part(r, "host-row-state")!)];
  /** What a screen of the window sees of its workspace. */
  let seen: ReturnType<typeof hosts.useWorkspace> | null = null;
  function Probe() { seen = hosts.useWorkspace(); return null; }
  const rowOf = (name: string) => { const r = rows().filter((x) => text(part(x, "host-row-name")!) === name); expect(r, name).toHaveLength(1); return r[0]; };

  it("the section Computers, its line, a row per computer in the hosts' order (this computer first), Add a computer under them", async () => {
    await workspace([mac(), pc(), laptop()]);
    await mount(<ComputersSettings />);
    const section = container.all().find((n) => n.nodeName === "SECTION")!;
    expect(section.getAttribute("id")).toBe("computers");
    expect(text(section.all().find((n) => n.nodeName === "H3")!)).toBe("Computers");
    expect(text(section.all().find((n) => n.nodeName === "P")!)).toBe("The computers whose projects this window can show.");
    const list = labelled("Computers")[0];
    expect(list.nodeName).toBe("UL");
    expect(rows().map(words)).toEqual([["MacBook", "This computer"], ["PC", "Connected"], ["Laptop", "Offline since yesterday 18:40"]]);
    // Add a computer comes after the rows
    const add = button("Add a computer");
    const all = container.all();
    expect(all.indexOf(add)).toBeGreaterThan(all.indexOf(rows()[2]));
  });

  it("the mark: a monitor for this computer, the initials for another; dashed (.off) while it can't be used", async () => {
    await workspace([mac(), pc({ inbox: 0, name: "Jeffrey's workstation" }), laptop()]);
    await mount(<ComputersSettings />);
    const [me, ws, off] = rows();
    expect(lucide(part(me, "host-mark")!)).toEqual(["lucide-monitor"]);
    expect(text(part(ws, "host-initials")!)).toBe("JW");
    expect(text(part(off, "host-initials")!)).toBe("LA");
    expect([cls(me).includes("off"), cls(ws).includes("off"), cls(off).includes("off")]).toEqual([false, false, true]);
    expect(rows().map((r) => r.getAttribute("data-state"))).toEqual(["this", "connected", "offline"]);
  });

  it("Shown now on the computer the window shows; each other one has Show", async () => {
    await workspace([mac(), pc(), laptop()]);
    await mount(<ComputersSettings />);
    expect(text(part(rowOf("MacBook"), "host-row-do")!)).toBe("Shown now");
    expect(rowOf("MacBook").getAttribute("aria-current")).toBe("true");
    expect(rowOf("MacBook").all().some((n) => n.nodeName === "BUTTON")).toBe(false);
    for (const name of ["PC", "Laptop"]) {
      expect(text(part(rowOf(name), "host-row-do")!)).toBe("Show");
      expect(labelled(`Show ${name}`)).toHaveLength(1);
      expect(rowOf(name).getAttribute("aria-current")).toBeNull();
    }
  });

  it("Show on PC closes Settings and switches the whole window to PC (host_select, hersir.host=pc beside the route); PC is then Shown now", async () => {
    await workspace([mac(), pc(), laptop()]);
    const order: string[] = [];
    await mount(<ComputersSettings onShown={() => order.push(`closed, ${calls("hostSelect").length} host_select`)} />);
    await click(labelled("Show PC")[0]);
    // Settings closes first, then the window switches
    expect(order).toEqual(["closed, 0 host_select"]);
    expect(calls("hostSelect")).toEqual([["pc"]]);
    expect(loc.search).toBe("?hersir.host=pc");
    expect(loc.hash).toBe("#/tasks");
    expect(text(part(rowOf("PC"), "host-row-do")!)).toBe("Shown now");
    expect(labelled("Show MacBook")).toHaveLength(1);
  });

  it("Show on this computer switches back: host_select this, nothing beside the route", async () => {
    await workspace([mac(), pc(), laptop()], "pc");
    let closed = 0;
    await mount(<><Probe /><ComputersSettings onShown={() => closed++} /></>);
    expect(seen?.remote).toBe(true);
    expect(text(part(rowOf("PC"), "host-row-do")!)).toBe("Shown now");
    await click(labelled("Show MacBook")[0]);
    expect(closed).toBe(1);
    expect(calls("hostSelect")).toEqual([["this"]]);
    expect(loc.search).toBe("");
    expect(text(part(rowOf("MacBook"), "host-row-do")!)).toBe("Shown now");
    expect(seen?.remote).toBe(false);
  });

  it("an offline computer's row says so; Show selects it at once (its offline page), without waiting for host_select", async () => {
    await workspace([mac(), pc(), laptop()]);
    await mount(<><Probe /><ComputersSettings onShown={() => {}} /></>);
    expect(words(rowOf("Laptop"))).toEqual(["Laptop", "Offline since yesterday 18:40"]);
    await click(labelled("Show Laptop")[0]);
    expect(calls("hostSelect")).toEqual([["laptop"]]);
    // the window shows Laptop, which can't be used: App draws its offline page (AppHosts.test.tsx)
    expect([seen?.shown?.id, seen?.shown?.state, seen?.remote, seen?.switching]).toEqual(["laptop", "offline", true, false]);
    expect(text(part(rowOf("Laptop"), "host-row-do")!)).toBe("Shown now");
  });

  it("each state in words, as lib/remote.ts has them (the rail's states)", async () => {
    const cases: [Partial<Host>, string][] = [
      [{ state: "connected" }, "Connected"],
      [{ state: "connecting" }, "Connecting…"],
      [{ state: "offline", offlineSince: at(9, 12) }, "Offline since 09:12"],
      [{ state: "offline", offlineSince: null }, "Offline"],
      [{ state: "remote_off" }, "Remote use is off"],
      [{ state: "old_version" }, "Update Hersir on PC"],
      [{ state: "removed" }, "Removed this device"],
    ];
    for (const [over, state] of cases) {
      await workspace([mac(), pc(over)]);
      await mount(<ComputersSettings />);
      expect(words(rowOf("PC")), state).toEqual(["PC", state]);
      await act(async () => { root!.unmount(); }); root = null;
    }
  });

  it("a count above 0 shows as the rail's badge did: on a computer that can be used, with its words; none at 0 or while it can't be used", async () => {
    await workspace([{ ...mac(), inbox: 1 }, pc(), laptop(), pc({ id: "studio", name: "Studio", inbox: 0 })]);
    await mount(<ComputersSettings />);
    const count = (name: string) => part(rowOf(name), "host-count");
    expect(text(count("PC")!)).toBe("3");
    expect([count("PC")!.getAttribute("title"), count("PC")!.getAttribute("aria-label")]).toEqual(["3 need you", "3 need you"]);
    expect(text(count("MacBook")!)).toBe("1");
    expect(count("MacBook")!.getAttribute("title")).toBe("1 needs you");
    // Laptop has 2 but is offline; Studio has none
    expect(count("Laptop")).toBeUndefined();
    expect(count("Studio")).toBeUndefined();
  });

  it("Add a computer under the rows opens the Add a computer dialog; Close closes it", async () => {
    await workspace([mac(), pc()]);
    h.answers.cloudComputers = [];
    await mount(<ComputersSettings />);
    expect(container.all().some((n) => n.nodeName === "H2" && text(n) === "Add a computer")).toBe(false);
    await click(button("Add a computer"));
    expect(text(container.all().find((n) => n.nodeName === "H2")!)).toBe("Add a computer");
    expect(calls("cloudComputers")).toHaveLength(1);
    await click(button("Close"));
    expect(container.all().some((n) => n.nodeName === "H2")).toBe(false);
  });

  it("with Remote and no other computer: this computer's row alone (Shown now) and Add a computer", async () => {
    await workspace([mac()]);
    await mount(<ComputersSettings />);
    expect(rows().map(words)).toEqual([["MacBook", "This computer"]]);
    expect(text(part(rows()[0], "host-row-do")!)).toBe("Shown now");
    expect(buttons("Add a computer")).toHaveLength(1);
  });

  it("a Hersir without Remote (no hosts command): no Computers section", async () => {
    hosts.resetHosts();
    h.answers.hosts = () => { throw "command hosts not found"; };
    hosts.startHosts();
    await settle();
    await mount(<ComputersSettings />);
    expect(shown()).toBe("");
    expect(container.all().some((n) => n.nodeName === "SECTION")).toBe(false);
  });
});

describe("HT-43 · the chip \"On PC\" at the top left (HostChip)", () => {
  const chip = () => byClass("host-chip");

  it("on PC's workspace: a button that reads On PC, its state in its tooltip, no icon while PC is connected", async () => {
    await workspace([mac(), pc(), laptop()], "pc");
    await mount(<HostChip />);
    expect(chip()).toHaveLength(1);
    const c = chip()[0];
    expect(c.nodeName).toBe("BUTTON");
    expect(text(c)).toBe("On PC");
    expect(c.getAttribute("title")).toBe("On PC · connected");
    expect(c.getAttribute("data-state")).toBe("connected");
    expect(lucide(c)).toEqual([]);
  });

  it("while that computer isn't connected, the rail's state icon beside its name; the tooltip says the state", async () => {
    const cases: [Partial<Host>, string, string][] = [
      [{ state: "connecting" }, "On PC · connecting…", "lucide-loader-circle"],
      [{ state: "offline", offlineSince: at(9, 12) }, "On PC · offline since 09:12", "lucide-monitor-off"],
      [{ state: "remote_off" }, "On PC · remote use is off", "lucide-unplug"],
      [{ state: "old_version" }, "On PC · update Hersir on PC", "lucide-circle-arrow-up"],
      [{ state: "removed" }, "On PC · removed this device", "lucide-link2-off"],
    ];
    for (const [over, tip, icon] of cases) {
      await workspace([mac(), pc(over), laptop()], "pc");
      await mount(<HostChip />);
      const c = chip()[0];
      expect([text(c), c.getAttribute("title"), lucide(c)], tip).toEqual(["On PC", tip, [icon]]);
      await act(async () => { root!.unmount(); }); root = null;
    }
  });

  it("a click opens Settings → Hersir Cloud, which starts with Computers (#/settings/cloud)", async () => {
    await workspace([mac(), pc(), laptop()], "pc");
    await mount(<HostChip />);
    await click(chip()[0]);
    expect(loc.hash).toBe("#/settings/cloud");
    // it sends no command: the switch is Show's, in Settings
    expect(sent()).toEqual([]);
  });

  it("an offline computer's chip opens Settings too", async () => {
    await workspace([mac(), pc(), laptop()], "laptop");
    await mount(<HostChip />);
    expect(text(chip()[0])).toBe("On Laptop");
    await click(chip()[0]);
    expect(loc.hash).toBe("#/settings/cloud");
  });

  it("on this computer there is no chip; Show on PC brings it, Show on this computer takes it away", async () => {
    await workspace([mac(), pc(), laptop()]);
    await mount(<><HostChip /><ComputersSettings onShown={() => {}} /></>);
    expect(chip()).toHaveLength(0);
    await click(labelled("Show PC")[0]);
    expect(chip().map(text)).toEqual(["On PC"]);
    await click(labelled("Show MacBook")[0]);
    expect(chip()).toHaveLength(0);
  });

  it("a Hersir without Remote: no chip", async () => {
    hosts.resetHosts();
    h.answers.hosts = () => { throw "command hosts not found"; };
    hosts.startHosts();
    await settle();
    await mount(<HostChip />);
    expect(shown()).toBe("");
  });
});

// =====================================================================================================================
describe("sheet C · the offline page (HostOffline, C2 and C3) and the band (C4)", () => {
  const page = async (host: Host, marked?: string, onAdd?: () => void) => {
    await mount(<HostOffline host={host} marked={marked} onAddComputer={onAdd} />);
  };

  it("C2 · PC is offline: 3.11's text word for word, its projects as chips (the clicked one marked), Check again, Tell me when PC is back", async () => {
    h.answers.remoteStatus = status();
    await page(pc({ state: "offline", offlineSince: at(9, 12) }), "p-ga");
    expect(text(container.all().find((n) => n.nodeName === "H2")!)).toBe("PC is offline");
    expect(text(byClass("host-off-text")[0])).toBe("Since today 09:12. EUQR, GA and its other projects are on PC, and Hersir keeps no copies of them, so they open again when PC is on, awake and running Hersir.");
    expect(lucide(byClass("host-off-head")[0])).toEqual(["lucide-monitor-off"]);
    const chips = labelled("PC's projects")[0].childNodes;
    expect(chips.map(text)).toEqual(["EUQR", "GA", "HC"]);
    expect(chips.map((c) => c.getAttribute("aria-current"))).toEqual([null, "true", null]);
    expect(chips.map((c) => lucide(c)[0])).toEqual(["lucide-monitor-off", "lucide-monitor-off", "lucide-monitor-off"]);
    expect(buttons("Check again")).toHaveLength(1);
    expect(checkbox("Tell me when PC is back").checked).toBe(false);
    // its data is never read: only this computer's own Hersir Cloud (the plan) is
    expect(sent()).toEqual(["remoteStatus"]);
  });

  it("one project, and the host's own sentence when it sent one", async () => {
    h.answers.remoteStatus = status();
    await page(pc({ state: "offline", offlineSince: at(9, 12), projects: [PROJECTS[0]] }));
    expect(text(byClass("host-off-text")[0])).toBe("Since today 09:12. EUQR is on PC, and Hersir keeps no copies of it, so it opens again when PC is on, awake and running Hersir.");
    await act(async () => { root!.unmount(); }); root = null;
    await page(pc({ state: "offline", offlineSince: at(9, 12), message: "PC is offline since 09:12: it went to sleep." }));
    expect(text(byClass("host-off-text")[0])).toBe("PC is offline since 09:12: it went to sleep.");
  });

  it("Check again asks the host (host_check_again) and Computers and the chip take its answer (HT-43: they were the rail)", async () => {
    await workspace([mac(), pc({ state: "offline", offlineSince: at(9, 12) }), laptop()], "pc");
    h.answers.remoteStatus = status();
    h.answers.hostCheckAgain = () => pc();
    await mount(<><HostChip /><ComputersSettings /><HostOffline host={pc({ state: "offline", offlineSince: at(9, 12) })} /></>);
    const pcRow = () => labelled("Computers")[0].childNodes[1];
    expect(text(pcRow())).toBe("PCPCOffline since 09:12Shown now");
    expect(byClass("host-chip")[0].getAttribute("title")).toBe("On PC · offline since 09:12");
    await click(button("Check again"));
    expect(calls("hostCheckAgain")).toEqual([["pc"]]);
    // PC answered: its row is connected again, with its count; the chip loses its offline icon
    expect(text(pcRow())).toBe("PCPCConnected3Shown now");
    expect(byClass("host-chip")[0].getAttribute("title")).toBe("On PC · connected");
    expect(lucide(byClass("host-chip")[0])).toEqual([]);
  });

  it("Check again's refusal shows its sentence; Tell me when PC is back saves at once, and goes back when refused", async () => {
    h.answers.remoteStatus = status();
    h.answers.hostCheckAgain = () => { throw "PC is offline."; };
    h.answers.hostNotifyWhenBack = null;
    await page(pc({ state: "offline", offlineSince: at(9, 12) }));
    await click(button("Check again"));
    expect(container.all().filter((n) => n.getAttribute("role") === "alert").map(text)).toEqual(["PC is offline."]);
    await click(checkbox("Tell me when PC is back"));
    expect(calls("hostNotifyWhenBack")).toEqual([["pc", true]]);
    expect(checkbox("Tell me when PC is back").checked).toBe(true);
    h.answers.hostNotifyWhenBack = () => { throw "Notifications are off."; };
    await click(checkbox("Tell me when PC is back"));
    expect(calls("hostNotifyWhenBack")[1]).toEqual(["pc", false]);
    expect(checkbox("Tell me when PC is back").checked).toBe(true);
    expect(shown()).toContain("Notifications are off.");
  });

  it("C3 · the page's other states, each with its title, sentence and what can be done", async () => {
    const cases: [Partial<Host>, string, string, string[], string][] = [
      [{ state: "connecting" }, "Connecting to PC…", "Hersir is reaching PC through Hersir Cloud. After 10 seconds without an answer, PC shows as offline.", [], "lucide-loader-circle"],
      [{ state: "remote_off" }, "Remote use is off on PC", "Turn it on in Hersir on PC: Settings → Hersir Cloud → Use from other devices", ["Check again"], "lucide-unplug"],
      [{ state: "old_version" }, "PC runs an older Hersir", "Update Hersir on PC to use it from here", ["Check again"], "lucide-circle-arrow-up"],
      [{ state: "removed" }, "This device was removed from PC", "Pair it again from PC's Settings → Hersir Cloud", ["Add a computer"], "lucide-link2-off"],
    ];
    for (const [over, title, sentence, actions, icon] of cases) {
      h.answers.remoteStatus = status();
      await page(pc(over), undefined, () => {});
      expect(text(container.all().find((n) => n.nodeName === "H2")!)).toBe(title);
      expect(text(byClass("host-off-text")[0])).toBe(sentence);
      expect(byClass("host-off-actions")[0].all().filter((n) => n.nodeName === "BUTTON").map(text)).toEqual(actions);
      expect(lucide(byClass("host-off-head")[0])).toEqual([icon]);
      // its projects stay, grayed with the offline icon
      expect(labelled("PC's projects")[0].childNodes.map(text)).toEqual(["EUQR", "GA", "HC"]);
      await act(async () => { root!.unmount(); }); root = null;
    }
  });

  it("C3 · an older Hersir's icon is gold (needs you), the others are not", async () => {
    h.answers.remoteStatus = status();
    await page(pc({ state: "old_version" }));
    expect(cls(byClass("host-off-head")[0].all().find((n) => n.nodeName === "svg")!)).toContain("needs");
    await act(async () => { root!.unmount(); }); root = null;
    await page(pc({ state: "offline", offlineSince: at(9, 12) }));
    expect(cls(byClass("host-off-head")[0].all().find((n) => n.nodeName === "svg")!)).not.toContain("needs");
  });

  it("C3 · removed: Add a computer opens Add a computer", async () => {
    h.answers.remoteStatus = status();
    let opened = 0;
    await page(pc({ state: "removed" }), undefined, () => opened++);
    await click(button("Add a computer"));
    expect(opened).toBe(1);
  });

  it("C3 · the plan ended: every host's page says so, with Renew on the account page", async () => {
    const message = "Hersir Cloud's plan ended on 9 Dec 2026: use PC on PC itself, or renew.";
    h.answers.remoteStatus = status({ on: false, plan: false, problem: { kind: "plan", message } });
    h.answers.cloudOpenAccount = null;
    await page(pc({ state: "offline", offlineSince: at(9, 12) }));
    expect(text(container.all().find((n) => n.nodeName === "H2")!)).toBe("Hersir Cloud's plan ended");
    expect(text(byClass("host-off-text")[0])).toBe(message);
    expect(byClass("host-off-actions")[0].all().filter((n) => n.nodeName === "BUTTON").map(text)).toEqual(["Renew on the account page"]);
    await click(button("Renew on the account page"));
    expect(calls("cloudOpenAccount")).toEqual([[]]);
  });

  it("C4 · the band of a host that went offline while its page was open, word for word", async () => {
    const when = at(14, 2);
    await mount(<HostBand host={pc({ state: "offline", offlineSince: when })} at={when} />);
    const band = byClass("host-band")[0];
    expect(band.getAttribute("role")).toBe("status");
    expect(text(band)).toBe("PC went offline at 14:02. What you see may be out of date; changes can't be sent.");
    expect(lucide(band)).toEqual(["lucide-monitor-off"]);
  });

  // HT-43: the sign at the sidebar's top ("On PC · connected") is gone; the chip "On PC" says it, its state in its tooltip
  // (the chip's tests above, in "the chip \"On PC\" at the top left")

  it("C7 · host-only places: the Editor and the terminal work on PC itself; Change this on PC with the lock", async () => {
    await mount(<><HostOnly title="Editor" text={editorElsewhere("PC")} /><HostOnly title="Terminal" text={terminalElsewhere("PC")} /><ChangeOnHost host="PC" /></>);
    const pages = byClass("host-only");
    expect(pages.map(text)).toEqual(["The Editor works on PC itself.", "The terminal works on PC itself."]);
    expect(pages.map((p) => lucide(p)[0])).toEqual(["lucide-monitor", "lucide-monitor"]);
    const lock = byClass("host-lock")[0];
    expect(text(lock)).toBe("Change this on PC");
    expect(lucide(lock)).toEqual(["lucide-lock"]);
  });
});

// =====================================================================================================================
describe("sheet C · Add a computer (C5)", () => {
  const computers = (): CloudComputer[] => [
    { id: "this", name: "MacBook", platform: "macos", appVersion: "0.22.0", lastSeenAt: Date.now(), online: true, this: true, chief: false },
    { id: "pc", name: "PC", platform: "linux", appVersion: "0.22.0", lastSeenAt: Date.now(), online: true, this: false, chief: true },
    { id: "studio", name: "Studio", platform: "linux", appVersion: "0.22.0", lastSeenAt: Date.now(), online: true, this: false, chief: false },
    { id: "old", name: "Old laptop", platform: "windows", appVersion: "0.21.0", lastSeenAt: at(18, 40, 1), online: false, this: false, chief: false },
  ];

  it("lists the account's computers this one doesn't use yet, Pair disabled while one is offline; the phone line; Close", async () => {
    await workspace([mac(), pc()]);
    h.answers.cloudComputers = computers();
    let closed = 0;
    await mount(<AddComputer onClose={() => closed++} />);
    expect(text(container.all().find((n) => n.nodeName === "H2")!)).toBe("Add a computer");
    expect(shown()).toContain("Your computers on Hersir Cloud that this Mac doesn't use yet. Pair one with the code it shows.");
    const rows = labelled("Your computers on Hersir Cloud")[0].childNodes;
    expect(rows.map((r) => text(r).replace(/Pair$/, ""))).toEqual(["Studio · online · not paired", "Old laptop · offline since yesterday 18:40 · not paired"]);
    const pairs = rows.map((r) => r.all().find((n) => n.nodeName === "BUTTON")!);
    expect(pairs.map(isDisabled)).toEqual([false, true]);
    expect(pairs[1].getAttribute("title")).toBe("Old laptop is offline");
    expect(shown()).toContain("To add your phone, open app.hersir.dev on it.");
    await click(button("Close"));
    expect(closed).toBe(1);
  });

  it("Pair asks for the code, host_pair pairs, Computers gets the new host (HT-43: the rail did) and the window switches to it", async () => {
    await workspace([mac(), pc()]);
    h.answers.cloudComputers = computers();
    const studio: Host = { id: "studio", name: "Studio", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
    h.answers.hostPair = () => [mac(), pc(), studio];
    let closed = 0;
    await mount(<><ComputersSettings /><AddComputer onClose={() => closed++} /></>);
    await click(labelled("Your computers on Hersir Cloud")[0].childNodes[0].all().find((n) => n.nodeName === "BUTTON")!);
    expect(text(container.all().find((n) => n.nodeName === "H2")!)).toBe("Pair with Studio");
    expect(shown()).toContain("Type the code Studio shows in Settings → Hersir Cloud → Use from other devices → Add a device.");
    expect(isDisabled(button("Pair"))).toBe(true);
    const input = labelled("Pairing code")[0];
    expect(input.getAttribute("placeholder")).toBe("HP-");
    await typeInto(input, "  HP-7K2Q-M4XD  ");
    expect(isDisabled(button("Pair"))).toBe(false);
    await click(button("Pair"));
    expect(calls("hostPair")).toEqual([["HP-7K2Q-M4XD"]]);
    expect(calls("hostSelect")).toEqual([["studio"]]);
    // Computers has Studio, last, shown now
    const rows = labelled("Computers")[0].childNodes;
    expect(rows.map((r) => text(r.all().find((n) => cls(n).includes("host-row-name"))!))).toEqual(["MacBook", "PC", "Studio"]);
    expect(rows.map((r) => r.getAttribute("aria-current"))).toEqual([null, null, "true"]);
    expect(loc.search).toBe("?hersir.host=studio");
    expect(closed).toBe(1);
  });

  it("a code that is refused shows the sentence and stays; Back goes to the list", async () => {
    await workspace([mac(), pc()]);
    h.answers.cloudComputers = computers();
    h.answers.hostPair = () => { throw "That code has expired: show a new one on PC."; };
    await mount(<AddComputer onClose={() => {}} />);
    await click(labelled("Your computers on Hersir Cloud")[0].childNodes[0].all().find((n) => n.nodeName === "BUTTON")!);
    await typeInto(labelled("Pairing code")[0], "HP-OLD");
    await key(labelled("Pairing code")[0], "Enter");
    expect(calls("hostPair")).toEqual([["HP-OLD"]]);
    expect(container.all().filter((n) => n.getAttribute("role") === "alert").map(text)).toEqual(["That code has expired: show a new one on PC."]);
    expect(labelled("Pairing code")[0].getAttribute("aria-invalid")).toBe("true");
    await click(button("Back"));
    expect(text(container.all().find((n) => n.nodeName === "H2")!)).toBe("Add a computer");
  });

  it("every computer paired already says so; Escape closes", async () => {
    await workspace([mac(), pc()]);
    h.answers.cloudComputers = computers().slice(0, 2);
    let closed = 0;
    await mount(<AddComputer onClose={() => closed++} />);
    expect(shown()).toContain("Every computer on your account is paired already.");
    await key(container.all().find((n) => n.getAttribute("role") === "dialog")!, "Escape");
    expect(closed).toBe(1);
  });
});

// =====================================================================================================================
describe("sheet C · the repository note in the project form (C6, A1)", () => {
  const r = (over: Partial<RepoElsewhere> = {}): RepoElsewhere => ({ hostId: "pc", hostName: "PC", hostState: "connected", offlineSince: null,
    projectId: "p-euqr", key: "EUQR", name: "EU QR", ...over });

  it("one host: 3.11's text word for word with this computer's kind, and Open EUQR on PC", async () => {
    const opened: RepoElsewhere[] = [];
    await mount(<RepoElsewhereNote list={[r()]} onOpen={(x) => opened.push(x)} />);
    const note = byClass("repo-elsewhere")[0];
    expect(note.getAttribute("role")).toBe("note");
    expect(lucide(note)[0]).toBe("lucide-monitor-smartphone");
    expect(note.all().filter((n) => n.nodeName === "P").map(text)).toEqual([
      "This repository is already the project EUQR on PC.",
      "Adding it here makes a separate project on this Mac, with its own cards, agents and runs; nothing is shared with EUQR on PC. To work on EUQR, show PC from Settings → Hersir Cloud → Computers.",
    ]);
    await click(button("Open EUQR on PC"));
    expect(opened).toEqual([r()]);
  });

  it("that host offline: since when, the rest the same", async () => {
    await mount(<RepoElsewhereNote list={[r({ hostState: "offline", offlineSince: at(9, 12) })]} onOpen={() => {}} />);
    expect(text(byClass("repo-host")[0])).toBe("This repository is already the project EUQR on PC (offline since 09:12).");
    expect(shown()).toContain("Adding it here makes a separate project on this Mac, with its own cards, agents and runs; nothing is shared with EUQR on PC. To work on EUQR, show PC from Settings → Hersir Cloud → Computers.");
  });

  it("two hosts: a line each, then the words for several", async () => {
    await mount(<RepoElsewhereNote list={[r(), r({ hostId: "laptop", hostName: "Laptop", projectId: "p-2", key: "EQ" })]} onOpen={() => {}} />);
    expect(byClass("repo-host").map(text)).toEqual(["This repository is already the project EUQR on PC.", "This repository is already the project EQ on Laptop."]);
    expect(shown()).toContain("Adding it here makes a separate project on this Mac, with its own cards, agents and runs; nothing is shared with them. To work on one, show its computer from Settings → Hersir Cloud → Computers.");
    expect(buttons("Open EUQR on PC")).toHaveLength(1);
    expect(buttons("Open EQ on Laptop")).toHaveLength(1);
  });
});

// =====================================================================================================================
describe("dark and light (GA-317's sheets B and C: 386:576 and 387:659 dark, 389:2909 and 389:3186 light)", () => {
  const remoteCss = () => {
    const start = appCss.indexOf("/* ---------- Hersir on your other computers (GA-328");
    expect(start).toBeGreaterThan(-1);
    // up to the next section of app.css, if any (GA-398's phone came after it: its Stop is teal, an agent at work)
    const end = appCss.indexOf("\n/* ---------- ", start + 1);
    return appCss.slice(start, end < 0 ? undefined : end);
  };
  const block = (sel: string) => {
    const i = tokensCss.indexOf(`${sel} {`);
    expect(i).toBeGreaterThan(-1);
    const b = tokensCss.slice(tokensCss.indexOf("{", i) + 1, tokensCss.indexOf("}", i));
    return new Map([...b.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map((m) => [m[1]!, m[2]!.trim()]));
  };
  const root = block(":root");
  const dark = block(':root, [data-theme="dark"]');
  const light = block('[data-theme="light"]');
  const value = (theme: "dark" | "light", name: string): string | undefined => {
    const v = (theme === "light" ? light.get(name) : undefined) ?? dark.get(name) ?? root.get(name);
    const alias = v && /^var\((--[\w-]+)\)$/.exec(v);
    return alias ? value(theme, alias[1]!) : v;
  };

  it("uses no colour of its own but the QR code's white square (on white in both themes, decision 8)", () => {
    const own = remoteCss().replace(/\/\*[\s\S]*?\*\//g, "").match(/#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\(/g);
    expect(own).toEqual(["#fff"]);
    expect(remoteCss()).toMatch(/\.qr \{[^}]*width: 216px; height: 216px; border-radius: 6px; background: #fff;/);
  });

  it("every variable it uses is set for dark and for light, and the surfaces and text change with the theme", () => {
    const used = [...new Set([...remoteCss().matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1]!))];
    expect(used.length).toBeGreaterThan(10);
    for (const v of used) {
      expect(value("dark", v), `${v} in dark`).toBeDefined();
      expect(value("light", v), `${v} in light`).toBeDefined();
    }
    for (const v of ["--raised", "--line", "--line-2", "--text", "--text-2", "--text-3", "--island"]) {
      expect(used, v).toContain(v);
      expect(value("light", v), v).not.toBe(value("dark", v));
    }
  });

  it("connected is success, never teal (decision 2); gold only for the Inbox count, an older Hersir and the band (decision 3)", () => {
    const css = remoteCss();
    expect(css).not.toContain("var(--live");
    // HT-43: the rail's dot went with the rail; the devices' dot stays
    expect(css).toMatch(/\.remote-dot \{[^}]*background: var\(--success\)/);
    expect(css).not.toContain(".host-dot");
    const needs = css.split("\n").filter((l) => l.includes("var(--needs")).map((l) => l.trim().split(" {")[0].split(" ")[0]);
    expect(needs).toEqual([
      ".host-row[data-state=\"old_version\"]", // Computers: an older Hersir's state (HT-43)
      "background:", // Computers: the count's needs-soft (the line after .host-count, HT-43)
      ".host-chip[data-state=\"old_version\"]", // the chip's icon of an older Hersir (HT-43)
      ".host-off-head",
      "border:", // the band's border and needs-soft (the line after .host-band)
      ".host-band",
    ]);
    // the chip on the background (the closed sidebar's toolbar, HT-43, where the rail was): faint text there is text-2, never
    // text-3 (GA-284)
    const chip = css.slice(css.indexOf(".host-chip {"), css.indexOf("/* A host that can't be used"));
    expect(chip).toContain(".host-chip .icon");
    expect(chip).not.toContain("--text-3");
  });
});
