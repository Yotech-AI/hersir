// GA-391 QA: your name at the bottom of the sidebar (YouMenu.tsx) and the menu it opens. React itself renders it here
// (react-dom/client, so its state, refs and effects really run) into a small stand-in DOM, as AppPageSwitch.test.tsx does:
// there is no DOM library in the project. The stand-in passes events as a browser does (the window's capture listeners,
// then down to the target and up again, then the window's own), tracks the focus (document.activeElement, back on the body
// when the focused element leaves the page) and finds [role="menuitem"]. The people (useData) and go() are fakes.
// What a browser does by itself (Enter or Space on a focused button clicks it; Tab moves the focus on) is not stood in for:
// the browser check in the card's QA comment covers those.
import { act } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Person } from "../types";

// ---- a stand-in DOM, as much of it as React DOM and YouMenu use ----
const HTML = "http://www.w3.org/1999/xhtml";
type Listener = { f: (e: unknown) => void; capture: boolean };
class FakeNode {
  childNodes: FakeNode[] = [];
  parentNode: FakeNode | null = null;
  attrs = new Map<string, string>();
  listeners = new Map<string, Listener[]>();
  style: Record<string, unknown> = { setProperty(k: string, v: string) { (this as Record<string, unknown>)[k] = v; }, removeProperty() {} };
  dataset: Record<string, string> = {};
  nodeValue: string | null = null;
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
  closest() { return null; }
  /** Simple selectors only: `.class`, `[attr=value]` or a tag, comma-separated. */
  querySelectorAll(sel: string): FakeNode[] {
    const parts = sel.split(",").map((x) => x.trim());
    const match = (n: FakeNode) => parts.some((part) => {
      const cls = /^\.([\w-]+)$/.exec(part);
      if (cls) return (n.attrs.get("class") ?? "").split(/\s+/).includes(cls[1]!);
      const attr = /^\[([\w-]+)=["']?([^"'\]]+)["']?\]$/.exec(part);
      if (attr) return n.attrs.get(attr[1]!) === attr[2];
      return n.nodeName.toLowerCase() === part.toLowerCase();
    });
    return this.all().slice(1).filter((n) => n.nodeType === 1 && match(n));
  }
  querySelector(sel: string) { return this.querySelectorAll(sel)[0] ?? null; }
  focus() { doc.activeElement = this; }
  blur() { if (doc.activeElement === this) doc.activeElement = body; }
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
  activeElement: FakeNode | null = null;
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);

const winListeners: { type: string; f: (e: unknown) => void; capture: boolean }[] = [];
const win = {
  document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1,
  setTimeout: (f: () => void, ms?: number) => setTimeout(f, ms), clearTimeout: (t: ReturnType<typeof setTimeout>) => clearTimeout(t),
  location: { hash: "#/tasks" },
  addEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    winListeners.push({ type, f, capture: typeof opt === "boolean" ? opt : !!opt?.capture });
  },
  removeEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    const i = winListeners.findIndex((l) => l.type === type && l.f === f && l.capture === capture);
    if (i >= 0) winListeners.splice(i, 1);
  },
};
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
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

// ---- the fakes ----
const h = vi.hoisted(() => ({ people: null as Person[] | null, go: vi.fn(), fetched: 0 }));
vi.mock("../api", () => ({ listUsers: () => { h.fetched++; return Promise.resolve(h.people ?? []); } }));
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => Promise<unknown>) => { void fetch(); return { data: h.people, error: null, reload: () => {}, setData: () => {} }; },
}));
vi.mock("../router", async (orig) => ({ ...(await orig<object>()), go: h.go }));

const { createRoot } = await import("react-dom/client");
const { createElement } = await import("react");
const { YouMenu } = await import("./YouMenu");

const person = (id: string, name: string, email?: string | null): Person => ({ id, name, handle: name.toLowerCase(), email, openTasks: 0 });
const JEFFREY = person("u1", "Jeffrey Sevinga", "jeffrey@example.com");
const ANNA = person("u2", "Anna", null);

// ---- helpers ----
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
/** Something else on the page, outside the menu: a plain row, and a field that takes the focus. */
let elsewhere: FakeNode;
let field: FakeNode;
async function show(youId = "u1") {
  container = doc.createElement("div");
  elsewhere = doc.createElement("div");
  field = doc.createElement("input");
  body.appendChild(elsewhere);
  body.appendChild(field);
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(createElement(YouMenu, { youId })); });
}
const tick = () => act(async () => { await new Promise((r) => setTimeout(r, 5)); });
const text = (n: FakeNode | null | undefined) => (n?.textContent ?? "").replace(/\s+/g, " ").trim();
const cls = (n: FakeNode) => (n.attrs.get("class") ?? "").split(/\s+/);
const button = () => container.querySelector(".you-btn")!;
const menu = () => container.querySelector(".you-menu");
const items = () => menu()?.querySelectorAll('[role="menuitem"]') ?? [];
const labelOf = (n: FakeNode) => text(n.childNodes.find((c) => c.nodeName === "SPAN" && !cls(c).includes("kbd")));
const focused = () => doc.activeElement;
const focusedLabel = () => (focused() && items().includes(focused()!) ? labelOf(focused()!) : focused() === button() ? "(button)" : "(elsewhere)");
const click = (n: FakeNode) => act(async () => { dispatch(n, "mousedown"); dispatch(n, "mouseup"); dispatch(n, "click"); });
const key = async (n: FakeNode, k: string) => { let e: Ev | null = null; await act(async () => { e = dispatch(n, "keydown", { key: k }); }); return e! as Ev; };
/** A key where the focus is, as the browser sends it. */
const press = (k: string) => key(focused()!, k);
const open = async () => { await click(button()); expect(menu()).not.toBeNull(); };

beforeEach(() => { h.people = [ANNA, JEFFREY]; h.go.mockReset(); h.fetched = 0; doc.activeElement = body; });
afterEach(async () => {
  await act(async () => { root?.unmount(); });
  root = null;
  for (const n of [container, elsewhere, field]) if (n?.parentNode) body.removeChild(n);
});

describe("the button at the bottom of the sidebar", () => {
  it("is your avatar (your initials, round), your name and a chevron at the right, as one row", async () => {
    await show();
    const b = button();
    expect(b.nodeName).toBe("BUTTON");
    expect(cls(b)).toEqual(["nav-item", "you-btn"]);
    const kids = b.childNodes.filter((c) => c.nodeType === 1);
    expect(kids.map((c) => c.nodeName.toLowerCase())).toEqual(["span", "span", "svg"]);
    expect(cls(kids[0]!)).toEqual(["avatar"]); // a person's avatar is a circle; an agent's has the "agent" class
    expect(text(kids[0]!)).toBe("JS");
    expect(text(kids[1]!)).toBe("Jeffrey Sevinga");
    expect(kids[2]!.attrs.get("class")).toContain("lucide-chevrons-up-down");
    expect(h.fetched).toBeGreaterThan(0); // the people come from the users list (list_users)
  });
  it("says it opens a menu, closed at first, named by your name and with your email in its tooltip", async () => {
    await show();
    const b = button();
    expect(b.attrs.get("type")).toBe("button");
    expect(b.attrs.get("aria-haspopup")).toBe("menu");
    expect(b.attrs.get("aria-expanded")).toBe("false");
    expect(b.attrs.get("aria-controls")).toBeUndefined();
    expect(b.attrs.get("aria-label")).toBe("Jeffrey Sevinga");
    expect(b.attrs.get("title")).toBe("Jeffrey Sevinga, jeffrey@example.com");
    expect(menu()).toBeNull();
  });
  it("shows the name of the person whose id is youId, not another person's", async () => {
    await show("u2");
    expect(text(button().childNodes[1])).toBe("Anna");
    expect(button().attrs.get("aria-label")).toBe("Anna");
    expect(button().attrs.get("title")).toBe("Anna");
  });
  it.each([
    ["no people yet", null, "u1"],
    ["no such person", [ANNA], "u1"],
    ["an empty name", [person("u1", "  ")], "u1"],
    ["another computer's workspace before it answers (youId empty)", [ANNA, JEFFREY], ""],
  ])("shows You with %s", async (_, people, youId) => {
    h.people = people as Person[] | null;
    await show(youId as string);
    expect(text(button().childNodes[1])).toBe("You");
    expect(button().attrs.get("aria-label")).toBe("You");
    await open();
    expect(text(menu()!.querySelector(".you-who"))).toBe("You");
  });
});

describe("the menu", () => {
  it("opens on a click, just above the button in the same wrapper, with your name and email at its top, then a line, then Usage, Team, Users and Settings", async () => {
    await show();
    await open();
    const m = menu()!;
    expect(m.attrs.get("role")).toBe("menu");
    expect(m.attrs.get("id")).toBe("you-menu");
    expect(cls(m)).toEqual(["pop", "you-menu"]);
    // the menu comes before the button in the wrapper (.you-wrap is position: relative; the menu sits at bottom: 100% + 6px)
    expect(container.querySelector(".you-wrap")!.childNodes.filter((c) => c.nodeType === 1)).toEqual([m, button()]);
    const parts = m.childNodes.filter((c) => c.nodeType === 1);
    expect(cls(parts[0]!)).toEqual(["you-who"]);
    expect(parts[0]!.childNodes.map(text)).toEqual(["Jeffrey Sevinga", "jeffrey@example.com"]);
    expect(parts[1]!.attrs.get("role")).toBe("separator");
    expect(parts.slice(2).map(labelOf)).toEqual(["Usage", "Team", "Users", "Settings"]);
    expect(button().attrs.get("aria-expanded")).toBe("true");
    expect(button().attrs.get("aria-controls")).toBe("you-menu");
  });
  it("has no email line for a person without an email", async () => {
    await show("u2");
    await open();
    expect(menu()!.querySelector(".you-who")!.childNodes.map(text)).toEqual(["Anna"]);
  });
  it("gives each item the sidebar's old Company icon, and Settings its shortcut at the right: Ctrl , here", async () => {
    await show();
    await open();
    const icons = items().map((i) => (i.childNodes[0]!.attrs.get("class") ?? "").split(" ").find((c) => c.startsWith("lucide-")));
    expect(icons).toEqual(["lucide-chart-column", "lucide-network", "lucide-users", "lucide-settings"]);
    expect(items().map((i) => text(i.querySelector(".kbd")) || null)).toEqual([null, null, null, "Ctrl ,"]);
    // the shortcut is the item's last part, after its name
    const settings = items()[3]!;
    expect(cls(settings.childNodes[settings.childNodes.length - 1]!)).toEqual(["kbd"]);
  });
  it("puts the focus on its first item, Usage; its items are buttons Tab skips (tabindex -1)", async () => {
    await show();
    await open();
    expect(focusedLabel()).toBe("Usage");
    expect(items().map((i) => [i.nodeName, i.attrs.get("type"), i.attrs.get("tabindex")])).toEqual(Array(4).fill(["BUTTON", "button", "-1"]));
  });
  it.each([
    ["Usage", { page: "usage" }], ["Team", { page: "team" }], ["Users", { page: "users" }], ["Settings", { page: "settings" }],
  ])("%s goes to its page, closes the menu and gives the focus back to the button", async (label, route) => {
    await show();
    await open();
    await click(items().find((i) => labelOf(i) === label)!);
    expect(h.go).toHaveBeenCalledTimes(1);
    expect(h.go).toHaveBeenCalledWith(route);
    expect(menu()).toBeNull();
    expect(focused()).toBe(button());
    expect(button().attrs.get("aria-expanded")).toBe("false");
  });
});

describe("the menu by keyboard", () => {
  it("↓ and ↑ move through the items and wrap at both ends", async () => {
    await show();
    await open();
    const seen = [focusedLabel()];
    for (let i = 0; i < 4; i++) { await press("ArrowDown"); seen.push(focusedLabel()); }
    expect(seen).toEqual(["Usage", "Team", "Users", "Settings", "Usage"]);
    const back = [focusedLabel()];
    for (let i = 0; i < 4; i++) { await press("ArrowUp"); back.push(focusedLabel()); }
    expect(back).toEqual(["Usage", "Settings", "Users", "Team", "Usage"]);
  });
  it("Home and End jump to the first and last item; the arrows' and these keys' own work (scrolling) is prevented", async () => {
    await show();
    await open();
    expect((await press("End")).defaultPrevented).toBe(true);
    expect(focusedLabel()).toBe("Settings");
    expect((await press("Home")).defaultPrevented).toBe(true);
    expect(focusedLabel()).toBe("Usage");
    expect((await press("ArrowDown")).defaultPrevented).toBe(true);
    expect((await press("ArrowUp")).defaultPrevented).toBe(true);
  });
  it("leaves other keys alone: Enter and Space click the focused item as on any button", async () => {
    await show();
    await open();
    await press("ArrowDown");
    expect((await press("Enter")).defaultPrevented).toBe(false);
    expect((await press(" ")).defaultPrevented).toBe(false);
    expect(focusedLabel()).toBe("Team");
    expect(menu()).not.toBeNull();
    // the browser's click on the focused button, which Enter makes
    await click(focused()!);
    expect(h.go).toHaveBeenCalledWith({ page: "team" });
    expect(focused()).toBe(button());
  });
  it("↓ on the button opens it at Usage, ↑ at Settings", async () => {
    await show();
    button().focus();
    expect((await press("ArrowDown")).defaultPrevented).toBe(true);
    expect(focusedLabel()).toBe("Usage");
    await press("Escape");
    expect(focused()).toBe(button());
    await press("ArrowUp");
    expect(menu()).not.toBeNull();
    expect(focusedLabel()).toBe("Settings");
  });
  it("other keys on the closed button don't open it", async () => {
    await show();
    button().focus();
    await press("a");
    await press("ArrowLeft");
    expect(menu()).toBeNull();
  });
  it("Escape closes it and gives the focus back to the button, and nothing else on the page gets that Escape", async () => {
    await show();
    const escapes: string[] = [];
    const others = (e: unknown) => { if ((e as { key?: string }).key === "Escape") escapes.push("Escape"); };
    win.addEventListener("keydown", others); // App's keys and the Settings window listen on the window too
    try {
      await open();
      await press("ArrowDown");
      const e = await press("Escape");
      expect(menu()).toBeNull();
      expect(focused()).toBe(button());
      expect(e.defaultPrevented).toBe(true);
      expect(escapes).toEqual([]);
      // closed, Escape is the page's again
      await press("Escape");
      expect(escapes).toEqual(["Escape"]);
    } finally { win.removeEventListener("keydown", others); }
  });
  it("Tab closes it and puts the focus on the button, so the browser's Tab goes on from there", async () => {
    await show();
    await open();
    await press("ArrowDown");
    const e = await press("Tab");
    expect(e.defaultPrevented).toBe(false);
    expect(menu()).toBeNull();
    expect(focused()).toBe(button());
    expect(h.go).not.toHaveBeenCalled();
  });
});

describe("closing the menu", () => {
  it("a click outside it closes it, and the focus goes back to the button when the click left it nowhere", async () => {
    await show();
    await open();
    await click(elsewhere);
    expect(menu()).toBeNull();
    await tick();
    expect(focused()).toBe(button());
    expect(h.go).not.toHaveBeenCalled();
  });
  it("a click outside on something that takes the focus closes it and leaves the focus there", async () => {
    await show();
    await open();
    await act(async () => { dispatch(field, "mousedown"); field.focus(); dispatch(field, "click"); });
    expect(menu()).toBeNull();
    await tick();
    expect(focused()).toBe(field);
  });
  it("a click inside it (on your name at its top) leaves it open", async () => {
    await show();
    await open();
    await click(menu()!.querySelector(".you-who")!);
    expect(menu()).not.toBeNull();
    expect(h.go).not.toHaveBeenCalled();
  });
  it("another click on the button closes it, with the focus on the button", async () => {
    await show();
    await open();
    await click(button());
    expect(menu()).toBeNull();
    expect(focused()).toBe(button());
    // and once more opens it again
    await open();
    expect(focusedLabel()).toBe("Usage");
  });
  it("leaving the window (blur) closes it", async () => {
    await show();
    await open();
    await act(async () => { for (const l of winListeners.filter((x) => x.type === "blur")) l.f({ type: "blur" }); });
    expect(menu()).toBeNull();
  });
  it("its window listeners go with it once it is closed", async () => {
    await show();
    const before = winListeners.length;
    await open();
    expect(winListeners.length).toBeGreaterThan(before);
    await press("Escape");
    expect(winListeners.length).toBe(before);
  });
});
