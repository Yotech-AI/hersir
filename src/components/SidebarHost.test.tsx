// GA-328 QA: the sidebar on another computer's workspace and on a host (GA-317's sheets B and C: B5, C1 and A2). On PC's
// workspace the sidebar's top always says which computer the window works on ("On PC · connected"), also in the closed
// sidebar's toolbar; its Terminal and Editor are links to pages that say they work on PC itself. A host that can't be used
// shows only its projects from its directory, grayed with the offline icon, never its data. On this computer, while devices
// use it, the sidebar's foot says which ("MacBook is connected") with Disconnect. As in SidebarClose.test.tsx the sidebar
// and the toolbar are rendered to HTML on the server with their data handed in, and a click is tried on the element tree.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Host, Member, Project, RemoteDevice, RemoteStatus } from "../types";
import type { Route } from "../router";

const slots: unknown[] = [];
let slot = 0;
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init?: unknown) => {
    const k = slot++;
    if (!(k in slots)) slots[k] = typeof init === "function" ? (init as () => unknown)() : init;
    return [slots[k], (v: unknown) => { slots[k] = typeof v === "function" ? (v as (x: unknown) => unknown)(slots[k]) : v; }];
  }) as unknown as typeof R.useState;
  const useEffect = (() => {}) as typeof R.useEffect;
  const useLayoutEffect = (() => {}) as typeof R.useLayoutEffect;
  const useRef = ((current: unknown) => ({ current })) as typeof R.useRef;
  const useCallback = (<T,>(f: T) => f) as typeof R.useCallback;
  const useSyncExternalStore = ((_subscribe: unknown, snapshot: () => unknown) => snapshot()) as typeof R.useSyncExternalStore;
  const hooks = { useState, useEffect, useLayoutEffect, useRef, useCallback, useSyncExternalStore };
  return { ...R, default: { ...R, ...hooks }, ...hooks };
});

const state = vi.hoisted(() => ({ data: {} as Record<string, unknown>, ws: null as unknown, remote: null as unknown, calls: [] as string[] }));
vi.mock("../api", async (orig) => {
  // each list the sidebar loads names itself, so the replaced useData hands back its fixture at once
  const as = (key: string) => () => { state.calls.push(key); const p = { key, catch: () => p }; return p; };
  return { ...(await orig<object>()), listProjects: as("projects"), listTasks: as("tasks"), getTeam: as("team"), memoryNotes: as("notes"), listChatThreads: as("threads"),
    remoteDisconnectAll: () => { state.calls.push("remoteDisconnectAll"); return Promise.resolve(); } };
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => { key: string }) => ({ data: state.data[fetch().key] ?? null, error: null, reload: () => {}, setData: () => {} }),
}));
vi.mock("../lib/team", async (orig) => ({ ...(await orig<object>()), useCurrentTeam: () => ["t1", () => {}] }));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../lib/drawers", async (orig) => ({ ...(await orig<object>()), useDrawer: () => () => {} }));
vi.mock("./chat/useChat", () => ({ useChatLive: () => [] }));
vi.mock("./UpdateNotice", () => ({ UpdateNotice: () => null }));
// the window's workspace and this computer's Use from other devices, as each test sets them
vi.mock("../lib/hosts", async () => {
  const real = await vi.importActual<typeof import("../lib/hosts")>("../lib/hosts");
  return { ...real, useWorkspace: () => real.workspaceOf(state.ws as Parameters<typeof real.workspaceOf>[0]) };
});
vi.mock("../lib/useRemote", () => ({ useRemote: () => ({ status: state.remote, error: null, take: () => {} }) }));

const { Sidebar } = await import("./Sidebar");
const { SidebarToolbar } = await import("./SidebarToolbar");

vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });

const you: Member = { actorId: "u1", name: "Jeffrey", kind: "user", roleKey: "owner", handle: "jeffrey", status: "active", isLead: false, allowedTools: [], chatEnabled: false };
const project: Project = {
  id: "kade", name: "Kade portal", color: "var(--c-yellow)", status: "active", number: "1", key: "KADE", defaultBranch: "main", openTasks: 0, doneTasks: 0,
  updatedAt: 1, aiCostUsdMicros: 0, aiUnknownCostRuns: 0, worktreeCopy: [], worktreeInstall: false,
  screenshots: { on: true, sizes: [{ name: "Desktop", width: 1280, height: 800 }], bothThemes: false, fullPage: false }, previewCommand: null, previewStartSecs: 120,
};
const at = (hh: number, mm: number) => { const d = new Date(); d.setHours(hh, mm, 0, 0); return d.getTime(); };
const mac: Host = { id: "this", name: "MacBook", state: "this", offlineSince: null, inbox: 0, message: null, projects: [] };
const pc = (over: Partial<Host> = {}): Host => ({ id: "pc", name: "PC", state: "connected", offlineSince: null, inbox: 3, message: null,
  projects: [{ id: "p-euqr", key: "EUQR", name: "EU QR", color: "#6f97ff", repoUrl: null }, { id: "p-ga", key: "GA", name: "Giz AI", color: null, repoUrl: null }], ...over });
const on = (list: Host[], selected: string) => { state.ws = { hosts: list, selected, switching: false, epoch: 1, went: null, error: null }; };
const device = (name: string, connected: boolean): RemoteDevice => ({ id: name, name, kind: "desktop", scope: "full", connected, lastSeenAt: 1, pairedAt: 1, push: false });
const status = (devices: RemoteDevice[], over: Partial<RemoteStatus> = {}): RemoteStatus => ({ on: true, keepAwake: true, signedIn: true, plan: true, devices, problem: null, pairing: null, ...over });

const sideProps = (more: Record<string, unknown> = {}) => ({ route: { page: "tasks" } as Route, youId: "u1", onClose: vi.fn(), ...more });
const sideHtml = (props = sideProps()) => { slot = 0; return renderToStaticMarkup(<Sidebar {...props} />); };
const toolHtml = () => { slot = 0; return renderToStaticMarkup(<SidebarToolbar youId="u1" onShow={vi.fn()} onWidth={vi.fn()} />); };
const text = (s: string) => s.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&quot;/g, '"').replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();

type Props = Record<string, unknown> & { children?: ReactNode };
/** The elements of a component's tree (components called as functions, lucide's icons left as they are). */
function tree(root: ReactNode): ReactElement<Props>[] {
  slot = 0;
  const all: ReactElement<Props>[] = [];
  const walk = (n: ReactNode): void => {
    if (!n || typeof n !== "object") return;
    if (Array.isArray(n)) { n.forEach(walk); return; }
    const el = n as ReactElement<Props>;
    if (typeof el.type === "function" && !(el.type as { displayName?: string }).displayName?.startsWith("Lucide")
      && !String((el.type as { name?: string }).name).match(/^[A-Z][a-zA-Z]*Icon$/) && el.type.length <= 1 && !("render" in (el.type as object))) {
      try { walk((el.type as (p: unknown) => ReactNode)(el.props)); return; } catch { /* an icon or a forwardRef: kept as it is */ }
    }
    all.push(el);
    walk(el.props?.children);
  };
  walk(root);
  return all;
}

beforeEach(() => {
  slots.length = 0; state.calls.length = 0; state.remote = null;
  state.data = { projects: [project], team: { id: "t1", name: "Software", members: [you], states: [], labels: [] }, notes: [], tasks: [], threads: [] };
  on([{ ...mac, projects: [{ id: "kade", key: "KADE", name: "Kade portal", color: null, repoUrl: null }] }, pc()], "this");
});

describe("the sidebar on PC's workspace (GA-328)", () => {
  // HT-24: the sidebar's head (the mark, "Hersir" and Close sidebar) is its first row; New task and Search have no row
  it("says at its top, under its head and before the Inbox, which computer the window works on: On PC · connected", () => {
    on([mac, pc()], "pc");
    const s = sideHtml();
    const sign = /<div class="host-sign" data-state="connected" role="status" title="([^"]*)" aria-label="([^"]*)">/.exec(s);
    expect(sign?.slice(1)).toEqual(["On PC · connected", "On PC · connected"]);
    expect(s.indexOf('class="side-top"')).toBeLessThan(s.indexOf('class="host-sign"'));
    expect(s.indexOf('class="host-sign"')).toBeLessThan(s.indexOf('href="#/inbox"'));
    expect(text(s.slice(s.indexOf('<div class="host-sign"'), s.indexOf('<a class="nav-item" href="#/inbox"')))).toBe("On PC · connected");
    expect(text(s)).not.toContain("New task");
  });

  it("each state of PC says so there", () => {
    for (const [over, words] of [
      [{ state: "connecting" }, "On PC · connecting…"],
      [{ state: "offline", offlineSince: at(9, 12) }, "On PC · offline since 09:12"],
      [{ state: "remote_off" }, "On PC · remote use is off"],
      [{ state: "removed" }, "On PC · removed this device"],
    ] as [Partial<Host>, string][]) {
      on([mac, pc(over)], "pc");
      expect(sideHtml(), words).toContain(`aria-label="${words}"`);
    }
  });

  it("its Terminal and Editor are links to their pages (which say they work on PC itself), without this computer's folders", () => {
    on([mac, pc()], "pc");
    const s = sideHtml();
    expect(s).toContain('href="#/terminal"');
    expect(s).toContain('href="#/editor"');
    expect(s).not.toContain("Open a folder");
  });

  it("the closed sidebar's toolbar keeps PC in sight; on this computer there is no sign", () => {
    on([mac, pc()], "pc");
    const t = toolHtml();
    expect(t).toMatch(/<div class="host-sign compact" data-state="connected" role="status" title="On PC · connected" aria-label="On PC · connected">/);
    on([{ ...mac, projects: [{ id: "kade", key: "KADE", name: "Kade portal", color: null, repoUrl: null }] }, pc()], "this");
    expect(toolHtml()).not.toContain("host-sign");
    expect(sideHtml()).not.toContain("host-sign");
  });
});

describe("a host that is off keeps its projects, grayed with the offline icon (A2, C1d)", () => {
  it("only its projects from its directory, each with monitor-off, linking to its page (the offline page); none of its data shown", () => {
    on([mac, pc({ state: "offline", offlineSince: at(9, 12) })], "pc");
    const s = sideHtml(sideProps({ route: { page: "project", id: "p-ga" } as Route }));
    expect(s).toContain('class="side host-cut"');
    expect(s).toContain('aria-label="On PC · offline since 09:12"');
    // HT-24: the same head as the sidebar (the mark, "Hersir" and Close sidebar), then PC's sign; no New task or Search row
    expect(s).toMatch(/^<aside class="side host-cut" id="sidebar" aria-label="Navigation"><div class="side-main"><div class="side-top"><span class="side-name">[\s\S]*?<\/span>Hersir<\/span><button type="button" class="tool" data-side-toggle="true" aria-label="Close sidebar"[^>]*>[\s\S]*?<\/button><\/div><div class="host-sign"/);
    expect(text(s)).not.toMatch(/New task|Search/);
    const rows = [...s.matchAll(/<a class="nav-item host-off-project( on)?" href="([^"]*)" title="([^"]*)">([\s\S]*?)<\/a>/g)];
    expect(rows.map((m) => [m[2], m[3], text(m[4]), !!m[1]])).toEqual([
      ["#/project/p-euqr", "EU QR: on PC", "EU QR", false],
      ["#/project/p-ga", "Giz AI: on PC", "Giz AI", true],
    ]);
    for (const m of rows) expect(m[4]).toContain("lucide-monitor-off");
    // none of the data the sidebar's hooks ask for is shown (while PC is offline api.ts refuses those reads at once:
    // remoteContract.test.ts), neither its projects list nor its agents, docs or memory
    expect(text(s)).not.toContain("Kade portal");
    expect(text(s)).not.toContain("Agents");
  });
});

describe("on this computer while devices use it: the sidebar's foot (B5)", () => {
  const line = (s: string) => /<div class="host-connected" role="status" title="([^"]*)">([\s\S]*?)<\/div>/.exec(s);

  it("MacBook is connected, with the success dot and Disconnect", () => {
    state.remote = status([device("MacBook", true), device("iPhone", false)]);
    const m = line(sideHtml());
    expect(m?.[1]).toBe("MacBook is connected");
    expect(m?.[2]).toContain('<span class="remote-dot" aria-hidden="true">');
    expect(text(m?.[2] ?? "")).toBe("MacBook is connected Disconnect");
    expect(m?.[2]).toContain("lucide-unplug");
  });

  // GA-391: your name is the foot's last row now (no Company section); the test-data tag and the connected line stay above it
  it("sits above your name at the very bottom, under the test-data tag", () => {
    state.remote = status([device("MacBook", true)]);
    const s = sideHtml(sideProps({ dataLabel: "qa", dataDir: "/tmp/qa" }));
    const foot = s.slice(s.indexOf('<div class="side-foot">'));
    const at = (needle: string) => foot.indexOf(needle);
    expect(at('class="data-tag"')).toBeGreaterThan(-1);
    expect(at('class="host-connected"')).toBeGreaterThan(at('class="data-tag"'));
    expect(at('class="you-wrap"')).toBeGreaterThan(at('class="host-connected"'));
    expect(foot).toMatch(/<div class="you-wrap"><button [^>]*class="nav-item you-btn"[\s\S]*<\/button><\/div><\/div><\/aside>$/);
    expect(s).not.toContain("Company");
  });

  it("two and more devices", () => {
    state.remote = status([device("MacBook", true), device("iPhone", true)]);
    expect(line(sideHtml())?.[1]).toBe("MacBook and iPhone are connected");
    state.remote = status([device("MacBook", true), device("iPhone", true), device("Laptop", true)]);
    expect(line(sideHtml())?.[1]).toBe("3 devices are connected");
  });

  it("nothing while no device is connected, while Use from other devices is off, and on another computer's workspace", () => {
    state.remote = status([device("MacBook", false)]);
    expect(sideHtml()).not.toContain("host-connected");
    state.remote = status([device("MacBook", true)], { on: false });
    expect(sideHtml()).not.toContain("host-connected");
    state.remote = status([device("MacBook", true)]);
    on([mac, pc()], "pc");
    expect(sideHtml()).not.toContain("host-connected");
  });

  it("Disconnect ends the devices' sessions (remote_disconnect_all)", () => {
    state.remote = status([device("MacBook", true)]);
    const els = tree(<Sidebar {...sideProps()} />);
    const disconnect = els.filter((e) => e.type === "button" && JSON.stringify(e.props.children).includes("Disconnect"));
    expect(disconnect).toHaveLength(1);
    (disconnect[0].props.onClick as () => void)();
    expect(state.calls).toContain("remoteDisconnectAll");
  });
});
