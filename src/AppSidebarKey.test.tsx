// GA-291 QA: App closes and opens the sidebar (design/islands/README.md → A sidebar that closes). Ctrl+\ (Cmd+\ on macOS)
// toggles it from any page, also with the focus in a text field, the chat's text box, the Markdown editor or the Editor's
// code, but not from a terminal (xterm), where it stays the shell's; Ctrl+Shift+\ and Ctrl+Alt+\ do nothing. Closed, the
// sidebar goes and the toolbar (SidebarToolbar) shows in its place, its width handed to the page's top bar as
// --side-tools; Close sidebar and Show sidebar do what the key does, and the focus moves to the other one when it was in
// what goes. HT-24: it starts closed, on a fresh profile and on one from before; open is kept on this computer
// (hersir.sidebar.open), the old gizai.sidebar.closed is deleted; the sidebar and the toolbar no longer have New task or
// Search; Search stays Ctrl+K. HT-14: New task is gone, and N opens nothing. A small hook runtime stands in for React (App runs as a
// function, its effects by their deps), as in AppStart.test.tsx; the sidebar, the toolbar, the pages and the api are fakes.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import type { Route } from "./router";

const h = vi.hoisted(() => ({
  slots: [] as unknown[],
  slot: 0,
  effects: [] as { deps?: unknown[]; cleanup?: unknown }[],
  effect: 0,
  queued: [] as (() => void)[],
  route: { page: "tasks" } as { page: string; id?: string },
  listeners: new Map<string, (e: unknown) => void>(),
}));

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = (init: unknown) => {
    const k = h.slot++;
    if (!(k in h.slots)) h.slots[k] = typeof init === "function" ? (init as () => unknown)() : init;
    return [h.slots[k], (v: unknown) => { h.slots[k] = typeof v === "function" ? (v as (x: unknown) => unknown)(h.slots[k]) : v; }];
  };
  const useRef = (current: unknown) => {
    const k = h.slot++;
    if (!(k in h.slots)) h.slots[k] = { current };
    return h.slots[k];
  };
  const useEffect = (f: () => unknown, deps?: unknown[]) => {
    const k = h.effect++;
    const was = h.effects[k];
    if (was && deps && was.deps && deps.length === was.deps.length && deps.every((d, i) => Object.is(d, was.deps![i]))) return;
    h.queued.push(() => {
      if (typeof was?.cleanup === "function") (was.cleanup as () => void)();
      h.effects[k] = { deps, cleanup: f() };
    });
  };
  return {
    ...R,
    useState, useRef, useEffect,
    useCallback: (f: unknown) => f,
    // GA-328: the window's workspace (lib/hosts.ts useWorkspace) is a store: its snapshot as it is
    useSyncExternalStore: (_subscribe: unknown, snapshot: () => unknown) => snapshot(),
    startTransition: (f: () => void) => f(),
  };
});
vi.mock("./router", async (orig) => ({ ...(await orig<object>()), useRoute: () => h.route }));
vi.mock("./api", () => {
  const ok = (v: unknown = null) => () => Promise.resolve(v);
  return {
    appInfo: () => new Promise(() => {}), // never answers: the start's self-test paths stay out of these tests
    exitApp: ok(), selftestReport: ok(), getDoc: ok(), getTask: ok({ descriptionMd: "" }), getTeam: ok({ states: [] }), listRuns: ok([]), saveDoc: ok(),
    updateTask: ok(), listClients: ok([]), listProjects: ok([]), listTasks: ok([]), tourStill: ok(), tourSteps: ok(),
    youId: () => new Promise(() => {}), // GA-374: you on the shown computer; these tests don't look at it
  };
});
vi.mock("./lib/appearance", () => ({ appearanceOf: () => ({}), setAppearance: () => {}, toggleDensity: () => {}, toggleTheme: () => {} }));
vi.mock("./lib/terminals", () => ({ startTerminals: () => {} }));
vi.mock("./lib/windowFocus", () => ({ watchAway: () => () => {} }));
vi.mock("./lib/drawers", () => ({ DrawerHost: function DrawerHost({ children }: { children: ReactNode }) { return children; } }));
vi.mock("./components/Sidebar", () => ({ Sidebar: function Sidebar() { return null; } }));
vi.mock("./components/SidebarToolbar", () => ({ SidebarToolbar: function SidebarToolbar() { return null; } }));
vi.mock("./components/CommandPalette", () => ({ CommandPalette: function CommandPalette() { return null; } }));
vi.mock("./components/CloseGuard", () => ({ CloseGuard: function CloseGuard() { return null; } }));
vi.mock("./pages/TasksPage", () => ({ TasksPage: function TasksPage() { return null; } }));
// HT-35: the chat is in the start (App imports it, not lazily); the real one brings CodeMirror, which needs a real DOM
vi.mock("./pages/ChatPage", () => ({ ChatPage: function ChatPage() { return null; } }));

// ---- the window, the document and localStorage, as much as App's key handler and focus move use ----
type Fake = { closest: (sel: string) => unknown; focus: () => void };
/** An element inside `inside` (".xterm", "input", ".cm-editor", ".side" …): closest() answers for selectors naming it. */
function el(...inside: string[]): Fake {
  const self: Fake = {
    closest: (sel: string) => (sel.split(",").map((s) => s.trim()).some((s) => inside.includes(s)) ? self : null),
    focus: vi.fn(),
  };
  return self;
}
const toggle = el("[data-side-toggle]");
const doc = {
  activeElement: el() as Fake | null,
  onb: false,
  dialog: false,
  body: { dataset: {} as Record<string, string> },
  documentElement: { dataset: {} as Record<string, string> },
  querySelector: (sel: string) => (sel === ".onb" ? (doc.onb ? {} : null) : sel === "[data-side-toggle]" ? toggle : sel === "[role=dialog]" ? (doc.dialog ? {} : null) : null),
};
vi.stubGlobal("document", doc);
vi.stubGlobal("window", {
  location: { hash: "" },
  addEventListener: (type: string, f: (e: unknown) => void) => { h.listeners.set(type, f); },
  removeEventListener: (type: string, f: unknown) => { if (h.listeners.get(type) === f) h.listeners.delete(type); },
});
const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => { store.set(k, String(v)); },
  removeItem: (k: string) => { store.delete(k); },
});

const { default: App } = await import("./App");

type Props = Record<string, unknown> & { children?: ReactNode; className?: string; style?: Record<string, string> };
let tree: ReactElement<Props>;
/** App's render: the hooks in their slots, then the effects whose deps changed (the key handler among them). */
function render(): ReactElement<Props> {
  h.slot = 0; h.effect = 0;
  tree = (App as (p: object) => ReactElement<Props>)({});
  for (const f of h.queued.splice(0)) f();
  return tree;
}
/** A fresh start: nothing in React's slots, localStorage as it is. */
function start(route: Route | { page: string; id?: string } = { page: "tasks" }) {
  h.slots = []; h.effects = []; h.queued = []; h.listeners.clear(); h.route = route as { page: string };
  return render();
}
/** Every element of the tree (the fakes left as elements). */
function all(): ReactElement<Props>[] {
  const walk = (n: ReactNode): ReactElement<Props>[] => {
    if (!n || typeof n !== "object") return [];
    if (Array.isArray(n)) return n.flatMap(walk);
    const e = n as ReactElement<Props>;
    return [e, ...walk(e.props?.children)];
  };
  return walk(tree);
}
const named = (name: string) => all().filter((e) => typeof e.type === "function" && (e.type as { name: string }).name === name);
const app = () => all().find((e) => e.type === "div" && /^app\b/.test(String(e.props.className)))!;
const closed = () => {
  const side = named("Sidebar").length, tools = named("SidebarToolbar").length;
  expect(side + tools, "the sidebar or its toolbar, never both").toBe(1);
  expect(app().props.className === "app side-closed").toBe(tools === 1);
  return tools === 1;
};

type KeyInit = Partial<{ key: string; code: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean; target: Fake; defaultPrevented: boolean }>;
/** A keydown on the window, as the WebView sends it; App drawn again after. Whether App took it (preventDefault). */
function press(init: KeyInit): boolean {
  let prevented = false;
  const e = { key: "\\", code: "Backslash", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, defaultPrevented: false, target: el(), ...init, preventDefault: () => { prevented = true; } };
  const on = h.listeners.get("keydown");
  expect(on, "App listens for keys on the window").toBeTypeOf("function");
  on!(e);
  render();
  return prevented;
}
const ctrlBackslash = (more: KeyInit = {}) => press({ ctrlKey: true, ...more });

beforeEach(() => {
  store.clear(); doc.onb = false; doc.dialog = false; doc.activeElement = el(); (toggle.focus as ReturnType<typeof vi.fn>).mockClear();
});

const OPEN = "hersir.sidebar.open", OLD = "gizai.sidebar.closed";

describe("the sidebar starts closed (HT-24)", () => {
  it("a fresh profile starts closed: the toolbar, not the sidebar, and nothing kept", () => {
    start();
    expect(closed()).toBe(true);
    expect(app().props.style).toEqual({ "--side-tools": "0px" });
    expect(store.size).toBe(0);
  });
  it("a profile from before starts closed too, when it was closed there (gizai.sidebar.closed), and the old key is gone", () => {
    store.set(OLD, "1");
    start();
    expect(closed()).toBe(true);
    expect(store.has(OLD)).toBe(false);
  });
  it("a profile from before that had it open (nothing kept then) starts closed", () => {
    store.set("gizai.sidebar.folded", "agents");
    start();
    expect(closed()).toBe(true);
    expect([...store.keys()]).toEqual(["gizai.sidebar.folded"]);
  });
  it.each(["chat", "tasks", "board", "settings", "editor", "terminal"])("starts closed on '%s' too", (page) => {
    start({ page });
    expect(closed()).toBe(true);
  });
});

describe("Ctrl+\\ opens and closes the sidebar (GA-291, HT-24)", () => {
  it("opens it, the sidebar in the toolbar's place, and closes it again, kept each time", () => {
    start();
    expect(ctrlBackslash()).toBe(true);
    expect(closed()).toBe(false);
    expect(store.get(OPEN)).toBe("1");
    expect(ctrlBackslash()).toBe(true);
    expect(closed()).toBe(true);
    expect(store.has(OPEN)).toBe(false);
    expect(store.has(OLD)).toBe(false);
  });
  it("is Cmd+\\ on macOS", () => {
    start();
    expect(press({ metaKey: true })).toBe(true);
    expect(closed()).toBe(false);
    press({ metaKey: true });
    expect(closed()).toBe(true);
  });
  it("is read by the key's place on other layouts (Backslash typing #), or by the \\ it types", () => {
    start();
    ctrlBackslash({ key: "#" });
    expect(closed()).toBe(false);
    ctrlBackslash({ code: "IntlBackslash" });
    expect(closed()).toBe(true);
  });
  const pages: { page: string; id?: string }[] = [
    { page: "chat" }, { page: "chat", id: "c1" }, { page: "chats" }, { page: "tasks" }, { page: "board" }, { page: "task", id: "t1" },
    { page: "doc", id: "d1" }, { page: "agent", id: "a1" }, { page: "editor" }, { page: "terminal" }, { page: "terminal", id: "s1" }, { page: "memory" },
    { page: "team" }, { page: "usage" }, { page: "settings" }, { page: "clients" }, { page: "client", id: "k1" }, { page: "users" }, { page: "projects" },
    { page: "project", id: "p1" },
  ];
  it.each(pages)("works the same on $page $id", (route) => {
    start(route);
    expect(closed()).toBe(true);
    // the page stays in the main column, which has the width while closed (app.css: .app.side-closed)
    expect(all().some((e) => e.type === "main" && e.props.className === "main")).toBe(true);
    ctrlBackslash();
    expect(closed()).toBe(false);
    ctrlBackslash();
    expect(closed()).toBe(true);
  });
  const fields: [string, Fake][] = [
    ["a text field", el("input")], ["the chat's text box", el("textarea")], ["the Markdown editor", el(".cm-editor", "[contenteditable]")],
    ["the Editor's code", el(".cm-editor", "[contenteditable]")], ["a select", el("select")],
  ];
  it.each(fields)("works with the focus in %s, and types nothing there", (_, target) => {
    start();
    expect(ctrlBackslash({ target })).toBe(true);
    expect(closed()).toBe(false);
    expect(ctrlBackslash({ target })).toBe(true);
    expect(closed()).toBe(true);
  });
  it("in a terminal stays the shell's: the sidebar stays as it is, closed or open, and the key goes on to xterm", () => {
    start();
    const term = el(".xterm", "textarea");
    expect(ctrlBackslash({ target: term })).toBe(false);
    expect(closed()).toBe(true);
    expect(press({ metaKey: true, target: term })).toBe(false);
    expect(closed()).toBe(true);
    ctrlBackslash();
    expect(closed()).toBe(false);
    expect(ctrlBackslash({ target: term })).toBe(false);
    expect(closed()).toBe(false);
    expect(store.get(OPEN)).toBe("1");
  });
  it("Ctrl+Shift+\\ and Ctrl+Alt+\\ (and with Cmd) do nothing", () => {
    start();
    for (const more of [{ ctrlKey: true, shiftKey: true, key: "|" }, { ctrlKey: true, altKey: true }, { metaKey: true, shiftKey: true }, { metaKey: true, altKey: true }]) {
      expect(press(more), JSON.stringify(more)).toBe(false);
      expect(closed()).toBe(true);
    }
    expect(store.size).toBe(0);
  });
  it("\\ alone does nothing (it types a backslash)", () => {
    start();
    expect(press({ target: el("input") })).toBe(false);
    expect(press({})).toBe(false);
    expect(closed()).toBe(true);
  });
  it("leaves a key an editor already handled", () => {
    start();
    expect(ctrlBackslash({ defaultPrevented: true })).toBe(false);
    expect(closed()).toBe(true);
  });
});

describe("Search keeps its key, without a row or a button (HT-24); N opens nothing (HT-14)", () => {
  it("Ctrl+K opens Search with the sidebar closed, and with it open", () => {
    start();
    expect(press({ ctrlKey: true, key: "k", code: "KeyK" })).toBe(true);
    expect(named("CommandPalette")[0]!.props.open).toBe(true);
    expect(closed()).toBe(true);
    press({ ctrlKey: true, key: "k", code: "KeyK" });
    expect(named("CommandPalette")[0]!.props.open).toBe(false);
    ctrlBackslash();
    expect(press({ metaKey: true, key: "k", code: "KeyK" })).toBe(true);
    expect(named("CommandPalette")[0]!.props.open).toBe(true);
    expect(closed()).toBe(false);
  });
  // HT-28 QA: the search icon in the chat's top bar sends lib/palette's SEARCH_EVENT; App opens the same search on it
  it("the search icon's event opens Search as Ctrl+K does, and Ctrl+K closes it again (HT-28)", async () => {
    const { SEARCH_EVENT } = await import("./lib/palette");
    start({ page: "chat" });
    expect(named("CommandPalette")[0]!.props.open).toBe(false);
    const on = h.listeners.get(SEARCH_EVENT);
    expect(on, "App listens for the search icon's event").toBeTypeOf("function");
    on!({ type: SEARCH_EVENT });
    render();
    expect(named("CommandPalette")[0]!.props.open).toBe(true);
    on!({ type: SEARCH_EVENT });
    render();
    expect(named("CommandPalette")[0]!.props.open, "a second click leaves it open").toBe(true);
    press({ ctrlKey: true, key: "k", code: "KeyK" });
    expect(named("CommandPalette")[0]!.props.open).toBe(false);
  });
  it("N opens nothing with the sidebar closed, nor with it open (HT-14)", () => {
    start();
    expect(named("DrawerHost")[0]!.props.request).toBeNull();
    expect(press({ key: "n", code: "KeyN" })).toBe(false);
    expect(named("DrawerHost")[0]!.props.request).toBeNull();
    expect(named("CommandPalette")[0]!.props.open).toBe(false);
    expect(closed()).toBe(true);
    ctrlBackslash();
    expect(press({ key: "n", code: "KeyN" })).toBe(false);
    expect(named("DrawerHost")[0]!.props.request).toBeNull();
    expect(closed()).toBe(false);
  });
  it("App hands neither the sidebar, the toolbar nor Search a New task, nor the sidebar Search, any more", () => {
    start();
    const tools = named("SidebarToolbar")[0]!.props;
    // HT-13: no youId either, as the toolbar no longer counts what waits for you
    expect(Object.keys(tools).sort()).toEqual(["onShow", "onWidth"]);
    ctrlBackslash();
    const side = named("Sidebar")[0]!.props;
    expect(side).not.toHaveProperty("onSearch");
    expect(side).not.toHaveProperty("onNewTask");
    expect(side).toHaveProperty("youId");
    expect(named("CommandPalette")[0]!.props).not.toHaveProperty("onNewTask");
  });
});

describe("Close sidebar and Show sidebar (GA-291)", () => {
  it("Show sidebar opens it and Close sidebar closes it, as the key does, kept each time", () => {
    start();
    (named("SidebarToolbar")[0]!.props.onShow as () => void)();
    render();
    expect(closed()).toBe(false);
    expect(store.get(OPEN)).toBe("1");
    (named("Sidebar")[0]!.props.onClose as () => void)();
    render();
    expect(closed()).toBe(true);
    expect(store.has(OPEN)).toBe(false);
  });
  it("the page's top bar starts after the toolbar: its width goes to --side-tools while closed, and goes when open", () => {
    start();
    (named("SidebarToolbar")[0]!.props.onWidth as (px: number) => void)(44);
    render();
    expect(app().props.style).toEqual({ "--side-tools": "44px" });
    ctrlBackslash();
    expect(app().props.style).toBeUndefined();
  });
  it("moves the focus to Close sidebar when it was in the toolbar, and to Show sidebar when it was in the sidebar", () => {
    start();
    doc.activeElement = el(".side-tools");
    (named("SidebarToolbar")[0]!.props.onShow as () => void)();
    render();
    expect(closed()).toBe(false);
    expect(toggle.focus).toHaveBeenCalledTimes(1);
    doc.activeElement = el(".side");
    ctrlBackslash();
    expect(closed()).toBe(true);
    expect(toggle.focus).toHaveBeenCalledTimes(2);
  });
  it("leaves the focus where it was when it was in the page", () => {
    start();
    doc.activeElement = el("textarea");
    ctrlBackslash();
    ctrlBackslash();
    expect(toggle.focus).not.toHaveBeenCalled();
  });
});

describe("kept on this computer (GA-291, HT-24)", () => {
  it("open, restart: it is open; close, restart: it is closed", () => {
    start();
    ctrlBackslash();
    start();
    expect(closed()).toBe(false);
    (named("Sidebar")[0]!.props.onClose as () => void)();
    render();
    expect(closed()).toBe(true);
    start();
    expect(closed()).toBe(true);
    (named("SidebarToolbar")[0]!.props.onShow as () => void)();
    render();
    start();
    expect(closed()).toBe(false);
  });
  it("opened after the update, a restart keeps it open even though the old key went", () => {
    store.set(OLD, "1");
    start();
    ctrlBackslash();
    expect(store.has(OLD)).toBe(false);
    start();
    expect(closed()).toBe(false);
  });
});
