// GA-178 QA: what is on screen while a page's code loads the first time. React itself renders App here (react-dom/client,
// so React.lazy, Suspense and useRoute's transition really run) into a small stand-in DOM, as StreamParses.test.tsx does:
// there is no DOM library in the project. Every page but ChatPage is a fake whose code arrives only when the test lets
// it (its vi.mock factory waits), so a test sees the screen in between. HT-35: Hersir opens on the chat (ChatPage is in
// the start, there at once); the board (TasksPage) loads like every other page; #/inbox opens the chat (HT-13). A page opened from another
// page leaves that page and the sidebar as they are until the new page draws: no empty page area flashes. At start, a
// deep link to a page leaves the page area empty (no spinner) until its code arrives. Ctrl+K and N work while a page
// loads. The api, the sidebar, the palette, the drawers and the self-test are fakes; the fake self-test notes when it is
// loaded. A page's code, once there, stays for the rest of this file, as in the app: the tests run in this order.
import { act } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

// ---- a stand-in DOM, as much of it as React DOM and App use ----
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
  removeChild(c: FakeNode) { this.childNodes.splice(this.childNodes.indexOf(c), 1); c.parentNode = null; return c; }
  setAttribute(k: string, v: unknown) { this.attrs.set(k, String(v)); }
  removeAttribute(k: string) { this.attrs.delete(k); }
  getAttribute(k: string) { return this.attrs.get(k) ?? null; }
  hasAttribute(k: string) { return this.attrs.has(k); }
  addEventListener(type: string, f: (e: unknown) => void, opt?: boolean | { capture?: boolean }) {
    const capture = typeof opt === "boolean" ? opt : !!opt?.capture;
    this.listeners.set(type, [...(this.listeners.get(type) ?? []), { f, capture }]);
  }
  removeEventListener(type: string, f: (e: unknown) => void) { this.listeners.set(type, (this.listeners.get(type) ?? []).filter((l) => l.f !== f)); }
  contains(n: FakeNode | null) { for (let x = n; x; x = x.parentNode) if (x === this) return true; return false; }
  // App's keys (HT-14: N opens nothing any more; it opened the New task drawer). GA-389 QA: a selector of
  // simple parts (.class or [attr=value], comma-separated) finds the nodes under this one, as the Settings window and App
  // look for a dialog or a drawer; any other selector finds nothing.
  closest() { return null; }
  querySelectorAll(sel: string): FakeNode[] {
    const parts = sel.split(",").map((x) => x.trim());
    const match = (n: FakeNode) => parts.some((part) => {
      const cls = /^\.([\w-]+)$/.exec(part);
      if (cls) return (n.attrs.get("class") ?? "").split(/\s+/).includes(cls[1]!);
      const attr = /^\[([\w-]+)=["']?([^"'\]]+)["']?\]$/.exec(part);
      return !!attr && n.attrs.get(attr[1]!) === attr[2];
    });
    return this.all().slice(1).filter((n) => n.nodeType === 1 && match(n));
  }
  querySelector(sel: string) { return this.querySelectorAll(sel)[0] ?? null; }
  focus() {}
  blur() {}
  /** This node and every node under it, in document order. */
  all(): FakeNode[] { return [this, ...this.childNodes.flatMap((c) => c.all())]; }
  createElement(tag: string) { return new FakeNode(1, tag.toUpperCase(), this); }
  createElementNS(ns: string, tag: string) { return new FakeNode(1, tag, this, ns); }
  createTextNode(t: string) { const n = new FakeNode(3, "#text", this); n.nodeValue = t; return n; }
}
const doc = new FakeNode(9, "#document", null);
const body = doc.createElement("body");
doc.appendChild(body);

// the window: its hash, and its hashchange and keydown listeners (useRoute's and App's). As in a browser, setting the hash
// fires hashchange a moment later, and only when the hash changes.
const winListeners = new Map<string, Set<(e: unknown) => void>>();
let hash = "";
const win = {
  document: doc, event: undefined, HTMLIFrameElement: class {}, devicePixelRatio: 1,
  // GA-389 QA: the Settings window closes on Escape a moment after the key, once what is above it had its turn
  setTimeout: (f: () => void, ms?: number) => setTimeout(f, ms), clearTimeout: (t: ReturnType<typeof setTimeout>) => clearTimeout(t),
  location: {
    get hash() { return hash; },
    set hash(v: string) {
      const next = v.startsWith("#") ? v : `#${v}`;
      if (next === hash) return;
      hash = next;
      setTimeout(() => emit("hashchange", { type: "hashchange" }), 0);
    },
  },
  addEventListener(type: string, f: (e: unknown) => void) { if (!winListeners.has(type)) winListeners.set(type, new Set()); winListeners.get(type)!.add(f); },
  removeEventListener(type: string, f: (e: unknown) => void) { winListeners.get(type)?.delete(f); },
};
const emit = (type: string, e: unknown) => { for (const f of [...(winListeners.get(type) ?? [])]) f(e); };
Object.assign(doc, { body, documentElement: body, activeElement: body, defaultView: win });
vi.stubGlobal("window", win);
vi.stubGlobal("document", doc);
// HT-24: the sidebar starts closed; these look at the open sidebar (the page it marks), opened before this start
const kept = new Map<string, string>([["hersir.sidebar.open", "1"]]);
vi.stubGlobal("localStorage", { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => { kept.set(k, String(v)); }, removeItem: (k: string) => { kept.delete(k); } });
(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

// ---- the fakes ----
const h = vi.hoisted(() => {
  const gates = new Map<string, { promise: Promise<void>; open: () => void }>();
  const gate = (name: string) => {
    let g = gates.get(name);
    if (!g) { let open = () => {}; const promise = new Promise<void>((r) => { open = r; }); g = { promise, open }; gates.set(name, g); }
    return g;
  };
  /** Each module App asked for after its start: a page's code, or the self-test. */
  const loaded: string[] = [];
  /** A lazy page's module: noted when App asks for it, there when the test opens its gate. The page shows its name and props. */
  const page = async (name: string) => {
    loaded.push(name);
    await gate(name).promise;
    const { createElement } = await import("react");
    const Page = (p: Record<string, unknown>) =>
      createElement("section", { className: "page" }, [name, p.id, p.view, p.tab, p.archive ? "archive" : ""].filter(Boolean).join(" "));
    return { [name]: Page };
  };
  return { gate, loaded, page, info: {} as Record<string, unknown> };
});

vi.mock("./api", () => {
  const ok = (v: unknown = null) => () => Promise.resolve(v);
  return {
    appInfo: () => Promise.resolve(h.info), exitApp: ok(), selftestReport: ok(), tourStill: ok(), tourSteps: ok(),
    youId: () => Promise.resolve((h.info as { you_id?: string } | null)?.you_id ?? ""), // GA-374: this computer's own here
    getDoc: ok(), getTask: ok({ descriptionMd: "" }), getTeam: ok({ states: [] }), listRuns: ok([]), saveDoc: ok(), updateTask: ok(),
    listClients: ok([]), listProjects: ok([]), listTasks: ok([]),
    // HT-148: the window asks about a phone's request by itself (PairRequests in App), listening to remote-changed
    onRemoteChanged: () => Promise.resolve(() => {}), remotePairRequestAnswer: ok(),
  };
});
vi.mock("./selftest", () => { h.loaded.push("selftest"); return {}; });
vi.mock("./lib/appearance", () => ({ appearanceOf: () => ({}), setAppearance: () => {}, toggleDensity: () => {}, toggleTheme: () => {} }));
vi.mock("./lib/terminals", () => ({ startTerminals: () => {} }));
vi.mock("./lib/drawers", async () => {
  const { createElement, Fragment } = await import("react");
  return { DrawerHost: ({ request, children }: { request: { kind: string } | null; children: unknown }) =>
    createElement(Fragment, null, children as never, request ? createElement("aside", { className: "drawer" }, `drawer ${request.kind}`) : null) };
});
// the sidebar shows the page it marks as open
vi.mock("./components/Sidebar", async () => {
  const { createElement } = await import("react");
  return { Sidebar: ({ route }: { route: { page: string } }) => createElement("nav", { className: "sidebar" }, `at ${route.page}`) };
});
vi.mock("./components/CommandPalette", async () => {
  const { createElement } = await import("react");
  return { CommandPalette: ({ open }: { open: boolean }) => (open ? createElement("div", { className: "palette" }, "palette") : null) };
});
vi.mock("./components/CloseGuard", () => ({ CloseGuard: () => null }));
// HT-35: the chat is in the start, there at once; it shows its id, or that it is the archive (#/chats)
vi.mock("./pages/ChatPage", async () => {
  const { createElement } = await import("react");
  return { ChatPage: (p: { id?: string; archive?: boolean }) =>
    createElement("section", { className: "page" }, ["ChatPage", p.id, p.archive ? "archive" : ""].filter(Boolean).join(" ")) };
});
// the board: lazy now (HT-35), its code there when the test lets it. HT-13: no page takes inboxFor any more; one that
// still got it would show "Inbox"
vi.mock("./pages/TasksPage", async () => {
  h.loaded.push("TasksPage");
  await h.gate("TasksPage").promise;
  const { createElement } = await import("react");
  return { TasksPage: (p: { inboxFor?: string; initialView?: string }) =>
    createElement("section", { className: "page" }, p.inboxFor !== undefined ? "Inbox" : `TasksPage ${p.initialView ?? ""}`.trim()) };
});
vi.mock("./pages/Placeholder", () => h.page("Placeholder"));
vi.mock("./pages/ClientsPage", () => h.page("ClientsPage"));
vi.mock("./pages/ClientPage", () => h.page("ClientPage"));
vi.mock("./pages/UsersPage", () => h.page("UsersPage"));
vi.mock("./pages/ProjectsPage", () => h.page("ProjectsPage"));
vi.mock("./pages/ProjectPage", () => h.page("ProjectPage"));
vi.mock("./pages/TaskPage", () => h.page("TaskPage"));
vi.mock("./pages/DocPage", () => h.page("DocPage"));
vi.mock("./pages/TeamPage", () => h.page("TeamPage"));
vi.mock("./pages/SettingsPage", () => h.page("SettingsPage"));
vi.mock("./pages/AgentPage", () => h.page("AgentPage"));
vi.mock("./pages/UsagePage", () => h.page("UsagePage"));
vi.mock("./pages/MemoryPage", () => h.page("MemoryPage"));
vi.mock("./pages/EditorPage", () => h.page("EditorPage"));
vi.mock("./pages/TerminalPage", () => h.page("TerminalPage"));
vi.mock("./pages/DocsPage", () => h.page("DocsPage"));

const { createRoot } = await import("react-dom/client");
const { createElement } = await import("react");
const { default: App } = await import("./App");

// ---- helpers ----
// One turn of the event loop for React, the hash and the module loader. A timer tick is about 16 ms on Windows, so the
// helpers wait for what they wait for rather than for a number of ticks: at most 1.5 s, well within a test's time, and
// the check after them then fails.
const tick = () => act(async () => { await new Promise((r) => setTimeout(r, 0)); });
async function until(done: () => boolean) {
  const end = Date.now() + 1500;
  await tick();
  while (!done() && Date.now() < end) await tick();
}
let container: FakeNode;
let root: ReturnType<typeof createRoot> | null = null;
/** Gizai started at `at` (a hash), with appInfo's answer `info`; its start has run, as far as `ready` says. */
async function start(at: string, info: Record<string, unknown> = {}, ready = () => true) {
  hash = at;
  h.info = { version: "0.0.0", data_dir: "/data", you_id: "you", selftest: false, start_route: null, selftest_mode: null, ...info };
  container = doc.createElement("div");
  body.appendChild(container);
  root = createRoot(container as unknown as HTMLElement);
  await act(async () => { root!.render(createElement(App)); });
  for (let i = 0; i < 5; i++) await tick(); // appInfo's answer and what App does with it
  await until(ready);
}
/** The text a node shows: React hides what a Suspense fallback replaces with display: none, and keeps it in the DOM. */
const visible = (n: FakeNode): string => n.nodeType === 3 ? n.nodeValue ?? "" : n.style.display === "none" ? "" : n.childNodes.map(visible).join("");
/** The page area: the page's island in App's <main> (GA-290, design/islands), "" when it is empty. */
const pageArea = () => {
  const main = container.all().find((n) => n.nodeName === "MAIN")!;
  expect(main.childNodes.map((n) => n.attrs.get("class"))).toEqual(["page-island"]);
  return main.childNodes[0]!;
};
const shown = () => visible(pageArea());
const sidebar = () => visible(container.all().find((n) => n.nodeName === "NAV")!);
const byClass = (c: string) => container.all().filter((n) => n.attrs.get("class") === c);
/** What the Settings window shows (GA-389), "" when it is closed. */
const inWindow = () => byClass("sw").map(visible).join("");
/** Whether page `name`'s code has been asked for: React has drawn the new route by then, and found it missing. */
const asked = (name: string) => () => h.loaded.includes(name);
/** Whether the page area shows `text`. */
const showing = (text: string) => () => shown() === text;
/** Goes to `to` as a sidebar link, a card or a notification does (it sets the hash), until `then` holds. */
async function go(to: string, then: () => boolean) { await act(async () => { win.location.hash = to; }); await until(then); }
/** The code of page `name` arrives; waits until `then` holds. */
async function arrive(name: string, then: () => boolean) { await act(async () => { h.gate(name).open(); }); await until(then); }
async function key(k: string, ctrlKey: boolean, then: () => boolean) {
  await act(async () => {
    const e = { type: "keydown", key: k, ctrlKey, metaKey: false, altKey: false, target: body, defaultPrevented: false, preventDefault() { e.defaultPrevented = true; } };
    emit("keydown", e);
  });
  await until(then);
}

afterEach(async () => {
  if (root) await act(async () => { root!.unmount(); });
  root = null;
  container?.parentNode?.removeChild(container);
  h.loaded.length = 0;
});

describe("opening a page the first time (GA-178, HT-35)", () => {
  // HT-35: Hersir starts with an empty address, so it opens on the chat; #/ and an address that isn't a page are the chat too
  it.each([[""], ["#/"], ["#/nothing-here"]])("a start at %j shows the chat at once, and loads no other page and no self-test", async (at) => {
    await start(at);
    expect(shown()).toBe("ChatPage");
    expect(sidebar()).toBe("at chat");
    expect(h.loaded).toEqual([]);
  });

  it("a start at a chat's own address (a reload on it) shows that chat at once", async () => {
    await start("#/chat/c1");
    expect(shown()).toBe("ChatPage c1");
    expect(sidebar()).toBe("at chat");
    expect(h.loaded).toEqual([]);
  });

  // HT-35: the sidebar's Tasks item (and the closed sidebar's toolbar) set #/tasks or #/board, as a link does
  it("keeps the chat and the sidebar as they are while the board's code loads, then shows the board", async () => {
    await start("");
    await go("#/board", asked("TasksPage"));
    // the board's code was asked for, and until it is there the chat stays: no empty page area
    expect(h.loaded).toEqual(["TasksPage"]);
    expect(shown()).toBe("ChatPage");
    expect(sidebar()).toBe("at chat");

    await arrive("TasksPage", showing("TasksPage board"));
    expect(shown()).toBe("TasksPage board");
    expect(sidebar()).toBe("at board");
  });

  it("opens a page whose code has loaded at once, the next time and with other props", async () => {
    await start("");
    await go("#/tasks", showing("TasksPage"));
    expect(shown()).toBe("TasksPage");
    expect(sidebar()).toBe("at tasks");
    // HT-13: #/inbox, an old link, opens the chat
    await go("#/inbox", showing("ChatPage"));
    expect(shown()).toBe("ChatPage");
    expect(sidebar()).toBe("at chat");
    await go("#/chat/c2", showing("ChatPage c2"));
    expect(shown()).toBe("ChatPage c2");
    await go("#/chats", showing("ChatPage archive"));
    expect(shown()).toBe("ChatPage archive");
    await go("#/board", showing("TasksPage board"));
    expect(shown()).toBe("TasksPage board");
    // an address that isn't a page, set while Hersir runs, shows the chat too
    await go("#/nothing-here", showing("ChatPage"));
    expect(shown()).toBe("ChatPage");
    expect(sidebar()).toBe("at chat");
    expect(h.loaded).toEqual([]);
  });

  // a reload keeps its address: Hersir started at #/board or #/tasks shows that page once its code is there
  it.each([["#/board", "TasksPage board", "board"], ["#/tasks", "TasksPage", "tasks"]])("a start at %s shows %j, not the chat", async (at, text, page) => {
    await start(at, {}, showing(text));
    expect(shown()).toBe(text);
    expect(sidebar()).toBe(`at ${page}`);
    expect(hash).toBe(at);
  });

  // HT-13: the Inbox is gone; Hersir started at #/inbox (a bookmark, an old link) or #/inbox/project/<id> shows the chat
  it.each(["#/inbox", "#/inbox/project/p1"])("a start at %s shows the chat (HT-13)", async (at) => {
    await start(at, {}, showing("ChatPage"));
    expect(shown()).toBe("ChatPage");
    expect(sidebar()).toBe("at chat");
  });

  // GA-389: #/usage, its page before, opens the Settings window over the chat now (below); a project's Docs page is a page
  it("at start, a deep link to a page leaves the page area empty, with no spinner, until its code arrives", async () => {
    await start("#/devdocs/p1", {}, asked("DocsPage"));
    expect(h.loaded).toEqual(["DocsPage"]);
    expect(pageArea().childNodes).toEqual([]);
    expect(sidebar()).toBe("at devdocs");

    await arrive("DocsPage", showing("DocsPage p1"));
    expect(shown()).toBe("DocsPage p1");
  });

  // HT-35: Hersir starts with an empty address (the chat); HERSIR_ROUTE still decides the first page
  it("a start route (HERSIR_ROUTE, scripts' deep links) keeps the chat until the page's code is there, and loads no self-test", async () => {
    await start("", { start_route: "memory/shared" }, asked("MemoryPage"));
    expect(h.loaded).toEqual(["MemoryPage"]);
    expect(shown()).toBe("ChatPage");

    await arrive("MemoryPage", showing("MemoryPage"));
    expect(shown()).toBe("MemoryPage");
    expect(sidebar()).toBe("at memory");
    expect(h.loaded).not.toContain("selftest");
  });

  it("a start route to the board (HERSIR_ROUTE=board) shows the board, the code already there", async () => {
    await start("", { start_route: "board" }, showing("TasksPage board"));
    expect(hash).toBe("#/board");
    expect(shown()).toBe("TasksPage board");
    expect(sidebar()).toBe("at board");
  });

  // GA-389: Settings, this test's page before, is in the Settings window now: its item's code loads in the window, over the
  // board, and N opens no drawer while the window is open (HT-14: nor anywhere; the window's own tests are below)
  it("Ctrl+K works while the Settings window's item loads, N opens no drawer while the window is open, and the item shows in it when it arrives", async () => {
    await start("#/board", {}, showing("TasksPage board"));
    await go("#/settings/appearance", asked("SettingsPage"));
    expect(shown()).toBe("TasksPage board");
    expect(byClass("sw")).toHaveLength(1);

    const palettes = (n: number) => () => byClass("palette").length === n;
    await key("k", true, palettes(1));
    expect(byClass("palette")).toHaveLength(1);
    await key("k", true, palettes(0));
    expect(byClass("palette")).toHaveLength(0);
    await key("n", false, () => byClass("drawer").length > 0);
    expect(byClass("drawer")).toHaveLength(0);
    expect(shown()).toBe("TasksPage board");

    await arrive("SettingsPage", () => inWindow().includes("SettingsPage appearance"));
    expect(inWindow()).toContain("SettingsPage appearance");
    expect(shown()).toBe("TasksPage board");
    await key("n", false, () => byClass("drawer").length > 0);
    expect(byClass("drawer")).toHaveLength(0);
    await key("k", true, palettes(1));
    expect(byClass("palette")).toHaveLength(1);
  });

  // from the chat (HT-35; the board before) to each other page in turn, as a person clicks through the sidebar and a card:
  // each page's first open leaves the page before it on screen, a page already loaded (the task's Changes) opens at once
  const WALK: [string, string, string][] = [
    ["#/team", "TeamPage", "TeamPage"],
    ["#/clients", "ClientsPage", "ClientsPage"],
    ["#/client/k1", "ClientPage", "ClientPage k1"],
    ["#/projects", "ProjectsPage", "ProjectsPage"],
    // a project's first tab (HT-80: its Coordinator's, no view in the address), then its Overview and its Time tracking tab
    // (GA-331): the page already loaded, they open at once
    ["#/project/p1", "ProjectPage", "ProjectPage p1"],
    ["#/project/p1/overview", "", "ProjectPage p1 overview"],
    ["#/project/p1/time", "", "ProjectPage p1 time"],
    ["#/doc/d1", "DocPage", "DocPage d1"],
    ["#/task/t1", "TaskPage", "TaskPage t1 card"],
    ["#/task/t1/changes", "", "TaskPage t1 changes"],
    ["#/agent/a1", "AgentPage", "AgentPage a1"],
    ["#/editor", "EditorPage", "EditorPage"],
    ["#/editor/home/me/site", "", "EditorPage home/me/site"],
    ["#/terminal", "TerminalPage", "TerminalPage"],
    ["#/board", "", "TasksPage board"],
    ["#/", "", "ChatPage"],
  ];
  it("each other page's first open leaves the page before it on screen until its code arrives", async () => {
    await start("");
    let before = "ChatPage";
    for (const [to, page, text] of WALK) {
      await go(to, page ? asked(page) : showing(text));
      if (page) {
        expect(h.loaded.at(-1), to).toBe(page);
        expect(shown(), `${to} while its code loads`).toBe(before);
        await arrive(page, showing(text));
      }
      expect(shown(), to).toBe(text);
      before = text;
    }
    expect(h.loaded).toEqual(WALK.map(([, page]) => page).filter(Boolean));
  }, 15_000);
});

// GA-389 QA: the Settings window, with React running App. Its addresses (#/settings/<tab>, #/usage/<tab>, #/users) open it
// over the page you were on, which stays as it was (the page area and the sidebar); Escape goes back to that page, with its
// address; Ctrl+, opens it at Settings → General; N opens no drawer (HT-14: there is no New task); Hersir started at one of its
// addresses shows it over the chat (HT-35; over Tasks before). Its items' code (SettingsPage, UsagePage, UsersPage) is a
// gated fake, as the pages above. Close and a click on the dimmed app call the same close as Escape
// (src/components/SettingsWindow.test.tsx checks they do).
describe("the Settings window (GA-389)", () => {
  /** Goes to `to`, and lets item `name`'s code arrive if it hasn't yet, until the window shows `text`. */
  async function openAt(to: string, name: string, text: string) {
    await go(to, () => inWindow().includes(text) || h.loaded.includes(name));
    await arrive(name, () => inWindow().includes(text));
    expect(inWindow()).toContain(text);
  }
  const escape = (then: () => boolean) => key("Escape", false, then);
  const attr = (n: FakeNode | undefined, k: string) => n?.attrs.get(k);
  const inSw = () => byClass("sw")[0]?.all() ?? [];

  it("opens over the page you were on, which stays as it was behind it, and Escape goes back to that page with its address", async () => {
    await start("#/board");
    await go("#/task/t1/changes", showing("TaskPage t1 changes"));
    await arrive("TaskPage", showing("TaskPage t1 changes"));
    await openAt("#/usage/agents", "UsagePage", "UsagePage agents");
    expect(hash).toBe("#/usage/agents");
    expect(shown()).toBe("TaskPage t1 changes");
    expect(sidebar()).toBe("at task");
    // a dialog, modal, named by its header's Settings, with the X
    const sw = byClass("sw")[0];
    expect([attr(sw, "role"), attr(sw, "aria-modal"), attr(sw, "aria-labelledby")]).toEqual(["dialog", "true", "sw-name"]);
    expect(inSw().find((n) => attr(n, "id") === "sw-name")?.textContent).toBe("Settings");
    expect(inSw().filter((n) => n.nodeName === "BUTTON" && attr(n, "aria-label") === "Close")).toHaveLength(1);
    // the scrim (the dimmed app) is outside <main>, so the page under it is the one it was
    expect(byClass("sw-scrim")).toHaveLength(1);
    expect(container.all().find((n) => n.nodeName === "MAIN")?.all()).not.toContain(sw);

    await escape(() => hash === "#/task/t1/changes" && byClass("sw").length === 0);
    expect(hash).toBe("#/task/t1/changes");
    expect(byClass("sw")).toHaveLength(0);
    expect(shown()).toBe("TaskPage t1 changes");
    expect(sidebar()).toBe("at task");
  });

  it("an item's link opens it in the window, the page under it unchanged, and Escape still goes back to that page", async () => {
    await start("#/board");
    await openAt("#/settings/general", "SettingsPage", "SettingsPage general");
    const links = inSw().filter((n) => n.nodeName === "A");
    expect(links.map((a) => [a.textContent, attr(a, "href")])).toEqual([
      ["Usage", "#/usage/subscription"], ["Subscription", "#/usage/subscription"], ["Total", "#/usage/total"], ["Agents", "#/usage/agents"], ["Projects", "#/usage/projects"],
      ["Users", "#/users"],
      ["Settings", "#/settings/general"], ["General", "#/settings/general"], ["Appearance", "#/settings/appearance"], ["Notifications", "#/settings/notifications"],
      ["Coding CLIs", "#/settings/clis"], ["Defaults", "#/settings/defaults"], ["Runs", "#/settings/runs"], ["Team", "#/settings/team"],
      ["GitHub and Bitbucket", "#/settings/github"], ["Hersir Cloud", "#/settings/cloud"],
    ]);
    // a link sets the address, as a click on it does
    for (const [to, name, text] of [["#/settings/github", "SettingsPage", "SettingsPage github"], ["#/usage/projects", "UsagePage", "UsagePage projects"], ["#/users", "UsersPage", "UsersPage"]] as const) {
      await openAt(to, name, text);
      expect(shown(), to).toBe("TasksPage board");
      expect(sidebar(), to).toBe("at board");
      const on = inSw().filter((n) => attr(n, "aria-current") === "page");
      expect(on.map((a) => attr(a, "href")), to).toEqual([to]);
    }
    await escape(() => hash === "#/board" && byClass("sw").length === 0);
    expect(hash).toBe("#/board");
    expect(byClass("sw")).toHaveLength(0);
  });

  it("Ctrl+, opens it at Settings → General over the page you were on", async () => {
    await start("#/tasks", {}, showing("TasksPage"));
    await key(",", true, () => hash === "#/settings/general");
    expect(hash).toBe("#/settings/general");
    await arrive("SettingsPage", () => inWindow().includes("SettingsPage general"));
    expect(inWindow()).toContain("SettingsPage general");
    expect(shown()).toBe("TasksPage");
    expect(sidebar()).toBe("at tasks");
    // Ctrl+, again from another item goes to General
    await openAt("#/usage/total", "UsagePage", "UsagePage total");
    await key(",", true, () => hash === "#/settings/general");
    expect(hash).toBe("#/settings/general");
    await escape(() => hash === "#/tasks" && byClass("sw").length === 0);
    expect(hash).toBe("#/tasks");
  });

  it("N opens no drawer while it is open, nor once it has closed (HT-14: no New task)", async () => {
    await start("#/board");
    await openAt("#/users", "UsersPage", "UsersPage");
    await key("n", false, () => byClass("drawer").length > 0);
    expect(byClass("drawer")).toHaveLength(0);
    await escape(() => hash === "#/board" && byClass("sw").length === 0);
    await key("n", false, () => byClass("drawer").length > 0);
    expect(byClass("drawer")).toHaveLength(0);
    expect(hash).toBe("#/board");
  });

  it("Escape leaves it open while a drawer shows above it", async () => {
    // HT-14: N opens no drawer any more; the self-test's open:project does (the New project drawer)
    await start("#/board", { selftest_mode: "open:project" }, () => byClass("drawer").length > 0);
    expect(byClass("drawer").map((n) => n.textContent)).toEqual(["drawer project"]);
    await openAt("#/settings/appearance", "SettingsPage", "SettingsPage appearance");
    expect(byClass("drawer")).toHaveLength(1);
    await escape(() => hash !== "#/settings/appearance");
    expect(hash).toBe("#/settings/appearance");
    expect(byClass("sw")).toHaveLength(1);
  });

  // HT-35: over the chat, and closing it shows the chat (#/chat); over Tasks before
  it("Hersir started at one of its addresses (HERSIR_ROUTE) shows it over the chat, and Escape goes to the chat", async () => {
    await start("", { start_route: "settings/appearance" }, () => byClass("sw").length > 0);
    await arrive("SettingsPage", () => inWindow().includes("SettingsPage appearance"));
    expect(hash).toBe("#/settings/appearance");
    expect(inWindow()).toContain("SettingsPage appearance");
    expect(shown()).toBe("ChatPage");
    expect(sidebar()).toBe("at chat");
    await escape(() => byClass("sw").length === 0);
    expect(hash).toBe("#/chat");
    expect(shown()).toBe("ChatPage");
    expect(sidebar()).toBe("at chat");
  });

  it.each([
    ["#/settings/appearance", "SettingsPage", "SettingsPage appearance"],
    ["#/usage/agents", "UsagePage", "UsagePage agents"],
    ["#/users", "UsersPage", "UsersPage"],
  ])("a deep link to %s at start shows it over the chat too, and Escape goes to the chat", async (at, name, text) => {
    await start(at, {}, () => byClass("sw").length > 0);
    await arrive(name, () => inWindow().includes(text));
    expect(inWindow()).toContain(text);
    expect(shown()).toBe("ChatPage");
    expect(sidebar()).toBe("at chat");
    await escape(() => byClass("sw").length === 0);
    expect(hash).toBe("#/chat");
    expect(shown()).toBe("ChatPage");
  });
});
