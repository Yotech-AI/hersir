// GA-328 QA: the sidebar on another computer's workspace and on a host (GA-317's sheets B and C: B5, C1 and A2). On PC's
// workspace the sidebar's head always says which computer the window works on (HT-43: the chip "On PC" beside Close
// sidebar, its state in its tooltip; before it a line under the head, "On PC · connected"), also in the closed sidebar's
// toolbar; its Terminal and Editor are links to pages that say they work on PC itself. A host that can't be used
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
    // HT-52: the Coordinators' states, which Agents reads (lib/coordinators' useCoordinators); none here
    coordinators: as("coordinators"),
    // HT-91: how full Memory is, at the foot's Memory row; not known here
    memorySize: as("size"),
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

const you: Member = { actorId: "u1", name: "Jeffrey", kind: "user", roleKey: "owner", handle: "jeffrey", status: "active", isLead: false, chatEnabled: false };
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
const device = (name: string, connected: boolean): RemoteDevice => ({ id: name, name, kind: "desktop", scope: "full", connected, online: connected, lastSeenAt: 1, pairedAt: 1, push: false });
const status = (devices: RemoteDevice[], over: Partial<RemoteStatus> = {}): RemoteStatus => ({ on: true, keepAwake: true, signedIn: true, plan: true, devices, problem: null, ...over });

const sideProps = (more: Record<string, unknown> = {}) => ({ route: { page: "tasks" } as Route, youId: "u1", onClose: vi.fn(), ...more });
const sideHtml = (props = sideProps()) => { slot = 0; return renderToStaticMarkup(<Sidebar {...props} />); };
const toolHtml = () => { slot = 0; return renderToStaticMarkup(<SidebarToolbar onShow={vi.fn()} onWidth={vi.fn()} />); };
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
  it("HT-43: says in its head, in the chip On PC beside Close sidebar, which computer the window works on; no line under the head", () => {
    on([mac, pc()], "pc");
    const s = sideHtml();
    const chip = /<button type="button" class="host-chip" data-state="connected" title="([^"]*)">([\s\S]*?)<\/button>/.exec(s);
    expect(chip?.[1]).toBe("On PC · connected");
    expect(text(chip?.[2] ?? "")).toBe("On PC");
    // no state icon while PC is connected
    expect(chip?.[2]).not.toContain("<svg");
    // in the head: after "Hersir", before Close sidebar, and the head ends there
    // HT-13: no Inbox row; the Work section comes right after the head
    const head = s.slice(s.indexOf('<div class="side-top">'), s.indexOf('<div class="nav-section">'));
    expect(head.indexOf("</span>Hersir</span>")).toBeLessThan(head.indexOf('class="host-chip"'));
    expect(head.indexOf('class="host-chip"')).toBeLessThan(head.indexOf('aria-label="Close sidebar"'));
    expect(head.endsWith("</button></div>")).toBe(true);
    // the sign under the head (GA-328) is gone
    expect(s).not.toContain("host-sign");
    expect(text(s)).not.toContain("On PC · connected");
    expect(text(s)).not.toContain("New task");
  });

  it("each state of PC: the chip's tooltip says it, with the state's icon while PC isn't connected", () => {
    for (const [over, words, icon] of [
      [{ state: "connecting" }, "On PC · connecting…", "lucide-loader-circle"],
      [{ state: "offline", offlineSince: at(9, 12) }, "On PC · offline since 09:12", "lucide-monitor-off"],
      [{ state: "remote_off" }, "On PC · remote use is off", "lucide-unplug"],
      [{ state: "old_version" }, "On PC · update Hersir on PC", "lucide-circle-arrow-up"],
      [{ state: "removed" }, "On PC · removed this device", "lucide-link2-off"],
    ] as [Partial<Host>, string, string][]) {
      on([mac, pc(over)], "pc");
      const s = sideHtml();
      const at0 = s.indexOf(`<button type="button" class="host-chip" data-state="${over.state}" title="${words}">`);
      expect(at0, words).toBeGreaterThan(-1);
      const chip = s.slice(at0, s.indexOf("</button>", at0));
      expect(chip, words).toContain(icon);
      expect(text(chip), words).toBe("On PC");
    }
  });

  it("the chip's click opens Settings → Hersir Cloud, at Computers (#/settings/cloud)", () => {
    on([mac, pc()], "pc");
    const chip = tree(<Sidebar {...sideProps()} />).find((e) => e.props.className === "host-chip");
    expect(chip).toBeDefined();
    const g = globalThis as { window?: unknown };
    const had = g.window;
    const w = { location: { hash: "#/tasks" } };
    g.window = w;
    try {
      (chip!.props.onClick as () => void)();
      expect(w.location.hash).toBe("#/settings/cloud");
    } finally { g.window = had; }
  });

  it("its Terminal and Editor are links to their pages (which say they work on PC itself), without this computer's folders", () => {
    on([mac, pc()], "pc");
    const s = sideHtml();
    expect(s).toContain('href="#/terminal"');
    expect(s).toContain('href="#/editor"');
    expect(s).not.toContain("Open a folder");
  });

  it("the closed sidebar's toolbar keeps PC in sight: the chip On PC beside the menu button; on this computer there is no chip", () => {
    on([mac, pc()], "pc");
    const t = toolHtml();
    expect(t).toMatch(/<button type="button" class="host-chip" data-state="connected" title="On PC · connected"><span>On PC<\/span><\/button><\/div>$/);
    expect(t.indexOf("data-side-toggle")).toBeLessThan(t.indexOf('class="host-chip"'));
    expect(t).not.toContain("host-sign");
    on([{ ...mac, projects: [{ id: "kade", key: "KADE", name: "Kade portal", color: null, repoUrl: null }] }, pc()], "this");
    expect(toolHtml()).not.toContain("host-chip");
    expect(sideHtml()).not.toContain("host-chip");
  });

  it("a Hersir without Remote (no hosts): no chip, open or closed", () => {
    state.ws = { hosts: [], selected: null, switching: false, epoch: 0, went: null, error: null };
    expect(toolHtml()).not.toContain("host-chip");
    expect(sideHtml()).not.toContain("host-chip");
  });
});

describe("a host that is off keeps its projects, grayed with the offline icon (A2, C1d)", () => {
  it("only its projects from its directory, each with monitor-off, linking to its page (the offline page); none of its data shown", () => {
    on([mac, pc({ state: "offline", offlineSince: at(9, 12) })], "pc");
    const s = sideHtml(sideProps({ route: { page: "project", id: "p-ga" } as Route }));
    expect(s).toContain('class="side host-cut"');
    // HT-24, HT-43: the same head as the sidebar (the mark, "Hersir", the chip On PC with the offline icon, Close sidebar), then
    // the Work section (HT-13: no Inbox row); no New task or Search row
    expect(s).toMatch(/^<aside class="side host-cut" id="sidebar" aria-label="Navigation"><div class="side-main"><div class="side-top"><span class="side-name">[\s\S]*?<\/span>Hersir<\/span><button type="button" class="host-chip" data-state="offline" title="On PC · offline since 09:12"><svg[^>]*lucide-monitor-off[\s\S]*?<span>On PC<\/span><\/button><button type="button" class="tool" data-side-toggle="true" aria-label="Close sidebar"[^>]*>[\s\S]*?<\/button><\/div><div class="nav-section"><div class="nav-label">Work<\/div>/);
    expect(text(s)).not.toMatch(/New task|Search|Inbox/);
    expect(s).not.toContain("#/inbox");
    const rows = [...s.matchAll(/<a class="nav-item host-off-project( on)?" href="([^"]*)" title="([^"]*)">([\s\S]*?)<\/a>/g)];
    expect(rows.map((m) => [m[2], m[3], text(m[4]), !!m[1]])).toEqual([
      // HT-177: each with its computer's small label, and a tooltip that says it is offline
      ["#/project/p-euqr", "EU QR: PC is offline", "EU QR PC", false],
      ["#/project/p-ga", "Giz AI: PC is offline", "Giz AI PC", true],
    ]);
    for (const m of rows) expect(m[4]).toContain("lucide-monitor-off");
    for (const m of rows) expect(m[4]).toMatch(/<span class="computer-label" title="[^"]*: PC is offline">PC<\/span>/);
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

  // GA-391: no Company section; HT-41: Usage, Users and Settings are the foot's last rows (your name's menu is gone); the
  // test-data tag and the connected line stay above them
  it("sits above Usage, Users and Settings at the very bottom, under the test-data tag", () => {
    state.remote = status([device("MacBook", true)]);
    const s = sideHtml(sideProps({ dataLabel: "qa", dataDir: "/tmp/qa" }));
    const foot = s.slice(s.indexOf('<div class="side-foot">'));
    const at = (needle: string) => foot.indexOf(needle);
    expect(at('class="data-tag"')).toBeGreaterThan(-1);
    expect(at('class="host-connected"')).toBeGreaterThan(at('class="data-tag"'));
    expect(at('class="side-foot-rows"')).toBeGreaterThan(at('class="host-connected"'));
    expect(foot).toMatch(/<div class="side-foot-rows"><a class="nav-item" href="#\/usage">[\s\S]*<span>Settings<\/span><\/a><\/div><\/div><\/aside>$/);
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

// HT-177 QA: this computer's rail lists every computer's projects, this computer's first; another computer's with its small
// label ("PC"), opening there at once (no Switch computer step), grayed with the offline icon while it can't be used.
describe("the rail lists every computer's projects, another computer's with its label (HT-177)", () => {
  const rails = (s: string) => [...s.matchAll(/<a class="nav-item( elsewhere)?( host-off-project)?[^"]*" href="([^"]*)"(?: title="([^"]*)")?( data-host="([^"]*)")?>([\s\S]*?)<\/a>/g)]
    .map((m) => ({ href: m[3], title: m[4] ?? null, host: m[6] ?? null, text: text(m[7] ?? ""), off: !!m[2], label: /class="computer-label"/.test(m[7] ?? "") }))
    .filter((r) => r.href.startsWith("#/project/"));

  it("on this computer: its own projects first without a label, then PC's from its directory with PC's label", () => {
    on([mac, pc()], "this");
    const rows = rails(sideHtml());
    expect(rows.map((r) => [r.href, r.text, r.label, r.host])).toEqual([
      ["#/project/kade", "Kade portal", false, null],
      ["#/project/p-euqr", "EU QR PC", true, "pc"],
      ["#/project/p-ga", "Giz AI PC", true, "pc"],
    ]);
    expect(rows[1]!.title).toBe("EU QR: runs on PC");
    expect(rows.some((r) => r.off)).toBe(false);
  });

  it("an offline computer's projects stay in this computer's rail, grayed with the offline icon", () => {
    on([mac, pc({ state: "offline", offlineSince: at(9, 12) })], "this");
    const s = sideHtml();
    const rows = rails(s).filter((r) => r.host === "pc");
    expect(rows.map((r) => [r.text, r.off, r.title])).toEqual([["EU QR PC", true, "EU QR: PC is offline"], ["Giz AI PC", true, "Giz AI: PC is offline"]]);
    for (const m of s.matchAll(/data-host="pc">([\s\S]*?)<\/a>/g)) expect(m[1]).toContain("lucide-monitor-off");
  });

  it("on PC's workspace: PC's own rows carry PC's label, this computer's projects (from its directory) none", () => {
    on([{ ...mac, projects: [{ id: "p-mine", key: "MINE", name: "Mine", color: null, repoUrl: null }] }, pc()], "pc");
    const rows = rails(sideHtml());
    expect(rows.find((r) => r.href === "#/project/p-mine")).toMatchObject({ text: "Mine", label: false, host: "this" });
    expect(rows.find((r) => r.href === "#/project/kade")).toMatchObject({ text: "Kade portal PC", label: true, title: "Kade portal: runs on PC" });
    // this computer first
    expect(rows.findIndex((r) => r.href === "#/project/p-mine")).toBeLessThan(rows.findIndex((r) => r.href === "#/project/kade"));
  });

  it("without Remote (no hosts) only this computer's projects, with no label", () => {
    state.ws = { hosts: [], selected: null, switching: false, epoch: 0, went: null, error: null };
    const s = sideHtml();
    expect(s).not.toContain("computer-label");
    expect(rails(s).map((r) => r.href)).toEqual(["#/project/kade"]);
  });
});
