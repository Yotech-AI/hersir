// GA-328 QA: App and the window's workspace (research 3.11; GA-317's sheet C, C2, C4 and C7). Another computer that can't
// be used shows its offline page in the page island, never its data: the route's page isn't drawn at all, and the project
// the address names is the one marked. A host that went offline while its page was open keeps that page, grayed and taking
// no clicks (inert), under the band, until you go on; then its offline page. While host_select is on its way the page
// area waits. On another computer's workspace the Editor and the Terminal say they work on that computer itself. A new
// workspace (another host, or the host back) draws everything again: the drawer host is keyed on it. A small hook runtime
// stands in for React (App runs as a function, its effects by their deps), as in AppProjectTasks.test.tsx; the store
// (lib/hosts.ts) hands App the workspace each test sets.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import type { Host } from "./types";

const h = vi.hoisted(() => ({
  slots: [] as unknown[],
  slot: 0,
  effects: [] as { deps?: unknown[]; cleanup?: unknown }[],
  effect: 0,
  queued: [] as (() => void)[],
  route: { page: "tasks" } as Record<string, string>,
  listeners: new Map<string, (e: unknown) => void>(),
  ws: null as unknown,
  started: 0,
  left: 0,
  // GA-374 QA: app_info (null: it never answers), and you_id, which goes to the computer the window shows: the hosts it
  // was asked on (the workspace selected then), and its answers (a host left out never answers)
  info: null as Record<string, unknown> | null,
  youAsked: [] as (string | null)[],
  youOf: {} as Record<string, Promise<string>>,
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
  return { ...R, useState, useRef, useEffect, useCallback: (f: unknown) => f, startTransition: (f: () => void) => f() };
});
vi.mock("./router", async (orig) => ({ ...(await orig<object>()), useRoute: () => h.route }));
vi.mock("./api", () => {
  const ok = (v: unknown = null) => () => Promise.resolve(v);
  return {
    appInfo: () => (h.info ? Promise.resolve(h.info) : new Promise(() => {})),
    youId: () => {
      const on = (h.ws as { selected: string | null }).selected;
      h.youAsked.push(on);
      return h.youOf[on ?? "this"] ?? new Promise(() => {});
    },
    exitApp: ok(), selftestReport: ok(), getDoc: ok(), getTask: ok({ descriptionMd: "" }), getTeam: ok({ states: [] }), listRuns: ok([]), saveDoc: ok(),
    updateTask: ok(), listClients: ok([]), listProjects: ok([]), listTasks: ok([]), tourStill: ok(), tourSteps: ok(),
  };
});
vi.mock("./lib/hosts", async () => {
  const real = await vi.importActual<typeof import("./lib/hosts")>("./lib/hosts");
  return {
    workspaceOf: real.workspaceOf,
    useWorkspace: () => real.workspaceOf(h.ws as Parameters<typeof real.workspaceOf>[0]),
    startHosts: () => { h.started++; },
    leaveBand: () => { h.left++; },
    dismissHostError: () => {},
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

const doc = { activeElement: null, body: { dataset: {} as Record<string, string> }, documentElement: { dataset: {} as Record<string, string> },
  querySelector: () => null };
vi.stubGlobal("document", doc);
const win = {
  location: { hash: "" },
  addEventListener: (type: string, f: (e: unknown) => void) => { h.listeners.set(type, f); },
  removeEventListener: (type: string, f: unknown) => { if (h.listeners.get(type) === f) h.listeners.delete(type); },
};
vi.stubGlobal("window", win);
const store = new Map<string, string>();
vi.stubGlobal("localStorage", { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, String(v)); }, removeItem: (k: string) => { store.delete(k); } });

const { default: App } = await import("./App");
const { parseHash } = await import("./router");

type Props = Record<string, unknown> & { children?: ReactNode };
let tree: ReactElement<Props>;
function render() {
  h.slot = 0; h.effect = 0;
  tree = (App as (p: object) => ReactElement<Props>)({});
  for (const f of h.queued.splice(0)) f();
  return tree;
}
function start(hash: string) {
  h.slots = []; h.effects = []; h.queued = []; h.listeners.clear();
  win.location.hash = hash;
  h.route = parseHash(hash) as Record<string, string>;
  render();
}
function goTo(hash: string) {
  win.location.hash = hash;
  h.route = parseHash(hash) as Record<string, string>;
  render();
}
const walk = (n: ReactNode): ReactElement<Props>[] => {
  if (!n || typeof n !== "object") return [];
  if (Array.isArray(n)) return n.flatMap(walk);
  const e = n as ReactElement<Props>;
  return [e, ...walk(e.props?.children)];
};
function all(): ReactElement<Props>[] {
  return walk(tree);
}
type Lazy = { $$typeof: symbol; _payload: { _status: number; _result: unknown }; _init: (p: unknown) => { name: string } };
const isLazy = (t: unknown) => !!t && typeof t === "object" && (t as Lazy).$$typeof === Symbol.for("react.lazy");
/** A component's name; a lazy page's (HT-35: TasksPage is lazy now) once its code is there (React's lazy status 1, its
 * module in _result), "page" before: asking doesn't load a page's code. */
const nameOf = (t: unknown): string => {
  if (typeof t === "function") return (t as { name: string }).name;
  const p = isLazy(t) ? (t as Lazy)._payload : null;
  return p?._status === 1 ? ((p._result as { default: { name: string } }).default.name) : "page";
};
/** Lets a lazy page's code arrive, so nameOf knows it. */
async function resolve(t: unknown) {
  try { (t as Lazy)._init((t as Lazy)._payload); } catch (thrown) { await thrown; }
}
const named = (name: string) => all().filter((e) => (typeof e.type === "function" || isLazy(e.type)) && nameOf(e.type) === name);
const island = () => all().find((e) => typeof e.props?.className === "string" && (e.props.className as string).split(" ").includes("page-island"))!;
/** The route's own page: anything lazy (a page, the board too) or the chat (in the start, HT-35) under the
 * page island's Suspense. */
const pageDrawn = () => {
  // HT-43: only in the page island; the Settings window (lazy too) may be drawn over another computer's offline page
  const under = walk(island());
  return under.some((e) => isLazy(e.type)) || under.some((e) => typeof e.type === "function" && nameOf(e.type) === "ChatPage");
};
/** The Settings window over the page (GA-389): the lazy element App hands the route and onClose. */
const settingsWindow = () => all().filter((e) => isLazy(e.type) && "route" in (e.props ?? {}) && typeof e.props.onClose === "function");

const PROJECTS: Host["projects"] = [
  { id: "p-euqr", key: "EUQR", name: "EU QR", color: null, repoUrl: null },
  { id: "p-ga", key: "GA", name: "Giz AI", color: null, repoUrl: null },
];
const mac: Host = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [{ id: "p-site", key: "SITE", name: "Website", color: null, repoUrl: null }] };
const pc = (over: Partial<Host> = {}): Host => ({ id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 3, message: null, projects: PROJECTS, ...over });
const set = (list: Host[], selected: string | null, more: Record<string, unknown> = {}) => {
  h.ws = { hosts: list, selected, switching: false, epoch: 1, went: null, error: null, ...more };
};

// HT-35: the board (TasksPage) is lazy now: its code is there before the tests, so nameOf names it
set([], null);
start("#/tasks");
await resolve(all().find((e) => isLazy(e.type))!.type);

beforeEach(() => { store.clear(); h.started = 0; h.left = 0; set([], null); });

describe("App on another computer's workspace (GA-328)", () => {
  it("starts the hosts once; HT-43: no rail with two or three computers, on any page, on this computer or another", () => {
    set([mac, pc()], "this");
    start("#/tasks");
    expect(h.started).toBe(1);
    const laptop = pc({ id: "laptop", name: "Laptop", state: "offline", offlineSince: 1 });
    for (const [list, on] of [[[mac, pc()], "this"], [[mac, pc(), laptop], "this"], [[mac, pc(), laptop], "pc"], [[mac, pc(), laptop], "laptop"]] as [Host[], string][]) {
      for (const hash of ["", "#/chat", "#/tasks", "#/board", "#/projects", "#/settings", "#/settings/cloud"]) {
        set(list, on);
        start(hash);
        const where = `${list.length} computers, on ${on}, ${hash || "(start)"}`;
        expect(named("HostRail"), where).toHaveLength(0);
        const app = all().find((e) => typeof e.props?.className === "string" && (e.props.className as string).split(" ").includes("app"))!;
        expect((app.props.className as string).split(" "), where).not.toContain("has-rail");
        expect(all().some((e) => e.props?.["aria-label"] === "Computers" || e.props?.className === "host-rail"), where).toBe(false);
      }
    }
  });

  it("HT-43: the Settings window opens over another computer's offline page too (the chip opens it there), never over a switch", () => {
    set([mac, pc({ state: "offline", offlineSince: 1 })], "pc");
    start("#/settings/cloud");
    expect(named("HostOffline")).toHaveLength(1);
    expect(settingsWindow()).toHaveLength(1);
    expect(settingsWindow()[0].props.route).toEqual({ page: "settings", id: "cloud" });
    expect(pageDrawn()).toBe(false);
    // on PC, connected: over PC's page; while host_select is on its way: none
    set([mac, pc()], "pc");
    start("#/settings/cloud");
    expect(settingsWindow()).toHaveLength(1);
    set([mac, pc()], "pc", { switching: true });
    start("#/settings/cloud");
    expect(settingsWindow()).toHaveLength(0);
    // a page that isn't Settings, Usage or Users: none
    set([mac, pc({ state: "offline", offlineSince: 1 })], "pc");
    start("#/tasks");
    expect(settingsWindow()).toHaveLength(0);
  });

  it("a host that is offline: its offline page in the page island, the clicked project marked, never the route's page", () => {
    set([mac, pc({ state: "offline", offlineSince: 1 })], "pc");
    // HT-35: "" is how Hersir starts (the chat), and #/settings shows the Settings window over the chat; HT-43: over the
    // offline page here (Computers is in it)
    for (const [hash, marked] of [["#/project/p-ga", "p-ga"], ["#/tasks/project/p-euqr", "p-euqr"], ["#/tasks", undefined], ["#/settings", undefined], ["", undefined]] as const) {
      start(hash);
      const off = named("HostOffline");
      expect(off, hash).toHaveLength(1);
      expect((off[0].props.host as Host).id).toBe("pc");
      expect(off[0].props.marked).toBe(marked);
      expect(pageDrawn(), hash).toBe(false);
      expect(named("HostBand")).toHaveLength(0);
      expect(settingsWindow(), hash).toHaveLength(hash === "#/settings" ? 1 : 0);
    }
  });

  it("each state that can't be used gets the offline page; a connected host gets its page", () => {
    for (const state of ["connecting", "remote_off", "old_version", "removed"] as const) {
      set([mac, pc({ state })], "pc");
      start("#/tasks");
      expect(named("HostOffline"), state).toHaveLength(1);
      expect(pageDrawn(), state).toBe(false);
    }
    set([mac, pc()], "pc");
    start("#/tasks");
    expect(named("HostOffline")).toHaveLength(0);
    expect(pageDrawn()).toBe(true);
    // HT-35: and a start (an empty address) gets the chat
    start("");
    expect(named("HostOffline")).toHaveLength(0);
    expect(named("ChatPage")).toHaveLength(1);
  });

  it("PC went offline while its page was open: the band over it, the page kept, grayed and inert; going on leaves the band", () => {
    set([mac, pc({ state: "offline", offlineSince: 5 })], "pc", { went: { hostId: "pc", at: 5 } });
    start("#/tasks");
    const band = named("HostBand");
    expect(band).toHaveLength(1);
    expect(band[0].props.at).toBe(5);
    expect(pageDrawn()).toBe(true);
    expect(named("HostOffline")).toHaveLength(0);
    expect((island().props.className as string).split(" ")).toContain("host-gone");
    expect(island().props.inert).toBe(true);
    // the next page: App leaves the band (the store then has no `went`), and that page is the offline page
    const left = h.left;
    goTo("#/board");
    expect(h.left).toBe(left + 1);
    set([mac, pc({ state: "offline", offlineSince: 5 })], "pc");
    render();
    expect(named("HostBand")).toHaveLength(0);
    expect(named("HostOffline")).toHaveLength(1);
    expect(island().props.inert).toBeUndefined();
  });

  it("while host_select is on its way the page area waits: no page and no offline page", () => {
    set([mac, pc()], "pc", { switching: true });
    start("#/tasks");
    expect(pageDrawn()).toBe(false);
    expect(named("HostOffline")).toHaveLength(0);
  });

  it("a refused switch shows its sentence in the error banner", () => {
    set([mac, pc()], "this", { error: "PC didn't answer." });
    start("#/tasks");
    const banner = all().find((e) => e.props?.className === "error-banner" && e.props.role === "alert");
    expect(banner).toBeDefined();
    expect(JSON.stringify(banner!.props.children)).toContain("PC didn't answer.");
  });

  it("C7 · the Editor and the Terminal on PC's workspace say they work on PC itself; on this computer they are the pages", () => {
    set([mac, pc()], "pc");
    start("#/editor");
    expect(named("HostOnly").map((e) => [e.props.title, e.props.text])).toEqual([["Editor", "The Editor works on PC itself."]]);
    start("#/terminal");
    expect(named("HostOnly").map((e) => [e.props.title, e.props.text])).toEqual([["Terminal", "The terminal works on PC itself."]]);
    set([mac, pc()], "this");
    start("#/editor");
    expect(named("HostOnly")).toHaveLength(0);
    expect(pageDrawn()).toBe(true);
  });

  it("a new workspace draws everything again: the drawer host is keyed on the host and the workspace's starts", () => {
    set([mac, pc()], "pc", { epoch: 4 });
    start("#/tasks");
    const key = (all().find((e) => typeof e.type === "function" && (e.type as { name: string }).name === "DrawerHost") as { key?: string }).key;
    expect(key).toBe("pc:4");
  });
});

// GA-374 QA: you on the computer the window shows (item 5). app_info stays this computer's, so App asks you_id of the
// shown computer each time the workspace changes, and hands that id to the sidebar and the pages for you (the chat, with
// what waits for you, a card, Memory). Never another computer's id. HT-13: the Inbox (TasksPage inboxFor) and the closed
// sidebar's count are gone, so nothing gets an inboxFor and the toolbar no youId.
describe("GA-374 · you on the computer the window shows", () => {
  const flush = async () => { await new Promise((r) => setTimeout(r, 0)); render(); };
  /** The `youId` every element that takes one got, and any `inboxFor` (none since HT-13). */
  const yous = () => {
    const out: Record<string, unknown> = {};
    for (const e of all()) {
      const name = nameOf(e.type);
      if (e.props && "youId" in e.props) out[`${name}.youId`] = e.props.youId;
      if (e.props && "inboxFor" in e.props) out[`${name}.inboxFor`] = e.props.inboxFor;
    }
    return out;
  };
  /** A you_id answer the test settles itself. */
  const later = () => {
    let settle!: (id: string) => void;
    const p = new Promise<string>((r) => { settle = r; });
    return { p, settle };
  };
  beforeEach(() => {
    h.info = { version: "0.0.0", data_dir: "/data", you_id: "you-mac", selftest: false, start_route: null, selftest_mode: null };
    h.youAsked = [];
    h.youOf = { this: Promise.resolve("you-mac"), pc: Promise.resolve("you-pc") };
    // HT-24: the sidebar starts closed; these look at the open sidebar's count, opened before this start
    store.set("hersir.sidebar.open", "1");
  });

  it("on PC's workspace the chat and the views for you use PC's you_id; back on MacBook, MacBook's own", async () => {
    set([mac, pc()], "this");
    start("#/chat");
    await flush();
    expect(yous()).toEqual({ "Sidebar.youId": "you-mac", "ChatPage.youId": "you-mac" });

    // the window moves to PC: while host_select is on its way nothing is asked, and no view gets MacBook's id
    const asked = h.youAsked.length;
    set([mac, pc()], "pc", { switching: true, epoch: 1 });
    render();
    await flush();
    expect(h.youAsked.length).toBe(asked);
    expect(yous()["Sidebar.youId"]).toBe("");
    // host_select answered: you_id goes to PC, and the chat and the sidebar are for you on PC
    set([mac, pc()], "pc", { switching: false, epoch: 2 });
    render();
    expect(h.youAsked.slice(asked)).toEqual(["pc"]);
    await flush();
    expect(yous()).toEqual({ "Sidebar.youId": "you-pc", "ChatPage.youId": "you-pc" });
    // the pages for you on PC: a chat, a card, Memory
    for (const hash of ["#/chat", "#/task/t1", "#/memory"]) {
      goTo(hash);
      await flush();
      const got = Object.entries(yous()).filter(([k]) => k.endsWith(".youId") && !k.startsWith("Sidebar"));
      expect(got.length, hash).toBeGreaterThan(0);
      expect(got.every(([, v]) => v === "you-pc"), `${hash}: ${JSON.stringify(got)}`).toBe(true);
    }

    // back on MacBook's own workspace: MacBook's own at once (before its answer), and read again from MacBook
    goTo("#/chat");
    const before = h.youAsked.length;
    set([mac, pc()], "this", { epoch: 3 });
    render();
    expect(yous()).toEqual({ "Sidebar.youId": "you-mac", "ChatPage.youId": "you-mac" });
    expect(h.youAsked.slice(before)).toEqual(["this"]);
    await flush();
    expect(yous()).toEqual({ "Sidebar.youId": "you-mac", "ChatPage.youId": "you-mac" });
  });

  it("the closed sidebar's toolbar (how it starts, HT-24) takes no you_id (HT-13); the chat gets PC's", async () => {
    store.delete("hersir.sidebar.open");
    set([mac, pc()], "pc", { epoch: 1 });
    start("#/chat");
    await flush();
    expect(named("SidebarToolbar")).toHaveLength(1);
    expect(yous()).toEqual({ "ChatPage.youId": "you-pc" });
  });

  it("reads you_id again each time the workspace changes, not once at start", async () => {
    set([mac, pc()], "pc", { epoch: 1 });
    start("#/chat");
    await flush();
    expect(h.youAsked).toEqual(["pc"]);
    // a render with the same workspace asks nothing
    render();
    await flush();
    expect(h.youAsked).toEqual(["pc"]);
    // PC back after it was offline: a new workspace (epoch), asked again
    set([mac, pc()], "pc", { epoch: 2 });
    render();
    await flush();
    expect(h.youAsked).toEqual(["pc", "pc"]);
    set([mac, pc()], "this", { epoch: 3 });
    render();
    set([mac, pc()], "pc", { epoch: 4 });
    render();
    await flush();
    expect(h.youAsked).toEqual(["pc", "pc", "this", "pc"]);
  });

  it("PC's late answer after the window went back to MacBook is never used on MacBook's workspace", async () => {
    const slow = later();
    h.youOf.pc = slow.p;
    set([mac, pc()], "pc", { epoch: 1 });
    start("#/chat");
    await flush();
    expect(yous()["ChatPage.youId"]).toBe("");
    set([mac, pc()], "this", { epoch: 2 });
    render();
    await flush();
    slow.settle("you-pc");
    await flush();
    expect(yous()).toEqual({ "Sidebar.youId": "you-mac", "ChatPage.youId": "you-mac" });
  });

  it("a PC that refuses you_id (an older Hersir) gets no one's id on its workspace, never MacBook's", async () => {
    h.youOf.pc = Promise.reject(new Error("Update Hersir on PC to do this from here."));
    h.youOf.pc.catch(() => {});
    set([mac, pc()], "pc", { epoch: 1 });
    start("#/chat");
    await flush();
    expect(yous()).toEqual({ "Sidebar.youId": "", "ChatPage.youId": "" });
  });
});
