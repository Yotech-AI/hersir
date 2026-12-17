// GA-392 QA: the Search field at the top of the Settings window's sidebar (SettingsSearch.tsx, SettingsWindow.tsx,
// lib/settingsSearch.ts, lib/reveal.ts). React itself renders the real window (react-dom/client, so its state, refs, effects
// and key handlers really run) into a small stand-in DOM, as YouMenu.test.tsx does: there is no DOM library in the project.
// This stand-in also matches CSS selectors as far as the search and the window use them (tags, classes, ids, [attr],
// [attr="v"], :not(), :scope, descendant and child combinators, lists), since the search reads what the window draws.
// The window's pages are stand-ins built from the real Form.tsx (FormSection, Field) and the real MemorySetting, drawn as
// SettingsPage draws its tabs: every tab mounted, a tabpanel named by its item, hidden while another one is open.
// What the stand-in doesn't do: layout and scrolling (scrollIntoView is recorded), the highlight's CSS animation, and the
// MutationObserver (Node has none, so the search reads the content when the query changes; the browser check in the
// card's QA comment covers a real page).
import { act, type ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Route } from "../router";

// ---- a stand-in DOM, as much of it as React DOM, the window and its search use ----
const HTML = "http://www.w3.org/1999/xhtml";
type Listener = { f: (e: unknown) => void; capture: boolean };

// -- selectors
type Compound = { tag?: string; id?: string; classes: string[]; attrs: { name: string; value?: string }[]; nots: Complex[][]; scope: boolean };
type Complex = { parts: Compound[]; combs: (" " | ">")[] };
/** Splits at `ch` outside brackets, parentheses and quotes. */
function splitTop(s: string, at: (c: string) => boolean): string[] {
  const out: string[] = [];
  let depth = 0, quote = "", cur = "";
  for (const c of s) {
    if (quote) { if (c === quote) quote = ""; cur += c; continue; }
    if (c === '"' || c === "'") { quote = c; cur += c; continue; }
    if (c === "(" || c === "[") depth++;
    if (c === ")" || c === "]") depth--;
    if (depth === 0 && at(c)) { out.push(cur); out.push(c); cur = ""; continue; }
    cur += c;
  }
  out.push(cur);
  return out;
}
function parseList(sel: string): Complex[] {
  return splitTop(sel, (c) => c === ",").filter((x) => x !== ",").map((x) => parseComplex(x.trim()));
}
function parseComplex(sel: string): Complex {
  const bits = splitTop(sel, (c) => c === " " || c === ">");
  const parts: Compound[] = [], combs: (" " | ">")[] = [];
  let comb: " " | ">" | null = null;
  for (const b of bits) {
    if (b === ">") { comb = ">"; continue; }
    if (b === " " || b === "") { if (!comb && parts.length) comb = " "; continue; }
    if (parts.length) combs.push(comb ?? " ");
    parts.push(parseCompound(b));
    comb = null;
  }
  return { parts, combs };
}
function parseCompound(s: string): Compound {
  const c: Compound = { classes: [], attrs: [], nots: [], scope: false };
  let i = 0;
  const ident = () => { const m = /^[\w-]+/.exec(s.slice(i))!; i += m[0].length; return m[0]; };
  if (s[0] === "*") i = 1; else if (/[a-z]/i.test(s[0] ?? "")) c.tag = ident().toLowerCase();
  while (i < s.length) {
    if (s[i] === ".") { i++; c.classes.push(ident()); }
    else if (s[i] === "#") { i++; c.id = ident(); }
    else if (s[i] === "[") {
      const end = s.indexOf("]", i);
      const m = /^([\w-]+)(?:=(?:"([^"]*)"|'([^']*)'|([^\]]*)))?$/.exec(s.slice(i + 1, end))!;
      c.attrs.push({ name: m[1]!, value: m[2] ?? m[3] ?? m[4] });
      i = end + 1;
    } else if (s.startsWith(":scope", i)) { i += 6; c.scope = true; }
    else if (s.startsWith(":not(", i)) {
      let depth = 0, j = i + 4;
      for (; j < s.length; j++) { if (s[j] === "(") depth++; if (s[j] === ")" && --depth === 0) break; }
      c.nots.push(parseList(s.slice(i + 5, j)));
      i = j + 1;
    } else throw new Error(`the stand-in DOM can't match "${s}"`);
  }
  return c;
}
const parsed = new Map<string, Complex[]>();
const compile = (sel: string) => { let p = parsed.get(sel); if (!p) parsed.set(sel, (p = parseList(sel))); return p; };
function matchCompound(n: FakeNode, c: Compound, scope: FakeNode | null): boolean {
  if (n.nodeType !== 1) return false;
  if (c.scope && n !== scope) return false;
  if (c.tag && n.nodeName.toLowerCase() !== c.tag) return false;
  if (c.id && n.attrs.get("id") !== c.id) return false;
  const cls = (n.attrs.get("class") ?? "").split(/\s+/);
  if (c.classes.some((x) => !cls.includes(x))) return false;
  if (c.attrs.some((a) => !n.attrs.has(a.name) || (a.value !== undefined && n.attrs.get(a.name) !== a.value))) return false;
  return !c.nots.some((list) => list.some((x) => matchComplex(n, x, scope)));
}
function matchComplex(n: FakeNode, cx: Complex, scope: FakeNode | null): boolean {
  const at = (node: FakeNode, i: number): boolean => {
    if (!matchCompound(node, cx.parts[i]!, scope)) return false;
    if (i === 0) return true;
    if (cx.combs[i - 1] === ">") return !!node.parentNode && at(node.parentNode, i - 1);
    for (let p = node.parentNode; p; p = p.parentNode) if (at(p, i - 1)) return true;
    return false;
  };
  return at(n, cx.parts.length - 1);
}

class FakeNode {
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  dataset: Record<string, string> = {};
  nodeValue: string | null = null;
  value = "";
  offsetWidth = 0;
  constructor(public nodeType: number, public nodeName: string, public ownerDocument: FakeNode | null, public namespaceURI = HTML) {}
  get tagName() { return this.nodeName; }
  get firstChild(): FakeNode | null { return this.childNodes[0] ?? null; }
  get lastChild(): FakeNode | null { return this.childNodes[this.childNodes.length - 1] ?? null; }
  get nextSibling(): FakeNode | null { const p = this.parentNode; return p ? p.childNodes[p.childNodes.indexOf(this) + 1] ?? null : null; }
  get children(): FakeNode[] { return this.childNodes.filter((c) => c.nodeType === 1); }
  get classList() { return { contains: (c: string) => (this.attrs.get("class") ?? "").split(/\s+/).includes(c) }; }
  get isConnected() { return doc.contains(this); }
  // what React sets as properties and the search reads as attributes
  get type() { return this.attrs.get("type") ?? (this.nodeName === "INPUT" ? "text" : ""); }
  set type(v: string) { this.attrs.set("type", v); }
  get disabled() { return this.attrs.has("disabled"); }
  set disabled(v: boolean) { if (v) this.attrs.set("disabled", ""); else this.attrs.delete("disabled"); }
  get htmlFor() { return this.attrs.get("for") ?? ""; }
  get id() { return this.attrs.get("id") ?? ""; }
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
  removeChild(c: FakeNode) {
    // as in a browser: the focus goes back to the body when the focused element leaves the page
    if (c.contains(doc.activeElement)) doc.activeElement = body;
    this.childNodes.splice(this.childNodes.indexOf(c), 1);
    c.parentNode = null;
    return c;
  }
  setAttribute(k: string, v: unknown) { this.attrs.set(k, String(v)); }
  removeAttribute(k: string) { this.attrs.delete(k); }
  getAttribute(k: string) { return this.attrs.get(k) ?? null; }
  hasAttribute(k: string) { return this.attrs.has(k); }
  addEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), { f, capture }]);
  }
  removeEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    this.listeners.set(type, (this.listeners.get(type) ?? []).filter((l) => l.f !== f || l.capture !== capture));
  }
  contains(n: FakeNode | null) { for (let x = n; x; x = x.parentNode) if (x === this) return true; return false; }
  matches(sel: string) { return compile(sel).some((cx) => matchComplex(this, cx, this)); }
  closest(sel: string): FakeNode | null { for (let x: FakeNode | null = this; x; x = x.parentNode) if (x.nodeType === 1 && x.matches(sel)) return x; return null; }
  querySelectorAll(sel: string): FakeNode[] {
    const list = compile(sel);
    return this.all().slice(1).filter((n) => n.nodeType === 1 && list.some((cx) => matchComplex(n, cx, this)));
  }
  querySelector(sel: string) { return this.querySelectorAll(sel)[0] ?? null; }
  getElementById(id: string) { return this.all().find((n) => n.nodeType === 1 && n.attrs.get("id") === id) ?? null; }
  focus() { doc.activeElement = this; }
  blur() { if (doc.activeElement === this) doc.activeElement = body; }
  select() {}
  scrollIntoView(opts?: unknown) { scrolled.push({ el: this, opts }); }
  getClientRects() { return [{}]; }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
  activeElement: FakeNode | null = null;
}
const scrolled: { el: FakeNode; opts: unknown }[] = [];
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);

const winListeners: { type: string; f: (e: unknown) => void; capture: boolean }[] = [];
const win = {
  document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1,
  setTimeout: (f: () => void, ms?: number) => setTimeout(f, ms), clearTimeout: (t: ReturnType<typeof setTimeout>) => clearTimeout(t),
  location: { hash: "#/settings/general" },
  addEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    winListeners.push({ type, f, capture: typeof opt === "boolean" ? opt : !!opt?.capture });
  },
  removeEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    const i = winListeners.findIndex((l) => l.type === type && l.f === f && l.capture === capture);
    if (i >= 0) winListeners.splice(i, 1);
  },
};
// oninput: React DOM checks that the input event exists before it uses it for onChange
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win, oninput: null });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
vi.stubGlobal("requestAnimationFrame", (f: () => void) => setTimeout(f, 4));
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

type Ev = { type: string; target: FakeNode; key?: string; button: number; bubbles: boolean; cancelable: boolean; defaultPrevented: boolean;
  stopped: boolean; preventDefault(): void; stopPropagation(): void; [k: string]: unknown };
/** An event as a browser passes it: the window's capture listeners, then down the target's ancestors (capture) and up
 *  again (bubble), then the window's own; stopPropagation ends it. Returns the event, to see whether it was prevented. */
function dispatch(target: FakeNode, type: string, more: Record<string, unknown> = {}): Ev {
  const e: Ev = {
    type, target, button: 0, bubbles: true, cancelable: true, defaultPrevented: false, stopped: false, timeStamp: 0, isTrusted: true,
    ctrlKey: false, metaKey: false, altKey: false, shiftKey: false,
    preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this.stopped = true; }, ...more,
  };
  const path: FakeNode[] = [];
  for (let n: FakeNode | null = target; n; n = n.parentNode) path.push(n);
  const atWindow = (capture: boolean) => { for (const l of winListeners.filter((x) => x.type === type && x.capture === capture)) { if (e.stopped) return; l.f(e); } };
  const atNode = (n: FakeNode, capture: boolean) => {
    for (const l of (n.listeners.get(type) ?? []).filter((x) => x.capture === capture)) { if (e.stopped) return; (e as { currentTarget?: unknown }).currentTarget = n; l.f(e); }
  };
  atWindow(true);
  for (const n of [...path].reverse()) { if (e.stopped) break; atNode(n, true); }
  for (const n of path) { if (e.stopped) break; atNode(n, false); }
  if (!e.stopped) atWindow(false);
  return e;
}

// ---- the fakes: the window's pages, drawn from the real Form.tsx as SettingsPage draws its tabs ----
const h = vi.hoisted(() => ({
  go: vi.fn(),
  /** What a test adds to Settings → Runs, after its other fields. */
  extra: null as ReactNode,
  /** Something drawn over Settings' content (a drawer). */
  over: null as ReactNode,
  setRoute: null as ((r: Route) => void) | null,
  /** HT-43: what a test draws first in Settings → Hersir Cloud (the real Computers section). */
  cloud: null as ReactNode,
}));
// HT-43: Computers reads the window's hosts (lib/hosts.ts), which the store tells api.ts about (setHostRefusal)
vi.mock("../api", () => ({ memoryEnabled: () => Promise.resolve(true), setMemoryEnabled: () => Promise.resolve(), setHostRefusal: () => {},
  hosts: () => Promise.resolve([]), hostSelect: () => Promise.resolve(), onHostsChanged: () => Promise.resolve(() => {}), cloudComputers: () => new Promise(() => {}) }));
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: (r: Route) => { h.go(r); h.setRoute?.(r); } }));
vi.mock("../pages/SettingsPage", async () => {
  const { Field, FormSection } = await import("./Form");
  const { MemorySetting } = await import("./MemorySetting");
  const { SETTINGS_ITEMS, settingsTab } = await import("../lib/settingsWindow");
  function SettingsPage({ tab }: { tab?: string }) {
    const open = settingsTab(tab);
    const panel = (t: string) => ({ role: "tabpanel", className: "form settings-panel", hidden: open !== t, "aria-label": SETTINGS_ITEMS.find(([k]) => k === t)?.[2] });
    return (
      <div className="page settings-page">
        <div {...panel("general")}>
          <FormSection title="Data" text="Everything Hersir stores lives in this folder on this computer.">
            <Field label="Data folder"><span className="mono">/data</span></Field>
            <Field label="Worktrees of finished cards" wide hint="A new card of the same project can take one over."><button className="btn">Remove</button></Field>
          </FormSection>
        </div>
        <div {...panel("appearance")}><FormSection title="Appearance"><Field label="Theme" htmlFor="s-theme"><select id="s-theme" /></Field></FormSection></div>
        <div {...panel("notifications")}>
          <FormSection title="Notifications" text="A desktop notification when something needs you.">
            <Field label="Notify me when" wide hint="Saved as soon as you switch one.">
              <div>
                <label className="check"><input type="checkbox" />A card needs you</label>
                <label className="check"><input type="checkbox" />A run fails</label>
              </div>
            </Field>
          </FormSection>
        </div>
        {/* HT-32: Agents and runs is split into Coding CLIs, Defaults and Runs, as on the real page */}
        <div {...panel("clis")}>
          <FormSection title="Coding CLIs" text="Hersir starts the CLIs you already use, with their own settings, MCP servers and logins.">
            <Field label="Claude Code" htmlFor="s-bin" hint="Its program."><div className="input-group"><input id="s-bin" className="input" /><button className="btn">Detect</button></div></Field>
          </FormSection>
        </div>
        <div {...panel("defaults")}>
          <FormSection title="Defaults"><Field label="The Chief" htmlFor="s-chief"><select id="s-chief" /></Field></FormSection>
        </div>
        <div {...panel("runs")}>
          <FormSection title="Runs" text="A run stops at the first of these limits; its agent knows them in advance.">
            <Field label="Runs at once" htmlFor="s-max" hint="All agents together, 1 to 20"><input id="s-max" className="input" type="number" /></Field>
            <Field label="Memory for agent runs" htmlFor="s-memory" hint="Of 32 GB on this computer" keepHint>
              <div className="input-group"><input id="s-memory" className="input" type="number" /><span className="faint">GB</span></div></Field>
            <Field label="Memory per run" htmlFor="s-memory-run" hint="A run that needs more is stopped" keepHint>
              <div className="input-group"><input id="s-memory-run" className="input" type="number" /><span className="faint">GB</span></div></Field>
            <Field label="Spend per run ($)" htmlFor="s-usd" hint="Claude Code stops a run that reaches this amount"><input id="s-usd" className="input" /></Field>
            <Field label="Pause all agents" hint="The agents on Auto columns take their cards by themselves.">
              <label className="check"><input type="checkbox" />Pause all agents</label></Field>
            <MemorySetting say={() => {}} />
            {h.extra}
          </FormSection>
          {h.over}
        </div>
        <div {...panel("mcp")}><FormSection title="MCP servers"><Field label="Servers" wide><button className="btn">Add server</button></Field></FormSection></div>
        <div {...panel("github")}><FormSection title="GitHub"><Field label="Token" htmlFor="s-gh"><input id="s-gh" className="input" /></Field></FormSection></div>
        <div {...panel("cloud")}>{h.cloud}<FormSection title="Hersir Cloud"><Field label="Account"><span>Not signed in</span></Field></FormSection></div>
      </div>
    );
  }
  return { SettingsPage };
});
vi.mock("../pages/UsagePage", () => ({ UsagePage: ({ tab }: { tab?: string }) => <div className="page usage-page"><h3>Usage {tab}</h3></div> }));
vi.mock("../pages/UsersPage", () => ({ UsersPage: () => <div className="page users-page"><h3>Users</h3></div> }));

const { createRoot } = await import("react-dom/client");
const { useState } = await import("react");
const { SettingsWindow } = await import("./SettingsWindow");
const { Field } = await import("./Form");
const { forgetDrawn } = await import("../lib/settingsSearch");
const { parseHash } = await import("../router");

// ---- helpers ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
const onClose = vi.fn();
function Host({ start }: { start: Route }) {
  const [route, setRoute] = useState(start);
  h.setRoute = setRoute;
  return <SettingsWindow route={route} onClose={onClose} />;
}
const tick = (ms = 5) => act(async () => { await new Promise((r) => setTimeout(r, ms)); });
async function open(hash = "#/settings/general") {
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(<Host start={parseHash(hash)} />); });
  // the lazy page arrives: beside other test files that takes longer than a few milliseconds at times (HT-94)
  await until(() => container.querySelector(".sw-main .page") !== null, 3000);
  await tick();
}
const text = (n: FakeNode | null | undefined) => (n?.textContent ?? "").replace(/\s+/g, " ").trim();
const side = () => container.querySelector("nav.sw-side")!;
const field = () => side().querySelector(".sw-search input")!;
const results = () => side().querySelectorAll(".sw-result");
/** The results as the sidebar shows them: name, then its place, faint. */
const shown = () => results().map((r) => [text(r.querySelector(".sw-r-name")), text(r.querySelector(".sw-r-place"))]);
const activeName = () => text(side().querySelector('.sw-result[aria-selected="true"] .sw-r-name'));
const groups = () => side().querySelectorAll(".sw-group");
const focused = () => doc.activeElement;
/** Types into the Search field as a browser does: it has the focus, its value changes, then an input event. */
async function type(q: string) {
  const el = field();
  el.focus();
  await act(async () => { el.value = q; dispatch(el, "input"); });
}
const key = async (target: FakeNode, k: string, more: Record<string, unknown> = {}) => {
  let e: Ev | null = null;
  await act(async () => { e = dispatch(target, "keydown", { key: k, ...more }); });
  await tick(); // Escape acts after the other handlers (a timeout)
  return e! as Ev;
};
const press = (k: string, more: Record<string, unknown> = {}) => key(focused()!, k, more);
const click = (n: FakeNode) => act(async () => { dispatch(n, "mousedown"); dispatch(n, "mouseup"); dispatch(n, "click"); });
/** Waits until `ok` holds, as the search waits for the opened item to be drawn and shown. */
async function until(ok: () => boolean, ms = 1000) {
  for (let t = 0; t < ms && !ok(); t += 10) await tick(10);
  expect(ok()).toBe(true);
}
const panel = (label: string) => container.querySelector(`[role="tabpanel"][aria-label="${label}"]`)!;
const fieldNamed = (label: string) => container.querySelectorAll(".field").find((f) => text(f.children.find((c) => c.nodeName === "LABEL")) === label)!;

beforeEach(() => {
  h.go.mockReset(); h.extra = null; h.over = null; h.cloud = null; onClose.mockReset(); scrolled.length = 0; forgetDrawn();
  doc.activeElement = body;
});
afterEach(async () => {
  await act(async () => { root?.unmount(); });
  root = null;
  if (container?.parentNode) body.removeChild(container);
});

describe("the Search field", () => {
  it("is at the top of the window's sidebar, above the groups: a magnifier and the placeholder Search", async () => {
    await open();
    const top = side().children[0]!;
    expect(top.attrs.get("class")).toBe("sw-search");
    expect(top.querySelector("svg")!.attrs.get("class")).toContain("lucide-search");
    const input = field();
    expect(input.attrs.get("placeholder")).toBe("Search");
    expect(input.attrs.get("aria-label")).toBe("Search settings");
    expect(input.attrs.get("aria-keyshortcuts")).toBe("Control+F");
    expect(side().children.slice(1).map((c) => c.attrs.get("class"))).toEqual(["sw-group", "sw-group", "sw-group"]);
  });

  it.each([["Ctrl+F", { ctrlKey: true }], ["Cmd+F", { metaKey: true }], ["Ctrl+F with Caps Lock", { ctrlKey: true, key: "F" }]])(
    "takes the focus on %s in the window, from the content or the sidebar", async (_, mods) => {
      await open("#/settings/runs");
      const from = container.querySelector("#s-memory")!;
      from.focus();
      const e = await key(from, "f", mods);
      expect(focused()).toBe(field());
      expect(e.defaultPrevented).toBe(true); // not the web view's own find
      side().querySelector(".sw-item")!.focus();
      await press("f", mods);
      expect(focused()).toBe(field());
    });

  it("leaves F, Ctrl+Shift+F and Ctrl+Alt+F alone", async () => {
    await open("#/settings/runs");
    const from = container.querySelector("#s-memory")!;
    for (const mods of [{}, { ctrlKey: true, shiftKey: true }, { ctrlKey: true, altKey: true }]) {
      from.focus();
      const e = await key(from, "f", mods);
      expect(focused()).toBe(from);
      expect(e.defaultPrevented).toBe(false);
    }
  });

  it("leaves Ctrl+F alone in an editor, and while a drawer is open over the window", async () => {
    h.extra = <Field label="Notes"><div className="cm-editor"><div className="cm-content" tabIndex={0} /></div></Field>;
    await open("#/settings/runs");
    const editor = container.querySelector(".cm-content")!;
    editor.focus();
    expect((await key(editor, "f", { ctrlKey: true })).defaultPrevented).toBe(false);
    expect(focused()).toBe(editor);
    const drawer = doc.createElement("div");
    drawer.setAttribute("class", "drawer");
    body.appendChild(drawer);
    try {
      const from = container.querySelector("#s-memory")!;
      from.focus();
      expect((await key(from, "f", { ctrlKey: true })).defaultPrevented).toBe(false);
      expect(focused()).toBe(from);
    } finally { body.removeChild(drawer); }
  });
});

describe("what it finds", () => {
  it('"memory": Memory for agent runs, Memory per run and Use memory, each with its place under it, in place of the groups', async () => {
    await open("#/settings/runs");
    await type("memory");
    expect(groups()).toEqual([]);
    expect(shown()).toEqual([
      ["Memory for agent runs", "Settings › Runs"],
      ["Memory per run", "Settings › Runs"],
      ["Use memory", "Settings › Runs"],
    ]);
    // the place is a faint line under the name
    expect(results()[0]!.children.map((c) => c.attrs.get("class"))).toEqual(["sw-r-name", "sw-r-place"]);
    const list = side().querySelector("#sw-results")!;
    expect([list.nodeName, list.attrs.get("role")]).toEqual(["UL", "listbox"]);
    expect(field().attrs.get("aria-expanded")).toBe("true");
  });

  it('HT-43: "computer" finds the Computers section first, in Hersir Cloud; Enter opens Hersir Cloud with it in view', async () => {
    const { ComputersSettings } = await import("./ComputersSettings");
    const hosts = await import("../lib/hosts");
    const host = (id: string, name: string, state: "this" | "connected") => ({ id, name, state, offlineSince: null, inbox: 0, message: null, projects: [] });
    hosts.resetHosts();
    hosts.putHosts([host("this", "MacBook", "this"), host("pc", "PC", "connected")]);
    h.cloud = <ComputersSettings />;
    try {
      await open("#/settings/general");
      for (const q of ["computer", "Computers", "comp"]) {
        await type(q);
        expect(shown()[0], q).toEqual(["Computers", "Settings › Hersir Cloud"]);
      }
      await type("computer");
      await press("Enter");
      expect(h.go).toHaveBeenCalledWith({ page: "settings", id: "cloud" });
      // as for any section: its head scrolled into view and highlighted, its first control (Show on PC) focused
      const head = panel("Hersir Cloud").querySelector("#computers > header")!;
      expect(text(head)).toBe("ComputersThe computers whose projects this window can show.");
      await until(() => head.hasAttribute("data-revealed"));
      expect(scrolled.map((x) => x.el)).toContain(head);
      expect(panel("Hersir Cloud").hasAttribute("hidden")).toBe(false);
      expect(focused()?.attrs.get("aria-label")).toBe("Show PC");
    } finally { hosts.resetHosts(); }
  });

  it('"pause" finds Pause all agents, "spend" Spend per run ($), "subscription" Usage › Subscription', async () => {
    await open("#/settings/general");
    await type("pause");
    expect(shown()).toEqual([["Pause all agents", "Settings › Runs"]]);
    await type("spend");
    expect(shown()).toEqual([["Spend per run ($)", "Settings › Runs"]]);
    await type("subscription");
    expect(shown()).toEqual([["Subscription", "Usage"]]);
  });

  it("finds the groups, the items, every section title and every field label, and a field by its one-line description after them", async () => {
    await open("#/settings/general");
    await type("runs");
    // the item Runs, the section Runs and the label Runs at once by name. HT-32: Runs is its own item now, and a place doesn't
    // say Runs twice. HT-91: Use memory's description is about the Chief's chat now, with no "runs" in it
    expect(shown()).toEqual([
      ["Runs", "Settings"],
      ["Runs", "Settings › Runs"],
      ["Runs at once", "Settings › Runs"],
      ["Memory for agent runs", "Settings › Runs"],
    ]);
    // Use memory by its description: "The Chief's chat gets its notes from Memory."
    await type("notes");
    expect(shown()).toEqual([["Use memory", "Settings › Runs"]]);
    await type("chief's chat");
    expect(shown()).toEqual([["Use memory", "Settings › Runs"]]);
    // Data folder by its label, then the section Data by its title and text ("lives in this folder")
    await type("data folder");
    expect(shown()).toEqual([["Data folder", "Settings › General › Data"], ["Data", "Settings › General"]]);
    // a section by its text: "Everything Hersir stores lives in this folder"
    await type("stores");
    expect(shown()).toEqual([["Data", "Settings › General"]]);
    // a switch of a field with more than one, under the field
    await type("run fails");
    expect(shown()).toEqual([["A run fails", "Settings › Notifications › Notify me when"]]);
  });

  it("ignores case and accents, and needs every word of the query", async () => {
    await open("#/settings/runs");
    await type("memory");
    const want = shown();
    for (const q of ["MEMORY", "Mémory", "MÉMORY", "  memory  "]) {
      await type(q);
      expect(shown()).toEqual(want);
    }
    // HT-91: Use memory's description no longer says "runs"
    await type("memory run");
    expect(shown().map(([n]) => n)).toEqual(["Memory for agent runs", "Memory per run"]);
    await type("memory per");
    expect(shown().map(([n]) => n)).toEqual(["Memory per run"]);
    await type("memory zzz");
    expect(shown()).toEqual([]);
    // the start of a word, not anywhere in it
    await type("emory");
    expect(shown()).toEqual([]);
  });

  it("says No setting matches “<query>” when nothing does", async () => {
    await open("#/settings/general");
    await type("zzz");
    expect(results()).toEqual([]);
    expect(groups()).toEqual([]);
    const none = side().querySelector(".sw-none")!;
    expect(text(none)).toBe("No setting matches “zzz”");
    expect(none.attrs.get("role")).toBe("status");
    await type("  zzz qq ");
    expect(text(side().querySelector(".sw-none"))).toBe("No setting matches “zzz qq”");
  });

  it("doesn't search what is drawn over the content (a drawer)", async () => {
    h.over = <div className="drawer"><Field label="Drawer only setting"><input /></Field></div>;
    await open("#/settings/runs");
    await type("drawer only");
    expect(shown()).toEqual([]);
  });

  it("still finds what Settings drew while Usage or Users is open, and only the groups and items before Settings was drawn", async () => {
    await open("#/usage/subscription");
    await type("pause");
    expect(shown()).toEqual([]);
    await type("agents");
    expect(shown()).toEqual([["Agents", "Usage"]]); // HT-32: no Agents and runs item any more
    await type("coding");
    expect(shown()).toEqual([["Coding CLIs", "Settings"]]);
    await act(async () => { root!.unmount(); });
    body.removeChild(container);
    await open("#/settings/general");
    await type("pause"); // Settings is drawn: read now, and remembered
    expect(shown()).toEqual([["Pause all agents", "Settings › Runs"]]);
    await act(async () => { h.setRoute!({ page: "users" }); });
    await tick();
    await type("spend");
    expect(shown()).toEqual([["Spend per run ($)", "Settings › Runs"]]);
  });
});

describe("a setting added later", () => {
  it("is found without a change to the search: a Field added to Settings → Runs", async () => {
    h.extra = <Field label="Night shift for agents" htmlFor="s-night" hint="Runs start only between 22:00 and 6:00"><input id="s-night" className="input" /></Field>;
    await open("#/settings/general");
    await type("night");
    expect(shown()).toEqual([["Night shift for agents", "Settings › Runs"]]);
    await type("between 22");
    expect(shown()).toEqual([["Night shift for agents", "Settings › Runs"]]); // by its hint
    // and opening it works as for the others
    await press("Enter");
    expect(h.go).toHaveBeenCalledWith({ page: "settings", id: "runs" });
    const night = container.querySelector("#s-night")!;
    await until(() => focused() === night);
    expect(fieldNamed("Night shift for agents").hasAttribute("data-revealed")).toBe(true);
  });
});

describe("Up, Down, Enter and a click", () => {
  it("Down and Up move through the results, around at the ends", async () => {
    await open("#/settings/runs");
    await type("memory");
    expect(activeName()).toBe("Memory for agent runs");
    expect(field().attrs.get("aria-activedescendant")).toBe("sw-r-0");
    await press("ArrowDown");
    expect(activeName()).toBe("Memory per run");
    expect(field().attrs.get("aria-activedescendant")).toBe("sw-r-1");
    await press("ArrowDown");
    expect(activeName()).toBe("Use memory");
    await press("ArrowDown");
    expect(activeName()).toBe("Memory for agent runs");
    await press("ArrowUp");
    expect(activeName()).toBe("Use memory");
    await press("ArrowUp");
    expect(activeName()).toBe("Memory per run");
    expect(results().filter((r) => r.attrs.get("aria-selected") === "true")).toHaveLength(1);
    expect(focused()).toBe(field()); // the focus stays in the field
    // a new query starts at the first again
    await type("memory p");
    expect(activeName()).toBe("Memory per run");
  });

  it("keeps Up and Down from moving the caret", async () => {
    await open("#/settings/runs");
    await type("memory");
    expect((await press("ArrowDown")).defaultPrevented).toBe(true);
    expect((await press("ArrowUp")).defaultPrevented).toBe(true);
  });

  it("Enter opens the result's item, scrolls its setting into view, focuses its control and highlights it for about 2 seconds", async () => {
    await open("#/settings/general");
    await type("memory");
    await press("ArrowDown"); // Memory per run
    expect(panel("Runs").hasAttribute("hidden")).toBe(true);
    const e = await press("Enter");
    expect(e.defaultPrevented).toBe(true);
    expect(h.go).toHaveBeenCalledWith({ page: "settings", id: "runs" });
    const input = container.querySelector("#s-memory-run")!;
    await until(() => focused() === input);
    expect(panel("Runs").hasAttribute("hidden")).toBe(false);
    const row = fieldNamed("Memory per run");
    expect(scrolled.map((s) => s.el)).toContain(row);
    expect(scrolled.find((s) => s.el === row)!.opts).toEqual({ block: "center" });
    expect(row.hasAttribute("data-revealed")).toBe(true);
    // only it
    expect(container.querySelectorAll("[data-revealed]")).toEqual([row]);
    await tick(1500);
    expect(row.hasAttribute("data-revealed")).toBe(true);
    await tick(700);
    expect(row.hasAttribute("data-revealed")).toBe(false);
  });

  it("a click opens a result as Enter does: Use memory focuses its switch", async () => {
    await open("#/usage/total");
    await type("pause"); // not drawn yet: nothing; Settings first
    expect(shown()).toEqual([]);
    await act(async () => { h.setRoute!({ page: "settings", id: "general" }); });
    await tick();
    await type("use memory");
    const hit = results()[0]!;
    expect(text(hit.querySelector(".sw-r-name"))).toBe("Use memory");
    await click(hit);
    expect(h.go).toHaveBeenCalledWith({ page: "settings", id: "runs" });
    const box = fieldNamed("Memory").querySelector('input[type="checkbox"]')!;
    await until(() => focused() === box);
    expect(fieldNamed("Memory").hasAttribute("data-revealed")).toBe(true);
    expect(field().value).toBe("use memory"); // the search stays
  });

  it("a result on another page opens its page: Subscription opens Usage → Subscription", async () => {
    await open("#/settings/runs");
    await type("subscription");
    await press("Enter");
    expect(h.go).toHaveBeenCalledWith({ page: "usage", id: "subscription" });
    expect(text(container.querySelector(".usage-page"))).toBe("Usage subscription");
  });

  it("a section title opens its item and scrolls to the section", async () => {
    await open("#/settings/general");
    await type("coding clis");
    // HT-32: the item Coding CLIs first, then its section of the same name
    expect(shown()).toEqual([["Coding CLIs", "Settings"], ["Coding CLIs", "Settings › Coding CLIs"]]);
    await press("ArrowDown");
    await press("Enter");
    expect(h.go).toHaveBeenCalledWith({ page: "settings", id: "clis" });
    const head = panel("Coding CLIs").querySelector(".form-section > header")!;
    await until(() => head.hasAttribute("data-revealed"));
    expect(scrolled.map((s) => s.el)).toContain(head);
    expect(focused()).toBe(container.querySelector("#s-bin")); // its first control
  });

  it("the open item opens nothing new: Enter on a setting in it only scrolls, focuses and highlights", async () => {
    await open("#/settings/runs");
    await type("spend");
    await press("Enter");
    expect(h.go).not.toHaveBeenCalled();
    await until(() => focused() === container.querySelector("#s-usd"));
    expect(fieldNamed("Spend per run ($)").hasAttribute("data-revealed")).toBe(true);
  });
});

describe("Escape", () => {
  it("clears the search and shows the groups again; a second Escape closes the window", async () => {
    await open("#/settings/runs");
    field().focus();
    await type("memory");
    expect(groups()).toEqual([]);
    await press("Escape");
    expect(field().value).toBe("");
    expect(results()).toEqual([]);
    expect(groups()).toHaveLength(3);
    expect(onClose).not.toHaveBeenCalled();
    await press("Escape");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("clears a search that found nothing, and one whose result was opened, from wherever the focus is", async () => {
    await open("#/settings/general");
    field().focus();
    await type("zzz");
    await press("Escape");
    expect(side().querySelector(".sw-none")).toBeNull();
    expect(groups()).toHaveLength(3);
    expect(onClose).not.toHaveBeenCalled();
    await type("spend");
    await press("Enter");
    await until(() => focused() === container.querySelector("#s-usd"));
    await press("Escape"); // the focus is in the content now
    expect(field().value).toBe("");
    expect(groups()).toHaveLength(3);
    expect(onClose).not.toHaveBeenCalled();
    await press("Escape");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes the window at once while the search is empty", async () => {
    await open("#/settings/general");
    field().focus();
    await press("Escape");
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
