// GA-178 QA: how Gizai starts. A normal start never loads the self-test (src/selftest.ts); a test run loads it before its
// first step (GIZAI_SELFTEST_MODE=steps: and appearance:, the tour's capture) or probe (GIZAI_SELFTEST, each mode
// scripts/ui-test.sh and close-save-test.sh use), and the probes run and report as before. Every route shows its page as
// before: the chat (ChatPage, HT-35; the board before) at once, every other page, TasksPage too, through React.lazy, in one Suspense whose
// fallback is nothing (no spinner). A hash change sets the route in a transition, so React keeps the page you came from
// on screen while the next one loads. A small hook runtime stands in for React (App runs as a function, its effects by
// hand); the api, the components, the pages and the self-test are fakes, and the fake self-test notes when it is loaded.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { Suspense, type ReactElement, type ReactNode } from "react";

const h = vi.hoisted(() => ({
  effects: [] as (() => unknown)[],
  log: [] as string[],
  sets: [] as { value: unknown; transition: boolean }[],
  transition: false,
  info: {} as Record<string, unknown>,
  listeners: new Map<string, () => void>(),
}));

vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  return {
    ...R,
    useState: (init: unknown) => [typeof init === "function" ? (init as () => unknown)() : init, (value: unknown) => { h.sets.push({ value, transition: h.transition }); }],
    useEffect: (f: () => unknown) => { h.effects.push(f); },
    // GA-291: App keeps the closed sidebar's toggle in a useCallback and whether the focus was in what goes in a useRef
    useCallback: <T,>(f: T) => f,
    useRef: (current: unknown) => ({ current }),
    // GA-328: the window's workspace (lib/hosts.ts useWorkspace) is a store: its snapshot as it is
    useSyncExternalStore: (_subscribe: unknown, snapshot: () => unknown) => snapshot(),
    startTransition: (f: () => void) => { h.transition = true; try { f(); } finally { h.transition = false; } },
  };
});
vi.mock("./api", () => {
  const ok = (v: unknown = null) => () => Promise.resolve(v);
  return {
    appInfo: () => { h.log.push("appInfo"); return Promise.resolve(h.info); },
    exitApp: (code: number) => { h.log.push(`exitApp ${code}`); return Promise.resolve(); },
    selftestReport: (json: { ready?: boolean; errors?: string[] }) => { h.log.push(`report ready=${json.ready} errors=${JSON.stringify(json.errors ?? null)}`); return Promise.resolve(); },
    getDoc: ok(), getTask: ok({ descriptionMd: "" }), getTeam: ok({ states: [] }), listRuns: ok([]), saveDoc: ok(), updateTask: ok(),
    listClients: ok([]), listProjects: ok([]), listTasks: ok([]), tourStill: ok(), tourSteps: ok(),
    // GA-374: you on the shown computer, this computer's own here
    youId: () => Promise.resolve((h.info as { you_id?: string } | null)?.you_id ?? ""),
  };
});
// the self-test, made again for each test (beforeEach), so each test sees whether its start loaded it
const fakeSelftest = () => {
  h.log.push("selftest loaded");
  const probe = (name: string) => async (...args: unknown[]) => {
    h.log.push(`${name} ${JSON.stringify(args.filter((a) => typeof a === "string" || Array.isArray(a)))}`);
    return { ok: true, moved: true, saved: true, editor_closed: true };
  };
  return Object.fromEntries(["runSteps", "appearanceProbe", "boardSummaryProbe", "changesProbe", "chatArchiveProbe", "chatDraftProbe", "chatProbe", "closeSaveProbe", "coordinatorsProbe", "docProbe", "dragProbe",
    "editorProbe", "memoryEmptyProbe", "memoryProbe", "pasteProbe", "reviewBlockProbe", "runProbe", "screenshotsProbe", "teamProbe", "terminalProbe", "usageProbe", "waitingHideProbe"]
    .map((n) => [n, probe(n)]));
};
vi.mock("./lib/appearance", () => ({ appearanceOf: (spec: string) => ({ spec }), setAppearance: (a: unknown) => { h.log.push(`setAppearance ${JSON.stringify(a)}`); }, toggleDensity: () => {}, toggleTheme: () => {} }));
vi.mock("./lib/terminals", () => ({ startTerminals: () => { h.log.push("startTerminals"); } }));
vi.mock("./lib/drawers", () => ({ DrawerHost: ({ children }: { children: ReactNode }) => children }));
vi.mock("./components/Sidebar", () => ({ Sidebar: () => null }));
vi.mock("./components/CommandPalette", () => ({ CommandPalette: () => null }));
vi.mock("./components/CloseGuard", () => ({ CloseGuard: () => null }));
vi.mock("./pages/TasksPage", () => ({ TasksPage: function TasksPage() { return null; } }));
vi.mock("./pages/Placeholder", () => ({ Placeholder: function Placeholder() { return null; } }));
vi.mock("./pages/ClientsPage", () => ({ ClientsPage: function ClientsPage() { return null; } }));
vi.mock("./pages/ClientPage", () => ({ ClientPage: function ClientPage() { return null; } }));
vi.mock("./pages/UsersPage", () => ({ UsersPage: function UsersPage() { return null; } }));
vi.mock("./pages/ProjectsPage", () => ({ ProjectsPage: function ProjectsPage() { return null; } }));
vi.mock("./pages/ProjectPage", () => ({ ProjectPage: function ProjectPage() { return null; } }));
vi.mock("./pages/TaskPage", () => ({ TaskPage: function TaskPage() { return null; } }));
vi.mock("./pages/DocPage", () => ({ DocPage: function DocPage() { return null; } }));
vi.mock("./pages/TeamPage", () => ({ TeamPage: function TeamPage() { return null; } }));
vi.mock("./pages/SettingsPage", () => ({ SettingsPage: function SettingsPage() { return null; } }));
vi.mock("./pages/AgentPage", () => ({ AgentPage: function AgentPage() { return null; } }));
vi.mock("./pages/ChatPage", () => ({ ChatPage: function ChatPage() { return null; } }));
vi.mock("./pages/UsagePage", () => ({ UsagePage: function UsagePage() { return null; } }));
vi.mock("./pages/MemoryPage", () => ({ MemoryPage: function MemoryPage() { return null; } }));
vi.mock("./pages/EditorPage", () => ({ EditorPage: function EditorPage() { return null; } }));
vi.mock("./pages/TerminalPage", () => ({ TerminalPage: function TerminalPage() { return null; } }));

const ready: string[] = [];
const fakeWindow = {
  location: { hash: "" },
  addEventListener: (type: string, f: () => void) => { h.listeners.set(type, f); },
  removeEventListener: (type: string) => { h.listeners.delete(type); },
};
const fakeDocument = {
  body: { dataset: {} as Record<string, string> },
  documentElement: { dataset: {} as Record<string, string> },
  querySelector: () => ({}),
};
Object.defineProperty(fakeDocument.body.dataset, "ready", { set: (v: string) => { ready.push(v); h.log.push(`ready ${v}`); }, get: () => ready.at(-1) });
vi.stubGlobal("window", fakeWindow);
vi.stubGlobal("document", fakeDocument);

beforeEach(() => {
  vi.resetModules();
  vi.doMock("./selftest", fakeSelftest);
  h.effects = []; h.log = []; h.sets = []; h.listeners.clear();
  fakeWindow.location.hash = "";
});

/** App's first render at `hash`: its tree; its effects ran, and the start went as far as it goes for `info`. */
async function start(info: Record<string, unknown>, hash = "", done = (log: string[]) => log.includes("ready 1")) {
  h.log = []; h.sets = []; ready.length = 0;
  h.info = { version: "0.0.0", data_dir: "/data", you_id: "you", selftest: false, start_route: null, selftest_mode: null, ...info };
  fakeWindow.location.hash = hash;
  const { default: App } = await import("./App");
  // as React calls it: with its props, none here (main.tsx passes onboarding: false when the onboarding doesn't wait, GA-164)
  const tree = (App as (props: object) => ReactElement)({});
  for (const f of h.effects.splice(0)) f();
  await vi.waitFor(() => { if (!done(h.log)) throw new Error(`not done: ${h.log.join(" | ")} ${JSON.stringify(h.sets.at(-1))}`); }, { timeout: 3000, interval: 10 });
  await new Promise((r) => setTimeout(r, 50)); // anything a start does after that, it does by now
  return tree;
}
const ended = (log: string[]) => log.some((l) => l.startsWith("exitApp"));

/** The Suspense element in the page area, and the element it shows. */
type Area = ReactElement<{ fallback: ReactNode; children: ReactElement }>;
function pageArea(tree: ReactElement): { suspense: Area; page: ReactElement } {
  const find = (n: ReactNode): Area | null => {
    if (!n || typeof n !== "object") return null;
    if (Array.isArray(n)) return n.map(find).find(Boolean) ?? null;
    const el = n as ReactElement<{ children?: ReactNode }>;
    return el.type === Suspense ? (el as Area) : find(el.props?.children);
  };
  const suspense = find(tree);
  expect(suspense, "a Suspense in the page area").not.toBeNull();
  return { suspense: suspense!, page: suspense!.props.children };
}
/** Each named element of the tree (a component by its name, a tag by itself): whether it sits inside the page area's Suspense. */
function placed(tree: ReactElement): Map<string, boolean> {
  const at = new Map<string, boolean>();
  const walk = (n: ReactNode, inside: boolean) => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach((c) => walk(c, inside)); return; }
    const el = n as ReactElement<{ children?: ReactNode }>;
    const name = el.type === Suspense ? "Suspense" : typeof el.type === "function" ? el.type.name : typeof el.type === "string" ? el.type : "";
    if (name) at.set(name, inside);
    walk(el.props?.children, inside || el.type === Suspense);
  };
  walk(tree, false);
  return at;
}
type Lazy = { $$typeof: symbol; _payload: unknown; _init: (p: unknown) => (...a: unknown[]) => unknown };
const LAZY = Symbol.for("react.lazy");
/** The component a lazy page resolves to (React's lazy holds its loader in _payload and resolves with _init). */
async function resolveLazy(type: unknown): Promise<string> {
  const lazy = type as Lazy;
  try { return lazy._init(lazy._payload).name; } catch (thrown) { await thrown; }
  return lazy._init(lazy._payload).name;
}

describe("a normal start", () => {
  it("never loads the self-test, and marks the page ready", async () => {
    await start({});
    expect(h.log).toEqual(["startTerminals", "appInfo", "ready 1"]);
  });

  it("with a start route goes there, still without the self-test", async () => {
    await start({ start_route: "memory/graph" });
    expect(fakeWindow.location.hash).toBe("#/memory/graph");
    expect(h.log).not.toContain("selftest loaded");
  });

  it("opens a drawer for open:<kind> or sets the light theme without the self-test", async () => {
    await start({ selftest_mode: "open:project" });
    expect(h.sets).toContainEqual({ value: { kind: "project" }, transition: false });
    expect(h.log).not.toContain("selftest loaded");
    await start({ selftest_mode: "theme:light" });
    expect(fakeDocument.documentElement.dataset.theme).toBe("light");
    expect(h.log).not.toContain("selftest loaded");
  });
});

describe("a test run", () => {
  it("steps: loads the self-test before its first step, then marks the page ready", async () => {
    await start({ selftest_mode: "steps:#/settings/github;#s-bb-email" });
    expect(h.log).toEqual(["startTerminals", "appInfo", "selftest loaded", 'runSteps [["#/settings/github","#s-bb-email"]]', "ready 1"]);
  });

  it("appearance:<spec>;<steps> sets the appearance, then loads the self-test for the steps", async () => {
    await start({ selftest_mode: "appearance:theme=light;#/board;wait:200" });
    expect(h.log).toEqual(["startTerminals", "appInfo", 'setAppearance {"spec":"theme=light"}', "selftest loaded", 'runSteps [["#/board","wait:200"]]', "ready 1"]);
  });

  it("appearance:<spec> without steps loads no self-test", async () => {
    await start({ selftest_mode: "appearance:theme=light" });
    expect(h.log).not.toContain("selftest loaded");
  });

  // each start in scripts/ui-test.sh and scripts/close-save-test.sh: its route, its mode and the probe it runs
  it.each([
    ["board", "", "dragProbe []"],
    ["task/t1", "", 'editorProbe ["t1"]'],
    ["doc/d1", "", 'docProbe ["d1"]'],
    ["team", "", "teamProbe []"],
    ["task/t1", "run", 'runProbe ["t1"]'],
    ["chat", "chat", "chatProbe []"],
    ["usage", "", "usageProbe []"],
    ["chat", "archive", "chatArchiveProbe []"],
    // HT-48: the Coordinators on screen (prep_coordinators' data)
    ["chat", "coordinators", "coordinatorsProbe []"],
    // HT-62: Hide for later (prep_chats' data), then a restart on the same WebKit storage
    ["chat", "waiting-hide-a", 'waitingHideProbe ["a"]'],
    ["chat", "waiting-hide-b", 'waitingHideProbe ["b"]'],
    // HT-85: the Chief chat's text box keeps its draft (prep_chats' data), then a restart on the same WebKit storage
    ["chat", "draft-a", 'chatDraftProbe ["a"]'],
    ["chat", "draft-b", 'chatDraftProbe ["b"]'],
    // HT-73: the summary of the boards in a quiet main chat (prep_board_summary's data), with stills in dark and light
    ["chat", "board-summary", "boardSummaryProbe []"],
    // HT-84: the cards to review as one block (prep_review_block's data), with stills in dark and light
    ["chat", "review-block", "reviewBlockProbe []"],
    ["settings/appearance", "appearance-set", 'appearanceProbe ["set"]'],
    ["settings/appearance", "appearance-kept", 'appearanceProbe ["kept"]'],
    ["memory/n1", "memory:a1", 'memoryProbe ["n1","a1"]'],
    ["memory/shared", "memory-empty", "memoryEmptyProbe []"],
    ["memory/graph", "memory:graph-a x y", 'memoryProbe ["graph","graph-a x y"]'],
    ["task/t1/changes", "changes-a:t1 t2", 'changesProbe ["a",["t1","t2"]]'],
    ["task/t1", "changes-b:t1 t2", 'changesProbe ["b",["t1","t2"]]'],
    ["task/t1/screenshots", "screenshots:t1 r1 r2", 'screenshotsProbe [["t1","r1","r2"]]'],
    ["terminal", "terminal:KADE-1", 'terminalProbe ["KADE-1"]'],
    ["projects", "paste", "pasteProbe []"],
  ])("GIZAI_SELFTEST on %s with mode '%s' loads the self-test before its probe (%s) and reports", async (route, mode, probe) => {
    await start({ selftest: true, start_route: route, selftest_mode: mode || null }, "", ended);
    expect(fakeWindow.location.hash).toBe(`#/${route}`);
    const loaded = h.log.indexOf("selftest loaded");
    expect(loaded).toBeGreaterThan(h.log.indexOf("ready 1"));
    expect(h.log.indexOf(probe)).toBeGreaterThan(loaded);
    expect(h.log.slice(-2)).toEqual(["report ready=true errors=[]", "exitApp 0"]);
    expect(h.log.filter((l) => l === "selftest loaded")).toHaveLength(1);
  });

  it("close-save:<step> on a doc runs its probe and leaves quitting to the script", async () => {
    await start({ selftest: true, start_route: "doc/d1", selftest_mode: "close-save:type" }, "", (log) => log.some((l) => l.startsWith("closeSaveProbe")));
    expect(h.log.slice(1)).toEqual(["appInfo", "ready 1", "selftest loaded", 'closeSaveProbe ["type","d1"]']);
  });
});

describe("the page area", () => {
  it("waits for a page's code with nothing in it (no spinner)", async () => {
    const { suspense } = pageArea(await start({}, "#/settings"));
    expect(suspense.props.fallback).toBeNull();
  });

  // HT-35: Hersir opens on the chat. An empty address (how Hersir starts), #/ and an address that isn't a page show the one
  // chat, at once: ChatPage is in the start, not lazy.
  it.each([
    ["", { archive: false }],
    ["#/", { archive: false }],
    ["#/nothing-here", { archive: false }],
    ["#/chat", { archive: false }],
    ["#/chat/c1", { id: "c1", archive: false }],
    ["#/chats", { archive: true }],
    // HT-13: the Inbox is gone; an old link to it opens the chat, where what waits for you is
    ["#/inbox", { archive: false }],
    ["#/inbox/project/p1", { archive: false }],
  ])("shows the chat at once on '%s'", async (hash, props) => {
    const { page } = pageArea(await start({}, hash));
    expect((page.type as { name?: string }).name).toBe("ChatPage");
    expect((page.type as { $$typeof?: symbol }).$$typeof).toBeUndefined();
    expect(page.props).toMatchObject(props);
  });

  it.each(["", "#/", "#/nothing-here"])("leaves the address '%s' as it is (no redirect to #/chat)", async (hash) => {
    await start({}, hash);
    expect(fakeWindow.location.hash).toBe(hash);
  });

  // HT-35: the board (TasksPage) loads like every other page now, on #/tasks and #/board
  it.each([
    ["#/board", { initialView: "board" }],
    ["#/tasks", { initialView: undefined }],
    ["#/tasks/project/p1", { project: "p1" }],
  ])("opens %s as the lazy TasksPage with its props", async (hash, props) => {
    const { page } = pageArea(await start({}, hash));
    expect((page.type as { $$typeof?: symbol }).$$typeof).toBe(LAZY);
    expect(await resolveLazy(page.type)).toBe("TasksPage");
    expect(page.props).toMatchObject(props);
    // HT-13: no Inbox mode any more
    expect(page.props).not.toHaveProperty("inboxFor");
  });

  // HT-35: HERSIR_ROUTE (start_route) still decides the first page of a start without a self-test
  it.each(["board", "tasks", "team", "task/t1", "chat", "settings"])("with start route '%s' goes there from an empty address", async (route) => {
    await start({ start_route: route });
    expect(fakeWindow.location.hash).toBe(`#/${route}`);
    expect(h.log).not.toContain("selftest loaded");
  });

  it.each([
    ["#/task/t1", "TaskPage", { id: "t1", view: "card" }],
    ["#/task/t1/changes/run/r1", "TaskPage", { id: "t1", view: "changes", run: "r1" }],
    ["#/editor/%2Fhome%2Fa", "EditorPage", { id: "/home/a" }],
    ["#/memory/graph", "MemoryPage", {}],
    ["#/memory/agent/a1/n1", "MemoryPage", {}],
    ["#/doc/d1", "DocPage", { id: "d1" }],
    ["#/agent/a1", "AgentPage", { id: "a1" }],
    ["#/team", "TeamPage", {}],
    ["#/clients", "ClientsPage", {}],
    ["#/client/k1", "ClientPage", { id: "k1" }],
    ["#/terminal/s1", "TerminalPage", { id: "s1" }],
    ["#/projects", "ProjectsPage", {}],
    ["#/project/p1", "ProjectPage", { id: "p1", view: undefined }],
    ["#/project/p1/overview", "ProjectPage", { id: "p1", view: "overview" }],
    ["#/project/p1/time", "ProjectPage", { id: "p1", view: "time" }],
  ])("opens %s as a lazy %s with its props", async (hash, name, props) => {
    const { page } = pageArea(await start({}, hash));
    expect((page.type as { $$typeof?: symbol }).$$typeof).toBe(LAZY);
    expect(await resolveLazy(page.type)).toBe(name);
    expect(page.props).toMatchObject(props);
  });

  // GA-389 QA: Settings, Usage and Users are no longer pages. Their addresses open the Settings window, lazily and in a
  // Suspense of its own outside <main>, over the page under it: the chat when Hersir starts at one of them (HT-35, Tasks
  // before), and closing the window shows the chat at #/chat.
  it.each([
    ["#/settings", { page: "settings" }],
    ["#/settings/appearance", { page: "settings", id: "appearance" }],
    ["#/usage", { page: "usage" }],
    ["#/usage/agents", { page: "usage", id: "agents" }],
    ["#/users", { page: "users" }],
  ])("opens %s as the lazy Settings window over the chat, with its route", async (hash, route) => {
    const tree = await start({}, hash);
    const { page } = pageArea(tree);
    expect((page.type as { name?: string }).name).toBe("ChatPage");
    expect((page.type as { $typeof?: symbol }).$typeof).toBeUndefined();
    expect(page.props).toMatchObject({ id: undefined, archive: false });
    const all: ReactElement<{ children?: ReactNode }>[] = [];
    const walk = (n: ReactNode) => {
      if (!n || typeof n !== "object") return;
      if (Array.isArray(n)) { n.forEach(walk); return; }
      const el = n as ReactElement<{ children?: ReactNode }>;
      if (el.type === Suspense) all.push(el);
      walk(el.props?.children);
    };
    walk(tree);
    // the page area's Suspense, then the window's
    expect(all).toHaveLength(2);
    const win = all[1]!.props.children as ReactElement<{ route: unknown; onClose: unknown }>;
    expect((win.type as { $$typeof?: symbol }).$$typeof).toBe(LAZY);
    expect(await resolveLazy(win.type)).toBe("SettingsWindow");
    expect(win.props.route).toEqual(route);
    expect(typeof win.props.onClose).toBe("function");
    expect(placed(tree).get("SettingsWindow")).toBeUndefined(); // still lazy, so no named element yet
    // Close (and Escape, and a click on the dimmed app: SettingsWindow calls the same onClose) shows the chat, at #/chat
    (win.props.onClose as () => void)();
    expect(fakeWindow.location.hash).toBe("#/chat");
  });

  it.each(["#/board", "#/task/t1", "#/team", "#/projects"])("opens no Settings window on '%s'", async (hash) => {
    const tree = await start({}, hash);
    let suspenses = 0;
    const walk = (n: ReactNode) => {
      if (!n || typeof n !== "object") return;
      if (Array.isArray(n)) { n.forEach(walk); return; }
      const el = n as ReactElement<{ children?: ReactNode }>;
      if (el.type === Suspense) suspenses++;
      walk(el.props?.children);
    };
    walk(tree);
    expect(suspenses).toBe(1);
  });

  // GA-178 QA: a page whose code is still loading suspends only the page area; the drawers (DrawerHost renders them beside
  // the app), the sidebar, Ctrl+K's command palette and the close guard stay on screen and work as before. HT-24: a start
  // with nothing kept has the sidebar closed, so its menu button (SidebarToolbar) is where the sidebar was.
  it.each(["#/board", "#/task/t1", "#/memory/graph", "#/settings"])("leaves the drawers, the sidebar, the command palette and the close guard outside it on '%s'", async (hash) => {
    const tree = await start({}, hash);
    expect((tree.type as { name?: string }).name).toBe("DrawerHost");
    const at = placed(tree);
    expect(at.get("Suspense")).toBe(false);
    expect(at.get("main")).toBe(false);
    for (const name of ["SidebarToolbar", "CommandPalette", "CloseGuard"]) expect(at.get(name), name).toBe(false);
    expect(at.has("Sidebar")).toBe(false);
    expect(at.has("Band")).toBe(false); // the mountains went with the islands (GA-290)
  });

  // GA-290 (design/islands): the window is .app, the sidebar island and <main>; the page is one island in <main>
  // (.page-island), with the banners and the Suspense of the page in it, so its top bar is the page's own, over it.
  it.each(["#/board", "#/task/t1", "#/settings"])("draws the page in one island inside <main> on '%s'", async (hash) => {
    const tree = await start({}, hash);
    const find = (n: ReactNode, pred: (el: ReactElement<{ className?: string; children?: ReactNode }>) => boolean): ReactElement<{ className?: string; children?: ReactNode }>[] => {
      if (!n || typeof n !== "object") return [];
      if (Array.isArray(n)) return n.flatMap((c) => find(c, pred));
      const el = n as ReactElement<{ className?: string; children?: ReactNode }>;
      return [...(pred(el) ? [el] : []), ...find(el.props?.children, pred)];
    };
    // HT-24: the sidebar starts closed, so the window is .app.side-closed
    const [app] = find(tree, (el) => el.props?.className === "app side-closed");
    expect(app?.type).toBe("div");
    const [main] = find(app, (el) => el.type === "main");
    expect(main?.props.className).toBe("main");
    const kids = ([] as ReactNode[]).concat(main?.props.children).filter(Boolean) as ReactElement<{ className?: string; children?: ReactNode }>[];
    expect(kids.map((k) => [k.type, k.props.className])).toEqual([["div", "page-island"]]);
    expect(find(kids[0], (el) => el.type === Suspense)).toHaveLength(1);
    expect(find(app, (el) => el.props?.className === "page-island")).toHaveLength(1);
  });
});

describe("a route change", () => {
  it("sets the new route in a transition, so the page you came from stays until the next one is ready", async () => {
    const { useRoute } = await import("./router");
    fakeWindow.location.hash = "#/board";
    expect(useRoute()).toEqual({ page: "board" });
    for (const f of h.effects.splice(0)) f();
    fakeWindow.location.hash = "#/memory/graph";
    h.listeners.get("hashchange")!();
    expect(h.sets).toEqual([{ value: { page: "memory", view: "graph" }, transition: true }]);
  });
});

// GA-282 QA: the notice after an unexpected end (UnexpectedEnd) is in the page's island, above the page: after the error
// and warn banners and right before the page area's Suspense, not inside it, so it shows on every page and stays while a
// page's code loads. It has no key and no props, so a page change doesn't mount it again (it reads getLogsInfo once).
describe("the notice after an unexpected end (GA-282)", () => {
  it.each(["#/board", "#/tasks", "#/chat/c1", "#/task/t1", "#/settings", "#/memory/graph", "#/terminal/s1"])("sits in the page island right above the page area on '%s'", async (hash) => {
    const tree = await start({}, hash);
    const islands: ReactElement<{ children?: ReactNode }>[] = [];
    const walk = (n: ReactNode) => {
      if (!n || typeof n !== "object") return;
      if (Array.isArray(n)) { n.forEach(walk); return; }
      const el = n as ReactElement<{ className?: string; children?: ReactNode }>;
      if (el.props?.className === "page-island") islands.push(el);
      walk(el.props?.children);
    };
    walk(tree);
    expect(islands).toHaveLength(1);
    const kids = ([] as ReactNode[]).concat(islands[0]!.props.children).filter(Boolean) as ReactElement[];
    const names = kids.map((k) => (k.type === Suspense ? "Suspense" : typeof k.type === "function" ? k.type.name : String(k.type)));
    // HT-171: Teams' notices (TeamsNoticesSlot: nothing with the Teams switch off or while none waits) between it and the page
    expect(names).toEqual(["UnexpectedEnd", "TeamsNoticesSlot", "Suspense"]);
    expect(kids[1]!.key).toBeNull();
    expect(kids[1]!.props).toEqual({});
    expect(kids[0]!.key).toBeNull();
    expect(kids[0]!.props).toEqual({});
    expect(placed(tree).get("UnexpectedEnd")).toBe(false);
  });
});
