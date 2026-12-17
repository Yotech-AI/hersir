// GA-387 QA: an existing agent's Settings opens again instead of a blank window. AgentDrawer for an existing agent renders
// first without its draft (getAgent hasn't answered, so it returns null) and again once getAgent answers; in 0.22.0 its
// useWorkspace() came after that early return, so the second render called one hook more, React threw "Rendered more
// hooks than during the previous render" and, with no error boundary, the whole window went blank. Every other AgentDrawer
// test renders a new agent once to HTML, which never takes that path. Here React itself renders (react-dom/client) into a
// small stand-in DOM, as in RemoteScreens.test.tsx, the commands are mocked as in AgentFormHost.test.tsx except that
// getAgent answers "Backend Agent 2" when the test says so, and the root reports a thrown render instead of losing it.
// CodeMirror needs a real DOM, so the Instructions editor is a stand-in that shows its text and whether it is disabled.
import { act, type ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Host, Member } from "../types";

// ---- a stand-in DOM, as much of it as React DOM uses (RemoteScreens.test.tsx's) ----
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
  /** A <select>'s options (the agent form has selects; RemoteScreens.test.tsx's screens don't). */
  get options(): FakeNode[] { return this.all().slice(1).filter((n) => n.nodeName === "OPTION"); }
  createElement(tag: string) {
    const n = new FakeNode(1, tag.toUpperCase(), this);
    // an <option>'s value is its value attribute, else its text, as in a browser
    if (n.nodeName === "OPTION") Object.defineProperty(n, "value", { configurable: true,
      get: () => n.getAttribute("value") ?? n.textContent, set: (v: unknown) => n.setAttribute("value", String(v)) });
    return n;
  }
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
vi.stubGlobal("navigator", { platform: "Linux x86_64", userAgent: "Mozilla/5.0 (X11; Linux x86_64)" });
// the window's address (lib/hosts.ts puts ?hersir.host beside the route)
const loc = { pathname: "/", search: "", hash: "#/team" };
vi.stubGlobal("location", loc);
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

// ---- the commands, mocked as AgentFormHost.test.tsx does: host_select answers, every other command is recorded and never
// settles; getAgent answers when the test calls h.answerAgent ----
const h = vi.hoisted(() => ({
  calls: [] as [string, unknown[]][],
  answerAgent: null as ((m: unknown) => void) | null,
}));
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : k === "hostSelect" || k === "setHostRefusal"
      ? () => Promise.resolve()
      : k === "getAgent"
        ? (...a: unknown[]) => { h.calls.push([k, a]); return new Promise((ok) => { h.answerAgent = ok; }); }
        : (...a: unknown[]) => { h.calls.push([k, a]); return new Promise(() => {}); };
  }
  return out;
});
// CodeMirror needs a real DOM: the Instructions editor is a stand-in with its text and whether it is disabled
vi.mock("./MarkdownEditor", async () => {
  const { createElement } = await import("react");
  return {
    MarkdownEditor: ({ value, disabled }: { value: string; disabled?: boolean }) =>
      createElement("div", { className: disabled ? "md-editor disabled" : "md-editor" }, value),
  };
});

const { createRoot } = await import("react-dom/client");
const { AgentDrawer } = await import("./AgentForm");
const hosts = await import("../lib/hosts");

// ---- the screen ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
/** What React threw while rendering (no error boundary: in the app the window goes blank). */
let thrown: unknown[] = [];
const settle = async () => { await act(async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); }); };
async function mount(el: ReactNode) {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement, { onUncaughtError: (e) => { thrown.push(e); } });
  act(() => { root!.render(el); });
  await settle();
}
async function answer(m: Member) {
  expect(h.answerAgent, "getAgent was asked").not.toBeNull();
  await act(async () => { h.answerAgent!(m); });
  await settle();
}
const calls = (k: string) => h.calls.filter(([c]) => c === k).map(([, a]) => a);
const byTag = (t: string) => container.all().filter((n) => n.nodeName === t);
const buttons = (t: string) => byTag("BUTTON").filter((n) => text(n) === t);
const button = (t: string) => { const b = buttons(t); expect(b, `the button ${t}`).toHaveLength(1); return b[0]; };
const byClass = (c: string) => container.all().filter((n) => cls(n).includes(c));
const byId = (id: string) => container.all().find((n) => n.getAttribute("id") === id);
const isDisabled = (n: FakeNode) => !!n.disabled || n.hasAttribute("disabled");
const shown = () => text(container);
/** The text React gave the input: its value property, or the attribute when it set that. */
const valueOf = (n: FakeNode) => n.value ?? n.getAttribute("value");
const errors = () => thrown.map((e) => (e instanceof Error ? e.message : String(e)));

const BACKEND_2: Member = {
  actorId: "a1", name: "Backend Agent 2", kind: "agent", roleKey: "backend", handle: "backend-agent-2", status: "idle", isLead: false,
  chatEnabled: false, instructionsMd: "You build the backend.", adapter: "claude_code",
  model: null, effort: null, maxRuns: 1, folders: [], useMemory: true, sharesMemoryWith: null,
};
const mac: Host = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
const pc: Host = { id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 0, message: null, projects: [] };
const drawer = () => <AgentDrawer teamId="t1" agentId="a1" onClose={() => {}} />;

afterEach(() => {
  act(() => { root?.unmount(); });
  root = null;
  container?.parentNode?.removeChild(container);
  h.calls = [];
  h.answerAgent = null;
  thrown = [];
  hosts.resetHosts();
  loc.search = "";
});

describe("an existing agent's Settings (GA-387)", () => {
  it("draws nothing until getAgent answers, then the drawer with the agent's name, not a blank window", async () => {
    await mount(drawer());
    expect(calls("getAgent")).toEqual([["a1"]]);
    // its first render returns early: no drawer yet
    expect(byTag("ASIDE")).toHaveLength(0);
    await answer(BACKEND_2);
    expect(errors()).toEqual([]);
    const aside = byTag("ASIDE");
    expect(aside).toHaveLength(1);
    expect(aside[0].getAttribute("aria-label")).toBe("Backend Agent 2 settings");
    expect(byTag("H2").map(text)).toEqual(["Backend Agent 2 settings"]);
    const name = byId("a-name");
    expect(name, "the Name field").toBeDefined();
    expect(valueOf(name!)).toBe("Backend Agent 2");
    // its own instructions, not a role template
    expect(byClass("md-editor").map(text)).toContain("You build the backend.");
  });

  it("on this computer the form can be changed and saved: no lock, the fieldset open, Save changes sends updateAgent", async () => {
    hosts.putHosts([{ ...mac, projects: [{ id: "p", key: "P", name: "P", color: null, repoUrl: null }] }, pc]);
    await mount(drawer());
    await answer(BACKEND_2);
    expect(errors()).toEqual([]);
    expect(shown()).toContain("Backend Agent 2 settings");
    expect(byClass("host-lock")).toHaveLength(0);
    expect(shown()).not.toContain("Change this on");
    const fs = byTag("FIELDSET").filter((n) => cls(n).includes("host-locked"));
    expect(fs).toHaveLength(1);
    expect(isDisabled(fs[0])).toBe(false);
    expect(buttons("Add agent")).toHaveLength(0);
    const save = button("Save changes");
    expect(isDisabled(save)).toBe(false);
    for (const ed of byClass("md-editor")) expect(cls(ed)).not.toContain("disabled");
    act(() => { fire(save, "click"); });
    await settle();
    const sent = calls("updateAgent");
    expect(sent).toHaveLength(1);
    expect(sent[0][0]).toBe("a1");
    expect(sent[0][1]).toMatchObject({ name: "Backend Agent 2", roleKey: "backend", instructionsMd: "You build the backend." });
    expect(calls("addAgent")).toEqual([]);
  });

  // HT-21: Hersir has no tool rules of its own. The form asks for the name, role, Runs on, model, effort, cards at once and
  // instructions, and nothing about tools, also for an agent saved with a permission mode and allowed commands before.
  it("asks nothing about tools and saves none, also for an agent saved with them before HT-21", async () => {
    hosts.putHosts([{ ...mac, projects: [{ id: "p", key: "P", name: "P", color: null, repoUrl: null }] }, pc]);
    await mount(drawer());
    await answer({ ...BACKEND_2, permissionMode: "bypassPermissions", allowedTools: ["Bash(npm test:*)", "Bash(*)"] } as unknown as Member);
    expect(errors()).toEqual([]);
    for (const id of ["a-name", "a-role", "a-cli", "a-model", "a-effort", "a-runs"]) expect(byId(id), id).toBeDefined();
    expect(byClass("md-editor").map(text)).toContain("You build the backend.");
    for (const id of ["a-perm", "a-tools"]) expect(byId(id), id).toBeUndefined();
    for (const gone of ["Permission mode", "Allowed commands", "acceptEdits", "bypassPermissions", "Bash("]) expect(shown(), gone).not.toContain(gone);
    expect(byClass("tool-sugg")).toEqual([]);
    expect(calls("roleTools")).toEqual([]);
    act(() => { fire(button("Save changes"), "click"); });
    await settle();
    const sent = calls("updateAgent");
    expect(sent).toHaveLength(1);
    expect(sent[0][1]).toMatchObject({ name: "Backend Agent 2", roleKey: "backend" });
    for (const k of ["permissionMode", "allowedTools"]) expect(sent[0][1], k).not.toHaveProperty(k);
  });

  it("on PC's workspace the same agent's form is read-only: Change this on PC, the fieldset disabled, Save changes disabled", async () => {
    hosts.putHosts([mac, pc]);
    await hosts.select("pc");
    await mount(drawer());
    expect(byTag("ASIDE")).toHaveLength(0);
    await answer(BACKEND_2);
    expect(errors()).toEqual([]);
    expect(byTag("H2").map(text)).toEqual(["Backend Agent 2 settings"]);
    expect(valueOf(byId("a-name")!)).toBe("Backend Agent 2");
    // the lock and its words, above the form
    const lock = byClass("host-lock");
    expect(lock).toHaveLength(1);
    expect(lock[0].getAttribute("role")).toBe("note");
    expect(text(lock[0])).toBe("Change this on PC");
    const all = container.all();
    expect(all.indexOf(lock[0])).toBeLessThan(all.indexOf(byTag("FORM")[0]));
    // every field in a disabled fieldset, and the Instructions editor disabled too
    const fs = byTag("FIELDSET").filter((n) => cls(n).includes("host-locked"));
    expect(fs).toHaveLength(1);
    expect(isDisabled(fs[0])).toBe(true);
    expect(fs[0].contains(byId("a-name")!)).toBe(true);
    const editors = byClass("md-editor");
    expect(editors.length).toBeGreaterThan(0);
    for (const ed of editors) expect(cls(ed)).toContain("disabled");
    // Save changes is disabled: neither it nor Ctrl+Enter saves
    const save = button("Save changes");
    expect(isDisabled(save)).toBe(true);
    act(() => { fire(save, "click"); });
    await settle();
    act(() => { fire(byId("a-name")!, "keydown", { key: "Enter", ctrlKey: true }); });
    await settle();
    expect(calls("updateAgent")).toEqual([]);
  });

  it("Add agent still draws on its first render, as before", async () => {
    await mount(<AgentDrawer teamId="t1" onClose={() => {}} />);
    expect(errors()).toEqual([]);
    expect(calls("getAgent")).toEqual([]);
    expect(byTag("H2").map(text)).toEqual(["Add agent"]);
    expect(button("Add agent")).toBeDefined();
  });
});

// HT-49 QA: the agent form keeps only the basics. A board agent's form has Name, Role, Runs on, Model, Effort, Cards at once and
// Instructions; the Chief's and a Coordinator's Runs on, Model, Effort and Instructions (the Chief's also its one switch for
// tools from outside Hersir). Chat, the board check, Use memory, Shares memory with, Folders and Monthly budget are gone, and a
// save leaves what was saved of them as it is.
describe("the agent form keeps only the basics (HT-49)", () => {
  const labels = () => byTag("LABEL").map(text).filter(Boolean);
  const GONE = ["Chat", "Board check", "Check the board every", "Use memory", "Shares memory with", "Folders", "Add folder", "Monthly budget",
    "Permissions", "Memory"];
  const saved = { ...BACKEND_2, budgetUsdMicros: 5_000_000, boardCheckMinutes: null, useMemory: false, sharesMemoryWith: "a0",
    folders: [{ path: "/srv/shared", access: "read" }] } as unknown as Member;
  async function open(m: Member) {
    hosts.putHosts([{ ...mac, projects: [{ id: "p", key: "P", name: "P", color: null, repoUrl: null }] }, pc]);
    await mount(drawer());
    await answer(m);
    expect(errors()).toEqual([]);
  }
  async function save() {
    act(() => { fire(button("Save changes"), "click"); });
    await settle();
    const sent = calls("updateAgent");
    expect(sent).toHaveLength(1);
    return sent[0][1] as Record<string, unknown>;
  }

  it("a board agent's form has Name, Role, Runs on, Model, Effort, Cards at once and Instructions, and nothing else", async () => {
    await open(saved);
    expect(byTag("H3").map(text)).toEqual(["Agent", "Work", "Instructions"]);
    for (const id of ["a-name", "a-role", "a-cli", "a-model", "a-effort", "a-runs"]) expect(byId(id), id).toBeDefined();
    expect(labels()).toEqual(["Name", "Role", "Runs on", "Model", "Effort", "Cards at once", "Instructions"]);
    for (const gone of GONE) expect(labels(), gone).not.toContain(gone);
    expect(shown()).not.toContain("Tools from outside Hersir");
    // a save leaves the budget as saved, and Chat, the board check, the folders, Use memory and the shared folder unchanged
    const sent = await save();
    expect(sent).toMatchObject({ name: "Backend Agent 2", roleKey: "backend", budgetUsdMicros: 5_000_000, chatEnabled: null,
      boardCheckMinutes: null, folders: null, useMemory: null, sharesMemoryWith: null });
  });

  it("a Coordinator's form has Runs on, Model, Effort and Instructions", async () => {
    await open({ ...saved, name: "KADE Coordinator", roleKey: "coordinator", coordinatorOf: "p" } as unknown as Member);
    expect(byTag("H3").map(text)).toEqual(["Agent", "Instructions"]);
    expect(labels()).toEqual(["Runs on", "Model", "Effort", "Instructions"]);
    for (const id of ["a-name", "a-role", "a-runs"]) expect(byId(id), id).toBeUndefined();
    const sent = await save();
    expect(sent).toMatchObject({ name: "KADE Coordinator", roleKey: "coordinator", chatEnabled: null, boardCheckMinutes: null, folders: null,
      useMemory: null, sharesMemoryWith: null });
  });

  it("the Chief's form has Runs on, Model, Effort and Instructions, with its switch for tools from outside Hersir; a save keeps Chat and its heartbeat", async () => {
    await open({ ...saved, name: "Chief", roleKey: "lead", isLead: true, chatEnabled: true, boardCheckMinutes: 5, sharesMemoryWith: null } as unknown as Member);
    expect(byTag("H3").map(text)).toEqual(["Agent", "Instructions"]);
    expect(labels()).toEqual(["Runs on", "Model", "Effort", "Tools from outside Hersir", "Ask for my OK", "Auto", "Instructions"]);
    for (const id of ["a-name", "a-role", "a-runs"]) expect(byId(id), id).toBeUndefined();
    for (const gone of GONE) expect(labels(), gone).not.toContain(gone);
    const sent = await save();
    expect(sent).toMatchObject({ name: "Chief", roleKey: "lead", chatEnabled: true, boardCheckMinutes: null, folders: null, useMemory: null,
      sharesMemoryWith: null });
  });
});
