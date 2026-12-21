// GA-42: Settings in tabs. Since GA-389 the tabs are the Settings window's items under Settings (lib/settingsWindow.ts;
// SettingsWindow.test.tsx renders the window's sidebar), and the page has no top bar or tab bar of its own: the content's
// header holds the open tab's name and Save settings. #/settings/<tab> picks the open one and General opens first; each tab
// has the sections the card lists. Every tab stays on the page and only the open one shows, so an edit not saved yet
// survives opening another tab, and Save settings (in the content's header) saves it from any tab. Rendered to HTML on the server like SettingsQuitNotifications.test.tsx: the page's
// state is handed in in the order of its useState calls (settings, budget, msg, detecting, savedAt, the screenshot value
// refused last (GA-185), the Memory or CPU value refused last (GA-393), agents), and the
// sections other cards own are stubs that only say where they are.
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement, ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import type { Settings } from "../types";
import type { Route } from "../router";

const queue: unknown[] = [];
let sets: unknown[][] | null = null;
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useState = ((init: unknown) => {
    const v = queue.length ? queue.shift() : typeof init === "function" ? (init as () => unknown)() : init;
    if (!sets) return R.useState(v);
    const mine: unknown[] = [];
    sets.push(mine);
    return [v, (x: unknown) => mine.push(x)];
  }) as typeof R.useState;
  const useEffect = ((f: () => void, deps?: unknown[]) => (sets ? undefined : R.useEffect(f, deps))) as typeof R.useEffect;
  const useCallback = ((f: unknown, deps?: unknown[]) => (sets ? f : R.useCallback(f as () => void, deps ?? []))) as typeof R.useCallback;
  // GA-328: the window's workspace (lib/hosts.ts useWorkspace) is a store: its snapshot as it is
  const useSyncExternalStore = ((subscribe: never, snapshot: () => unknown, server?: () => unknown) => (sets ? snapshot() : R.useSyncExternalStore(subscribe, snapshot, server))) as typeof R.useSyncExternalStore;
  return { ...R, default: { ...R, useState, useEffect, useCallback, useSyncExternalStore }, useState, useEffect, useCallback, useSyncExternalStore };
});

const calls: [string, unknown[]][] = [];
vi.mock("../api", async (orig) => {
  const real = await orig<Record<string, unknown>>();
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(real)) {
    out[k] = typeof v !== "function" ? v : (...a: unknown[]) => { calls.push([k, a]); return Promise.resolve(); };
  }
  return out;
});
const went: Route[] = [];
vi.mock("../router", async (orig) => ({ ...(await orig<typeof import("../router")>()), go: (r: Route) => { went.push(r); } }));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../components/chat/useChat", () => ({ useChatLive: () => [] }));
const stub = (title: string) => () => <section className="form-section"><header><h3>{title}</h3></header></section>;
vi.mock("../components/UpdateSettings", () => ({ UpdateSettings: stub("Updates") }));
// GA-113: Settings → General → Editor folders keeps its own state; EditorFoldersSetting.test.tsx tests it
vi.mock("../components/EditorFoldersSetting", () => ({ EditorFoldersSetting: stub("Editor folders") }));
// GA-217: Settings → General → Backups keeps its own state too; BackupSettings.test.tsx tests it
vi.mock("../components/BackupSettings", () => ({ BackupSettings: stub("Backups") }));
vi.mock("../components/GithubSettings", () => ({ GithubSettings: stub("GitHub") }));
vi.mock("../components/BitbucketSettings", () => ({ BitbucketSettings: stub("Bitbucket") }));
vi.mock("../components/CliSettings", () => ({ CliSettings: () => <i>the CLI list</i> }));
// HT-22: Settings → Defaults keeps its own state; DefaultsSettings.test.tsx tests it
vi.mock("../components/DefaultsSettings", () => ({ DefaultsSettings: stub("Defaults") }));
vi.mock("../components/TeamRulesSettings", () => ({ TeamRulesSettings: stub("Team rules") }));
// GA-340: Claude Desktop keeps its own state; ClaudeDesktopSettings.test.tsx tests it. HT-20: it is on General, as the MCP
// servers tab is gone
vi.mock("../components/ClaudeDesktopSettings", () => ({ ClaudeDesktopSettings: () => <i>the Claude Desktop section</i> }));
vi.mock("../components/OldWorktrees", () => ({ OldWorktrees: () => <i>the old worktrees</i> }));
// GA-360: Settings → Hersir Cloud keeps its own state; CloudSettings.test.tsx tests it. The stand-in says whether the page
// told it that its tab is open (it reads Hersir Cloud only then).
vi.mock("../components/CloudSettings", () => ({
  CloudSettings: ({ shown }: { shown?: boolean }) => <section className="form-section"><header><h3>Hersir Cloud</h3></header><i>{shown ? "the cloud tab, shown" : "the cloud tab, not shown"}</i></section>,
}));
// GA-328: Use from other devices, after Cloud Backup, keeps its own state too; RemoteScreens.test.tsx tests it
vi.mock("../components/RemoteSettings", () => ({
  RemoteSettings: ({ shown }: { shown?: boolean }) => <section className="form-section"><header><h3>Use from other devices</h3></header><i>{shown ? "remote, shown" : "remote, not shown"}</i></section>,
}));

const { SettingsPage } = await import("./SettingsPage");
const { CLIS_TEXT } = await import("../lib/clis");
const { parseHash, href } = await import("../router");
const { SETTINGS_ITEMS, WINDOW_GROUPS, itemRoute } = await import("../lib/settingsWindow");

const text = (html: string) => html.replace(/<[^>]+>/g, " ").replace(/&#x27;/g, "'").replace(/&amp;/g, "&").replace(/\s+/g, " ").trim();
const settle = () => new Promise((r) => setTimeout(r, 0));

const SETTINGS: Settings = {
  claudeBin: "/usr/bin/claude", dataDir: "/home/you/.local/share/gizai", maxConcurrentRuns: 4, agentsPaused: false, watchBoards: true, maxRunUsd: null,
  maxRunMinutes: 45, maxRunToolCalls: 400, maxChatMinutes: 15, maxChatToolCalls: 60, pushOver: "ssh",
  notifications: { hold: true, waiting: true, leadAsks: true, leadAnswered: true }, editorRoots: ["~/Herd"],
  screenshotsPerRun: 12, screenshotMaxMb: 10, screenshotsKeepSets: 3, screenshotsKeepDays: 30, previewPortFrom: 47100, previewPortTo: 47999,
};
const states = (s: Settings = SETTINGS, budget = "", runsErr: unknown = null) => [s, budget, null, false, 0, null, runsErr, []];

function render(tab?: string, s?: Settings, budget?: string) {
  queue.push(...states(s, budget));
  try { return renderToStaticMarkup(<SettingsPage tab={tab} />); } finally { queue.length = 0; }
}
/** The page's element tree with its components called, and what each useState setter was given (in order). */
function tree(tab?: string, s?: Settings, budget?: string) {
  sets = [];
  queue.push(...states(s, budget));
  try { return { t: expand(SettingsPage({ tab })), got: sets }; } finally { sets = null; queue.length = 0; }
}
function expand(node: ReactNode): ReactNode {
  if (Array.isArray(node)) return node.map(expand);
  if (node && typeof node === "object" && "props" in node) {
    const el = node as ReactElement<Record<string, unknown>>;
    if (typeof el.type === "function") return expand((el.type as (p: unknown) => ReactNode)(el.props));
    return { ...el, props: { ...el.props, children: expand(el.props.children as ReactNode) } } as ReactNode;
  }
  return node;
}
function findAll(node: ReactNode, pred: (p: Record<string, unknown>) => boolean, out: Record<string, unknown>[] = []) {
  if (Array.isArray(node)) node.forEach((n) => findAll(n, pred, out));
  else if (node && typeof node === "object" && "props" in node) {
    const p = (node as ReactElement<Record<string, unknown>>).props;
    if (pred(p)) out.push(p);
    findAll(p.children as ReactNode, pred, out);
  }
  return out;
}

// HT-20: no MCP servers tab
// HT-32: Agents and runs is split into Coding CLIs, Defaults and Runs
/** Coding CLIs' first line, the card's words (HT-32). */
const CLIS = "Hersir starts the CLIs you already use, with their own settings, MCP servers and logins.";
// HT-113: Team, with the team rules, after Runs
const LABELS = ["General", "Appearance", "Notifications", "Coding CLIs", "Defaults", "Runs", "Team", "GitHub and Bitbucket", "Hersir Cloud"];
const KEYS = ["general", "appearance", "notifications", "clis", "defaults", "runs", "team", "github", "cloud"];
/** Each panel's label, whether it is hidden, and its HTML. */
function panels(html: string) {
  const starts = [...html.matchAll(/<div role="tabpanel" class="form settings-panel"( hidden="")? aria-label="([^"]+)">/g)];
  return starts.map((m, i) => ({ label: m[2] ?? "", hidden: !!m[1], html: html.slice(m.index ?? 0, starts[i + 1]?.index ?? html.length) }));
}
/** The open tab's name, as the content's header shows it (GA-389). */
const title = (html: string) => /^<header class="sw-head"><h3 id="sw-item" class="sw-title">([^<]+)<\/h3>/.exec(html)?.[1];
const sections = (html: string) => [...html.matchAll(/<section class="form-section"><header><h3>([^<]+)<\/h3>/g)].map((m) => m[1]);

beforeEach(() => { calls.length = 0; went.length = 0; });

describe("Settings' tabs", () => {
  it("are the Settings window's items, word for word in the card's order; the content's header has the open tab's name and Save settings (GA-389)", () => {
    expect(SETTINGS_ITEMS.map(([k, , l]) => [k, l])).toEqual(KEYS.map((k, i) => [k, LABELS[i]]));
    expect(WINDOW_GROUPS.find((g) => g.page === "settings")?.items).toBe(SETTINGS_ITEMS);
    const html = render();
    // the content's header first, then the form that scrolls under it; the page's own top bar and tab bar are gone
    expect(html.startsWith('<header class="sw-head"><h3 id="sw-item" class="sw-title">General</h3><div class="actions"><button class="btn primary">Save settings</button></div></header><div class="sw-body">')).toBe(true);
    for (const gone of ['class="topbar"', 'role="tablist"', 'role="tab"', "island-head", 'class="content"']) expect(html).not.toContain(gone);
    expect(html.indexOf("</header>")).toBeLessThan(html.indexOf('role="tabpanel"'));
  });
  it("open General first, with only its panel showing", () => {
    for (const tab of [undefined, "", "nope"]) {
      const html = render(tab);
      expect(title(html)).toBe("General");
      expect(panels(html).map((p) => [p.label, p.hidden])).toEqual(LABELS.map((l) => [l, l !== "General"]));
    }
  });
  it("open the tab in the address, #/settings/<tab>, and #/settings opens General", () => {
    KEYS.forEach((key, i) => {
      const route = parseHash(`#/settings/${key}`);
      const html = render(route.id);
      expect(title(html)).toBe(LABELS[i]);
      expect(panels(html).filter((p) => !p.hidden).map((p) => p.label)).toEqual([LABELS[i]]);
    });
    expect(panels(render(parseHash("#/settings").id)).filter((p) => !p.hidden).map((p) => p.label)).toEqual(["General"]);
  });
  it("open Runs for #/settings/agents, Agents and runs' old address (HT-32), and no tab is called Agents and runs any more", () => {
    expect(parseHash("#/settings/agents")).toEqual({ page: "settings", id: "runs" });
    const html = render(parseHash("#/settings/agents").id);
    expect(title(html)).toBe("Runs");
    expect(panels(html).filter((p) => !p.hidden).map((p) => p.label)).toEqual(["Runs"]);
    expect(SETTINGS_ITEMS.map(([k]) => k)).not.toContain("agents");
    expect(text(html)).not.toContain("Agents and runs");
  });
  it("have no MCP servers tab (HT-20): #/settings/mcp, from before, opens General, where Claude Desktop is now", () => {
    expect(SETTINGS_ITEMS.map(([k]) => k)).not.toContain("mcp");
    expect(SETTINGS_ITEMS.map(([, , l]) => l)).not.toContain("MCP servers");
    const html = render(parseHash("#/settings/mcp").id);
    expect(title(html)).toBe("General");
    const open = panels(html).filter((p) => !p.hidden);
    expect(open.map((p) => p.label)).toEqual(["General"]);
    expect(sections(open[0]?.html ?? "")).toContain("Claude Desktop");
    // HT-32: only Coding CLIs' intro names them, to say the CLI's own are used
    expect(text(html).replace(CLIS, "")).not.toContain("MCP servers");
  });
  it("the update notice's link (#/settings) opens General, where Updates are", () => {
    const html = render(parseHash(href({ page: "settings" })).id);
    const general = panels(html).find((p) => p.label === "General");
    expect(general?.hidden).toBe(false);
    expect(sections(general?.html ?? "")).toContain("Updates");
  });
  it("a click on an item puts it in the address: each item links to #/settings/<tab> (GA-389: the window's sidebar)", () => {
    expect(SETTINGS_ITEMS.map(([k]) => href(itemRoute("settings", k)))).toEqual(KEYS.map((k) => `#/settings/${k}`));
    // the Settings row opens its first item, General
    expect(href(itemRoute("settings", WINDOW_GROUPS.find((g) => g.page === "settings")?.items[0]?.[0]))).toBe("#/settings/general");
    // the page itself has no tab buttons any more, and moves nowhere by itself
    const { t } = tree();
    expect(findAll(t, (p) => p.role === "tab")).toEqual([]);
    expect(went).toEqual([]);
  });
});

describe("what each tab has", () => {
  const html = render();
  const of = (label: string) => panels(html).find((p) => p.label === label)?.html ?? "";
  it("General: Quit Hersir completely at the top, Updates, Editor folders (GA-113), Claude Desktop (HT-20), Data with the folders and the old worktrees, then Backups (GA-217)", () => {
    expect(sections(of("General"))).toEqual(["Quit", "Updates", "Editor folders", "Claude Desktop", "Data", "Backups"]);
    const t = text(of("General"));
    for (const s of ["Data folder", "/home/you/.local/share/gizai/worktrees", "Run logs", "Card worktrees", "the old worktrees"]) expect(t).toContain(s);
    // GA-341's text in one line (GA-393), as it was on the MCP servers tab
    expect(t).toContain("Claude Desktop Your board in Claude Desktop, with the Chief's tools, while Hersir is open. the Claude Desktop section");
  });
  it("Appearance: Font, the three text sizes, Theme and Density, Background with the glass (GA-292, where the mountains were), and Reset to defaults", () => {
    expect(sections(of("Appearance"))).toEqual(["Font", "Text size", "Theme and density", "Background"]);
    expect(text(of("Appearance"))).not.toContain("Show mountains along the bottom");
    expect(text(of("Appearance"))).toContain("Show the desktop through the sidebar");
    expect(of("Appearance").match(/type="checkbox"/g)).toHaveLength(1);
    const a = of("Appearance");
    for (const l of ["Font", "Chat size", "Interface size", "Tasks and docs size", "Theme", "Density"]) expect(a).toContain(`aria-label="${l}"`);
    expect(text(a)).toContain("Reset to defaults");
  });
  it("Notifications: the four switches", () => {
    expect(sections(of("Notifications"))).toEqual(["Notifications"]);
    expect(of("Notifications").match(/type="checkbox"/g)?.length).toBe(4);
  });
  // HT-32: Agents and runs is split into three tabs, each with its own panel
  it("Coding CLIs (HT-32): the card's intro line, then the Claude Code program with Detect and Accounts with the CLI list", () => {
    const a = of("Coding CLIs");
    expect(sections(a)).toEqual(["Coding CLIs"]);
    const t = text(a);
    expect(CLIS_TEXT).toBe(CLIS);
    expect(t).toContain(`Coding CLIs ${CLIS} Claude Code`);
    for (const s of ["Detect", "Accounts", "Add an account to run work on a second sign-in of the same CLI.", "the CLI list"]) expect(t).toContain(s);
    expect(a).toContain('id="s-bin"');
    for (const id of ["s-max", "s-usd", "s-memory"]) expect(a).not.toContain(`id="${id}"`);
    for (const s of ["Runs at once", "Pause all agents", "Defaults"]) expect(t).not.toContain(s);
    // the old line about Runs on is gone with the old tab
    expect(t).not.toContain("each picks its own under Runs on");
  });
  it("Defaults (HT-22, HT-32): only what the Chief, the Coordinators and the agents start on", () => {
    expect(sections(of("Defaults"))).toEqual(["Defaults"]);
    const t = text(of("Defaults"));
    for (const s of ["Claude Code", "Runs at once", "Pause all agents"]) expect(t).not.toContain(s);
  });
  it("Runs (HT-32): the limits, Pause all agents, the board watch and the Chief's heartbeat (HT-49), memory, Ask the Chief first and Screenshots", () => {
    const a = of("Runs");
    expect(sections(a)).toEqual(["Runs"]);
    for (const id of ["s-max", "s-memory", "s-memory-run", "s-cpu", "s-usd", "s-min", "s-calls", "s-chat-min", "s-chat-calls"]) expect(a).toContain(`id="${id}"`);
    expect(a).not.toContain('id="s-bin"');
    const t = text(a);
    const at = (s: string) => t.indexOf(s);
    for (const s of ["Runs at once", "Pause all agents", "Coordinators watch their boards", "The Chief's heartbeat", "Use memory", "Ask the Chief first", "Screenshots per run"]) expect([s, at(s) > -1]).toEqual([s, true]);
    expect(at("Runs at once")).toBeLessThan(at("Pause all agents"));
    expect(at("Pause all agents")).toBeLessThan(at("Screenshots per run"));
    expect(t).not.toContain("the CLI list");
    // the screenshot settings are on Runs only (Screenshot settings in a card links to #/settings/runs)
    for (const p of panels(html).filter((p) => p.label !== "Runs")) expect(p.html).not.toContain("Screenshots per run");
  });
  it("no tab has an MCP server list (HT-20), and none a Terminal app (HT-3)", () => {
    expect(panels(html).map((p) => p.label)).not.toContain("MCP servers");
    expect(sections(html)).not.toContain("MCP servers");
    // HT-32: only Coding CLIs' intro names them, once, to say the CLI's own are used: no setting about them
    expect(text(html).split("MCP server")).toHaveLength(2);
    expect(text(html).replace(CLIS, "")).not.toMatch(/MCP server/);
    // HT-3: there is no terminal app to make a key for, on any tab
    expect(text(html)).not.toMatch(/terminal app|terminal key/i);
  });
  it("GitHub and Bitbucket: GitHub, then Bitbucket", () => {
    expect(sections(of("GitHub and Bitbucket"))).toEqual(["GitHub", "Bitbucket"]);
  });
  it("Hersir Cloud (GA-360): its own tab after GitHub and Bitbucket, with the cloud icon, told it is open only when it is", () => {
    // GA-328: Use from other devices after Cloud Backup
    expect(sections(of("Hersir Cloud"))).toEqual(["Hersir Cloud", "Use from other devices"]);
    // General is open here: the Cloud tab is on the page but reads nothing yet
    expect(text(of("Hersir Cloud"))).toContain("the cloud tab, not shown");
    expect(text(of("Hersir Cloud"))).toContain("remote, not shown");
    const open = panels(render("cloud")).find((p) => p.label === "Hersir Cloud");
    expect(open?.hidden).toBe(false);
    expect(text(open?.html ?? "")).toContain("the cloud tab, shown");
    expect(text(open?.html ?? "")).toContain("remote, shown");
    // its item comes right after GitHub and Bitbucket, last under Settings in the window (GA-389)
    expect(SETTINGS_ITEMS.map(([, , l]) => l).slice(-2)).toEqual(["GitHub and Bitbucket", "Hersir Cloud"]);
    expect(title(render("cloud"))).toBe("Hersir Cloud");
  });
  it("every section is on exactly one tab", () => {
    const all = sections(html);
    expect(all).toEqual(["Quit", "Updates", "Editor folders", "Claude Desktop", "Data", "Backups", "Font", "Text size", "Theme and density", "Background", "Notifications", "Coding CLIs", "Defaults", "Runs", "Team rules", "GitHub", "Bitbucket", "Hersir Cloud", "Use from other devices"]);
  });
});

describe("saving across tabs", () => {
  it("keeps every tab on the page, so an edit on a tab that isn't open is still there", () => {
    const edited = { ...SETTINGS, claudeBin: "/opt/claude-next", maxConcurrentRuns: 7 };
    const html = render("appearance", edited, "12.5");
    // HT-32: the program is on Coding CLIs, the limits on Runs; both hidden while Appearance is open
    const clis = panels(html).find((p) => p.label === "Coding CLIs");
    const runs = panels(html).find((p) => p.label === "Runs");
    expect(clis?.hidden).toBe(true);
    expect(runs?.hidden).toBe(true);
    expect(clis?.html).toMatch(/id="s-bin"[^>]*value="\/opt\/claude-next"/);
    expect(runs?.html).toMatch(/id="s-max"[^>]*value="7"/);
    expect(runs?.html).toMatch(/id="s-usd"[^>]*value="12.5"/);
  });
  it("Save settings in the content's header saves an edit made on another tab", async () => {
    // edit the Claude Code program on Coding CLIs (HT-32)
    const onAgents = tree("clis");
    const bin = findAll(onAgents.t, (p) => p.id === "s-bin")[0] as { onChange: (e: unknown) => void };
    bin.onChange({ target: { value: "/opt/claude-next" } });
    const edited = onAgents.got[0]?.[0] as Settings;
    expect(edited.claudeBin).toBe("/opt/claude-next");
    // switch to General (the same page, its state kept) and press Save settings
    const onGeneral = tree("general", edited, "3");
    const save = findAll(onGeneral.t, (p) => p.className === "btn primary" && typeof p.onClick === "function")[0] as { onClick: () => void; children: unknown };
    expect(save.children).toBe("Save settings");
    save.onClick();
    await settle();
    const saved = calls.filter(([k]) => k === "saveSettings").map(([, a]) => a[0] as Settings);
    expect(saved).toEqual([{ ...SETTINGS, claudeBin: "/opt/claude-next", maxRunUsd: 3 }]);
  });
  it("the Save settings button is in the content's header, beside the open tab's name, whichever tab is open (GA-389)", () => {
    KEYS.forEach((key, i) => {
      const html = render(key);
      const head = html.slice(0, html.indexOf('<div class="sw-body">'));
      expect(head).toBe(`<header class="sw-head"><h3 id="sw-item" class="sw-title">${LABELS[i]}</h3><div class="actions"><button class="btn primary">Save settings</button></div></header>`);
      expect(html.match(/Save settings<\/button>/g)).toHaveLength(1);
    });
  });
  it("Pause all agents still saves at once, on its own tab", async () => {
    const { t } = tree("runs");
    // found by its label: GA-19's Use memory switch comes after it in Runs
    const pause = checkboxLabelled(t, "Pause all agents");
    pause.onChange({ target: { checked: true } });
    await settle();
    const saved = calls.filter(([k]) => k === "saveSettings").map(([, a]) => a[0] as Settings);
    expect(saved).toEqual([{ ...SETTINGS, agentsPaused: true, maxRunUsd: null }]);
  });
  it("Use memory (GA-19) is in Runs on the Runs tab, after Pause all agents, and saves on its own, not with Save settings", async () => {
    const html = render("runs");
    const agents = panels(html).find((p) => p.label === "Runs")?.html ?? "";
    const runs = agents.slice(agents.indexOf("<h3>Runs</h3>"));
    expect(text(runs)).toContain("Use memory");
    expect(text(runs).indexOf("Pause all agents")).toBeLessThan(text(runs).indexOf("Use memory"));
    // on no other tab
    for (const p of panels(html).filter((p) => p.label !== "Runs")) expect(text(p.html)).not.toContain("Use memory");
    const { t } = tree("runs");
    checkboxLabelled(t, "Use memory").onChange({ target: { checked: false } });
    await settle();
    expect(calls.filter(([k]) => k === "setMemoryEnabled").map(([, a]) => a)).toEqual([[false]]);
    expect(calls.filter(([k]) => k === "saveSettings")).toEqual([]);
  });
});

// GA-94: a Team Lead's answer has limits of its own, Minutes and Tool calls per chat answer, in Runs after the run limits.
describe("Chat answers in Runs (GA-94)", () => {
  it("Runs has Minutes and Tool calls per chat answer after the run limits, with their ranges, on Runs only", () => {
    const html = render("runs", { ...SETTINGS, maxChatMinutes: 120, maxChatToolCalls: 300 });
    const agents = panels(html).find((p) => p.label === "Runs")?.html ?? "";
    const runs = agents.slice(agents.indexOf("<h3>Runs</h3>"));
    expect(runs).toMatch(/<label for="s-chat-min">Minutes per chat answer<\/label><input id="s-chat-min" class="input" type="number" min="5" max="240" value="120"\/>/);
    expect(runs).toMatch(/<label for="s-chat-calls">Tool calls per chat answer<\/label><input id="s-chat-calls" class="input" type="number" min="20" max="500" value="300"\/>/);
    const t = text(runs);
    expect(t).toContain("Minutes per chat answer 5 to 240. The Chief's board check and its look at an agent's question too.");
    expect(t).toContain("Tool calls per chat answer 20 to 500");
    const at = (s: string) => t.indexOf(s);
    expect(at("Tool calls per run")).toBeLessThan(at("Minutes per chat answer"));
    expect(at("Minutes per chat answer")).toBeLessThan(at("Tool calls per chat answer"));
    expect(at("Tool calls per chat answer")).toBeLessThan(at("Pause all agents"));
    for (const p of panels(html).filter((p) => p.label !== "Runs")) expect(p.html).not.toContain("per chat answer");
  });
  it("shows 15 and 60 when Settings has today's values", () => {
    const agents = panels(render("runs")).find((p) => p.label === "Runs")?.html ?? "";
    expect(agents).toMatch(/id="s-chat-min"[^>]*value="15"/);
    expect(agents).toMatch(/id="s-chat-calls"[^>]*value="60"/);
  });
  it("Save settings saves both with the rest, as numbers", async () => {
    const first = tree("runs");
    (findAll(first.t, (p) => p.id === "s-chat-min")[0] as { onChange: (e: unknown) => void }).onChange({ target: { value: "120" } });
    const withMinutes = first.got[0]?.[0] as Settings;
    expect(withMinutes.maxChatMinutes).toBe(120);
    const second = tree("runs", withMinutes);
    (findAll(second.t, (p) => p.id === "s-chat-calls")[0] as { onChange: (e: unknown) => void }).onChange({ target: { value: "300" } });
    const edited = second.got[0]?.[0] as Settings;
    expect(edited).toEqual({ ...SETTINGS, maxChatMinutes: 120, maxChatToolCalls: 300 });
    const third = tree("runs", edited);
    const save = findAll(third.t, (p) => p.className === "btn primary" && typeof p.onClick === "function")[0] as { onClick: () => void; children: unknown };
    expect(save.children).toBe("Save settings");
    save.onClick();
    await settle();
    const saved = calls.filter(([k]) => k === "saveSettings").map(([, a]) => a[0] as Settings);
    expect(saved).toEqual([{ ...SETTINGS, maxChatMinutes: 120, maxChatToolCalls: 300, maxRunUsd: null }]);
  });
  // GA-99: the run limits and the chat answer limits, all four edited, go in one save
  it("Save settings sends edited run limits and chat answer limits together", async () => {
    const edit = (s: Settings, id: string, value: string) => {
      const r = tree("runs", s);
      (findAll(r.t, (p) => p.id === id)[0] as { onChange: (e: unknown) => void }).onChange({ target: { value } });
      return r.got[0]?.[0] as Settings;
    };
    let s = SETTINGS;
    for (const [id, value] of [["s-min", "30"], ["s-chat-min", "200"], ["s-calls", "150"], ["s-chat-calls", "450"]]) s = edit(s, id, value);
    const both = { ...SETTINGS, maxRunMinutes: 30, maxRunToolCalls: 150, maxChatMinutes: 200, maxChatToolCalls: 450 };
    expect(s).toEqual(both);
    const save = findAll(tree("runs", s).t, (p) => p.className === "btn primary" && typeof p.onClick === "function")[0] as { onClick: () => void };
    save.onClick();
    await settle();
    const saved = calls.filter(([k]) => k === "saveSettings").map(([, a]) => a[0] as Settings);
    expect(saved).toEqual([{ ...both, maxRunUsd: null }]);
  });
});

// GA-202: Memory for agent runs, in Runs right under Runs at once: the backend's value (half of the computer's memory
// until it is set), a hint with the computer's memory, and where the system doesn't enforce it, that Gizai only waits.
describe("Memory for agent runs in Runs (GA-202)", () => {
  const MEM: Settings = { ...SETTINGS, runsMemoryGb: 32, computerMemoryGb: 64, runsMemoryEnforced: true };
  const runsOf = (html: string) => {
    const agents = panels(html).find((p) => p.label === "Runs")?.html ?? "";
    return agents.slice(agents.indexOf("<h3>Runs</h3>"));
  };
  const saveButton = (t: ReactNode) =>
    findAll(t, (p) => p.className === "btn primary" && typeof p.onClick === "function")[0] as { onClick: () => void; children: unknown };
  it("is right under Runs at once, in GB, with what the backend has (half of the computer's memory until it is set) and the hint", () => {
    const runs = runsOf(render("runs", MEM));
    expect(runs).toMatch(/<label for="s-memory">Memory for agent runs<\/label>.*<input id="s-memory" class="input" type="number" min="2" max="64" step="1" value="32"\/><span class="faint">GB<\/span>/);
    const t = text(runs);
    expect(t).toContain("Memory for agent runs GB All agent runs together. This computer has 64 GB.");
    expect(t).not.toContain("only waits for free memory");
    const at = (s: string) => t.indexOf(s);
    expect(at("Runs at once")).toBeLessThan(at("Memory for agent runs"));
    expect(at("Memory for agent runs")).toBeLessThan(at("Spend per run"));
    // on no other tab
    for (const p of panels(render("runs", MEM)).filter((p) => p.label !== "Runs")) expect(p.html).not.toContain("s-memory");
  });
  it("says that Hersir only waits for free memory where the system doesn't enforce the limit", () => {
    const t = text(runsOf(render("runs", { ...MEM, computerMemoryGb: 16, runsMemoryGb: 8, runsMemoryEnforced: false })));
    expect(runsOf(render("runs", { ...MEM, computerMemoryGb: 16, runsMemoryGb: 8, runsMemoryEnforced: false }))).toMatch(/id="s-memory"[^>]*max="16"[^>]*value="8"/);
    // GA-393: in one line, with this computer's GB
    expect(t).toContain("Memory for agent runs GB This computer has 16 GB; here Hersir only waits for free memory to start a run.");
  });
  it("Save settings saves an edited value with the rest", async () => {
    const first = tree("runs", MEM);
    (findAll(first.t, (p) => p.id === "s-memory")[0] as { onChange: (e: unknown) => void }).onChange({ target: { value: "24" } });
    const edited = first.got[0]?.[0] as Settings;
    expect(edited).toEqual({ ...MEM, runsMemoryGb: 24 });
    saveButton(tree("runs", edited).t).onClick();
    await settle();
    const saved = calls.filter(([k]) => k === "saveSettings").map(([, a]) => a[0] as Settings);
    expect(saved).toEqual([{ ...MEM, runsMemoryGb: 24, maxRunUsd: null }]);
  });
  it("Save settings refuses an emptied field or less than 2 GB with a message, and doesn't save", async () => {
    for (const value of ["", "1", "2.5"]) {
      calls.length = 0;
      const first = tree("runs", MEM);
      (findAll(first.t, (p) => p.id === "s-memory")[0] as { onChange: (e: unknown) => void }).onChange({ target: { value } });
      const edited = first.got[0]?.[0] as Settings;
      const second = tree("runs", edited);
      saveButton(second.t).onClick();
      await settle();
      expect(calls.filter(([k]) => k === "saveSettings")).toEqual([]);
      // the page's third state is its message
      expect(second.got[2]).toEqual([{ ok: false, text: "Memory for agent runs is a whole number of GB, 2 or more." }]);
    }
  });
  it("shows the backend's refusal of more than the computer has", async () => {
    const edited = { ...MEM, runsMemoryGb: 65 };
    const r = tree("runs", edited);
    const refused = "memory for agent runs may be between 2 and 64 GB: this computer has 64 GB";
    const api = await import("../api");
    const spy = vi.spyOn(api, "saveSettings").mockRejectedValueOnce(refused);
    saveButton(r.t).onClick();
    await settle();
    expect(spy).toHaveBeenCalledWith({ ...edited, maxRunUsd: null });
    expect(r.got[2]).toEqual([{ ok: false, text: refused }]);
    spy.mockRestore();
  });
});

// GA-277: Memory per run, right under Memory for agent runs: the backend's value (half of Memory for agent runs until it
// is set), 2 GB up to Memory for agent runs, and the card's hint word for word. After a save the page shows what the
// backend has now.
describe("Memory per run in Runs (GA-277)", () => {
  const MEM: Settings = { ...SETTINGS, runsMemoryGb: 32, runsMemoryPerRunGb: 16, computerMemoryGb: 64, runsMemoryEnforced: true };
  // GA-393: in one line
  const HINT = "One run and all it starts. Half of Memory for agent runs until you set it.";
  const runsOf = (html: string) => {
    const agents = panels(html).find((p) => p.label === "Runs")?.html ?? "";
    return agents.slice(agents.indexOf("<h3>Runs</h3>"));
  };
  const saveButton = (t: ReactNode) =>
    findAll(t, (p) => p.className === "btn primary" && typeof p.onClick === "function")[0] as { onClick: () => void; children: unknown };
  /** The settings after typing `value` in Memory per run. */
  const edit = (s: Settings, value: string) => {
    const first = tree("runs", s);
    (findAll(first.t, (p) => p.id === "s-memory-run")[0] as { onChange: (e: unknown) => void }).onChange({ target: { value } });
    return first.got[0]?.[0] as Settings;
  };
  it("is right under Memory for agent runs, in GB, from 2 up to Memory for agent runs, with the backend's value and the hint word for word", () => {
    const runs = runsOf(render("runs", MEM));
    expect(runs).toMatch(/<label for="s-memory-run">Memory per run<\/label>.*<input id="s-memory-run" class="input" type="number" min="2" max="32" step="1" value="16"\/><span class="faint">GB<\/span>/);
    const t = text(runs);
    expect(t).toContain(`Memory for agent runs GB All agent runs together. This computer has 64 GB. Memory per run GB ${HINT} CPU for agents`);
    // GA-369: CPU for agents comes right after it, then Spend per run
    expect(t.indexOf("CPU for agents")).toBeLessThan(t.indexOf("Spend per run"));
    // on no other tab
    for (const p of panels(render("runs", MEM)).filter((p) => p.label !== "Runs")) expect(p.html).not.toContain("s-memory-run");
  });
  it("shows what the backend has: half of Memory for agent runs, rounded down and at least 2, until it is set", () => {
    for (const [runs, half] of [[32, 16], [31, 15], [3, 2]]) {
      expect(runsOf(render("runs", { ...MEM, runsMemoryGb: runs, runsMemoryPerRunGb: half }))).toMatch(new RegExp(`id="s-memory-run"[^>]*max="${runs}"[^>]*value="${half}"`));
    }
  });
  it("Save settings saves an edited value with the rest, then shows what the backend has now", async () => {
    const edited = edit(MEM, "8");
    expect(edited).toEqual({ ...MEM, runsMemoryPerRunGb: 8 });
    const api = await import("../api");
    const now = { ...MEM, runsMemoryPerRunGb: 8 };
    const read = vi.spyOn(api, "getSettings").mockResolvedValueOnce(now);
    const r = tree("runs", edited);
    saveButton(r.t).onClick();
    await settle();
    await settle();
    expect(calls.filter(([k]) => k === "saveSettings").map(([, a]) => a[0])).toEqual([{ ...MEM, runsMemoryPerRunGb: 8, maxRunUsd: null }]);
    expect(r.got[2]).toEqual([{ ok: true, text: "Settings saved." }]);
    expect(read).toHaveBeenCalledTimes(1);
    expect(r.got[0]).toEqual([now]);
    read.mockRestore();
  });
  it("sends Memory per run as the backend showed it back as it came, also after an edit, and doesn't show it as a field", async () => {
    const read = { ...MEM, runsMemoryPerRunShownGb: 16 };
    expect(render("runs", read)).toBe(render("runs", MEM));
    const edited = edit(read, "8");
    expect(edited).toEqual({ ...read, runsMemoryPerRunGb: 8, runsMemoryPerRunShownGb: 16 });
    const api = await import("../api");
    const get = vi.spyOn(api, "getSettings").mockResolvedValueOnce({ ...read, runsMemoryPerRunGb: 8, runsMemoryPerRunShownGb: 8 });
    const r = tree("runs", edited);
    saveButton(r.t).onClick();
    await settle();
    await settle();
    expect(calls.filter(([k]) => k === "saveSettings").map(([, a]) => a[0])).toEqual([{ ...read, runsMemoryPerRunGb: 8, runsMemoryPerRunShownGb: 16, maxRunUsd: null }]);
    expect(r.got[0]).toEqual([{ ...read, runsMemoryPerRunGb: 8, runsMemoryPerRunShownGb: 8 }]);
    get.mockRestore();
  });
  it("Save settings refuses an emptied field or less than 2 GB with a message, and doesn't save", async () => {
    for (const value of ["", "1", "2.5"]) {
      calls.length = 0;
      const second = tree("runs", edit(MEM, value));
      saveButton(second.t).onClick();
      await settle();
      expect(calls.filter(([k]) => k === "saveSettings")).toEqual([]);
      expect(second.got[2]).toEqual([{ ok: false, text: "Memory per run is a whole number of GB, 2 or more." }]);
    }
  });
  it("shows the backend's refusal of more than Memory for agent runs, and keeps what you typed", async () => {
    const edited = { ...MEM, runsMemoryPerRunGb: 40 };
    const r = tree("runs", edited);
    const refused = "memory per run may be between 2 and 32 GB: memory for agent runs is 32 GB";
    const api = await import("../api");
    const spy = vi.spyOn(api, "saveSettings").mockRejectedValueOnce(refused);
    saveButton(r.t).onClick();
    await settle();
    await settle();
    expect(spy).toHaveBeenCalledWith({ ...edited, maxRunUsd: null });
    expect(r.got[2]).toEqual([{ ok: false, text: refused }]);
    expect(calls.filter(([k]) => k === "getSettings")).toEqual([]);
    expect(r.got[0] ?? []).toEqual([]);
    spy.mockRestore();
  });
});

/** The checkbox inside the `label.check` whose text is `label`. */
function checkboxLabelled(t: ReactNode, label: string) {
  const labels = findAll(t, (p) => p.className === "check" && ([] as unknown[]).concat(p.children).includes(label));
  expect(labels.length).toBe(1);
  return findAll(labels[0].children as ReactNode, (p) => p.type === "checkbox")[0] as unknown as { onChange: (e: unknown) => void };
}

// GA-282: Settings → General → Data has Hersir's logs right after Run logs: the logs folder in mono like the rows above it
// (<data folder>/logs until get_logs_info answers; LogsSetting.test.tsx tests the answer), Open folder, and the card's hint
// word for word. The other rows of Data stay as they were, and no other tab has it.
describe("Hersir's logs in General → Data (GA-282)", () => {
  // GA-393: in one line
  const HINT = "One file per start; the 20 newest are kept.";
  const dataOf = (html: string) => {
    const general = panels(html).find((p) => p.label === "General")?.html ?? "";
    const from = general.indexOf("<h3>Data</h3>");
    return general.slice(from, general.indexOf("<h3>Backups</h3>", from));
  };
  const labels = (html: string) => [...html.matchAll(/<div class="field( wide)?"[^>]*><label[^>]*>([^<]+)<\/label>/g)].map((m) => [m[2]!.replace(/&#x27;/g, "'"), !!m[1]]);
  // GA-393: the folders are rows in the Settings window; the card worktrees, a list, stay wide. HT-116: the two worktree
  // settings come before the list, which shows every card's worktree.
  it("comes right after Run logs, and Data's other rows are as they were", () => {
    expect(labels(dataOf(render()))).toEqual([["Data folder", false], ["Worktrees", false], ["Run logs", false], ["Hersir's logs", false],
      ["Remove an idle card's worktree after (days)", false], ["Worktrees per project", false], ["Card worktrees", true]]);
  });
  it("shows the folder in mono like the rows above it, an Open folder button and the hint word for word", () => {
    const data = dataOf(render());
    const row = data.slice(data.indexOf("<label>Hersir&#x27;s logs</label>"), data.indexOf("<label for=\"s-wt-idle\">"));
    expect(row).toContain('<span class="mono bk-folder">/home/you/.local/share/gizai/logs</span>');
    expect(data).toContain('<span class="mono">/home/you/.local/share/gizai/runs</span>');
    expect(row).toMatch(/<button type="button" class="btn sm"><svg[^>]*>.*<\/svg>Open folder<\/button>/);
    expect(text(row)).toBe(`Hersir's logs /home/you/.local/share/gizai/logs Open folder ${HINT}`);
  });
  it("follows the data folder in Settings until Hersir names the logs folder", () => {
    const data = dataOf(render(undefined, { ...SETTINGS, dataDir: "/srv/hersir" }));
    expect(data).toContain('<span class="mono bk-folder">/srv/hersir/logs</span>');
  });
  it("is on General only", () => {
    for (const p of panels(render()).filter((p) => p.label !== "General")) expect(text(p.html)).not.toContain("Hersir's logs");
  });
});

// GA-369 QA: CPU for agents, in Runs right under Memory per run: the backend's value (all cores but a quarter until it is
// set), in cores from 1 up to the computer's, with the hint for how the system holds the cap. When the agent runs' slice
// lacks the cpu or io controller, the one command that turns it on as Run this for me, with what is missing above it.
describe("CPU for agents in Runs (GA-369)", () => {
  const FIX = "sudo sh -c 'mkdir -p /etc/systemd/system/user@.service.d && printf \"[Service]\\nDelegate=pids memory cpu io\\n\" > /etc/systemd/system/user@.service.d/hersir-delegate.conf && systemctl daemon-reload'";
  const CPU: Settings = { ...SETTINGS, runsMemoryGb: 32, runsMemoryPerRunGb: 16, computerMemoryGb: 64, runsMemoryEnforced: true,
    runsCpuCores: 12, computerCores: 16, runsCpuCap: "slice", runsMissingControllers: [], runsControllersFix: null };
  const runsOf = (html: string) => {
    const agents = panels(html).find((p) => p.label === "Runs")?.html ?? "";
    return agents.slice(agents.indexOf("<h3>Runs</h3>"));
  };
  const plain = (html: string) => text(html).replace(/&quot;/g, '"').replace(/&gt;/g, ">");
  const saveButton = (t: ReactNode) =>
    findAll(t, (p) => p.className === "btn primary" && typeof p.onClick === "function")[0] as { onClick: () => void };
  const edit = (s: Settings, value: string) => {
    const first = tree("runs", s);
    (findAll(first.t, (p) => p.id === "s-cpu")[0] as { onChange: (e: unknown) => void }).onChange({ target: { value } });
    return first.got[0]?.[0] as Settings;
  };
  it("is right under Memory per run, in cores from 1 up to the computer's, with the backend's value and the hint", () => {
    const runs = runsOf(render("runs", CPU));
    expect(runs).toMatch(/<label for="s-cpu">CPU for agents<\/label>.*<input id="s-cpu" class="input" type="number" min="1" max="16" step="1" value="12"\/><span class="faint">cores<\/span>/);
    const t = text(runs);
    // GA-393: in one line, with this computer's cores
    expect(t).toContain("CPU for agents cores This computer has 16 cores. All agents together, at low priority.");
    const at = (s: string) => t.indexOf(s);
    expect(at("Memory per run")).toBeLessThan(at("CPU for agents"));
    expect(at("CPU for agents")).toBeLessThan(at("Spend per run"));
    expect(t).not.toContain("Run this once");
    expect(runs).not.toContain("run-for-me");
    for (const p of panels(render("runs", CPU)).filter((p) => p.label !== "Runs")) expect(p.html).not.toContain("s-cpu");
  });
  it("says macOS has no cap", () => {
    expect(text(runsOf(render("runs", { ...CPU, computerCores: 10, runsCpuCores: 6, runsCpuCap: "macos" }))))
      .toContain("CPU for agents cores This computer has 10 cores. Low priority only: macOS has no CPU cap.");
  });
  it("shows what the slice lacks and the one command that turns it on as Run this for me, without Done, continue", () => {
    const html = runsOf(render("runs", { ...CPU, runsMissingControllers: ["io"], runsControllersFix: FIX }));
    const t = plain(html);
    expect(html).toContain('<div class="run-for-me" role="group" aria-label="Run this for me">');
    expect(t).toContain(`CPU and disk priority Agents get no disk priority: your user's systemd doesn't hand Hersir the io controller. Run this once to turn it on: ${FIX} Copy It asks for your password (sudo) and adds one Delegate= line for your user's systemd. It holds once you log out and back in.`);
    expect(t).not.toContain("Done, continue");
    expect(t).not.toContain("asks you to run");
    const at = (s: string) => t.indexOf(s);
    expect(at("CPU for agents")).toBeLessThan(at("CPU and disk priority"));
    expect(at("CPU and disk priority")).toBeLessThan(at("Spend per run"));
    // the cpu controller missing too: the cap doesn't hold, and the note names both
    const both = plain(runsOf(render("runs", { ...CPU, runsCpuCap: "no_cpu", runsMissingControllers: ["cpu", "io"], runsControllersFix: FIX })));
    expect(both).toContain("CPU for agents cores This computer has 16 cores. Low priority only: systemd lacks the cpu controller.");
    expect(both).toContain("Agents get no CPU weight, CPU cap or disk priority: your user's systemd doesn't hand Hersir the cpu and io controllers. Run this once to turn them on:");
    // without the command, nothing is shown
    expect(runsOf(render("runs", { ...CPU, runsMissingControllers: ["io"], runsControllersFix: null }))).not.toContain("run-for-me");
  });
  it("Save settings saves an edited value with the rest, and refuses an emptied field or less than 1 core with a message", async () => {
    const edited = edit(CPU, "8");
    expect(edited).toEqual({ ...CPU, runsCpuCores: 8 });
    saveButton(tree("runs", edited).t).onClick();
    await settle();
    expect(calls.filter(([k]) => k === "saveSettings").map(([, a]) => a[0])).toEqual([{ ...CPU, runsCpuCores: 8, maxRunUsd: null }]);
    for (const value of ["", "0", "2.5"]) {
      calls.length = 0;
      const second = tree("runs", edit(CPU, value));
      saveButton(second.t).onClick();
      await settle();
      expect(calls.filter(([k]) => k === "saveSettings")).toEqual([]);
      expect(second.got[2]).toEqual([{ ok: false, text: "CPU for agents is a whole number of cores, 1 or more." }]);
    }
  });
  it("shows the backend's refusal of more than the computer has", async () => {
    const edited = { ...CPU, runsCpuCores: 17 };
    const r = tree("runs", edited);
    const refused = "CPU for agents may be between 1 and 16 cores: this computer has 16";
    const api = await import("../api");
    const spy = vi.spyOn(api, "saveSettings").mockRejectedValueOnce(refused);
    saveButton(r.t).onClick();
    await settle();
    expect(spy).toHaveBeenCalledWith({ ...edited, maxRunUsd: null });
    expect(r.got[2]).toEqual([{ ok: false, text: refused }]);
    spy.mockRestore();
  });
});

// GA-328 QA: on another computer's workspace (research 3.12; GA-317's C7) the tabs that run programs on that computer, widen
// what its agents may run, or are its own accounts are read-only, with "Change this on PC" and the lock at their top and
// their fields disabled; Appearance is this window's own and Notifications are PC's and may be changed from here.
const hostsStore = await import("../lib/hosts");
describe("on PC's workspace (GA-328): host-only tabs are read-only", () => {
  const mac = { id: "this", name: "MacBook", state: "this" as const, offlineSince: null, inbox: 0, message: null, projects: [] };
  const pc = { id: "pc", name: "PC", state: "connected" as const, offlineSince: null, inbox: 0, message: null, projects: [] };
  const onPc = async () => { hostsStore.resetHosts(); hostsStore.putHosts([mac, pc]); await hostsStore.select("pc"); };
  const LOCK = '<div class="host-lock" role="note">';
  const locked = (panel: string) => panel.includes(LOCK) && panel.includes('<fieldset class="host-locked" disabled="">') && text(panel).includes("Change this on PC");

  it("General, Coding CLIs, Defaults, Runs and GitHub and Bitbucket (HT-32: what Agents and runs was): Change this on PC at the top, the fields disabled", async () => {
    await onPc();
    const html = render();
    const by = (l: string) => panels(html).find((p) => p.label === l)?.html ?? "";
    for (const l of ["General", "Coding CLIs", "Defaults", "Runs", "GitHub and Bitbucket"]) {
      expect([l, locked(by(l))]).toEqual([l, true]);
      // the note comes first, before the tab's first section
      expect(by(l).indexOf(LOCK)).toBeLessThan(by(l).indexOf('<section class="form-section">'));
      expect(by(l)).toContain("lucide-lock");
    }
    for (const l of ["Appearance", "Notifications"]) expect([l, by(l).includes(LOCK) || by(l).includes("host-locked")]).toEqual([l, false]);
    // the worktrees and Claude Desktop are this computer's: PC's are on PC
    expect(text(by("General"))).toContain("Card worktrees");
    expect(text(by("General"))).toContain("On PC.");
    expect(text(by("General"))).not.toContain("the old worktrees");
    // HT-20: Claude Desktop is on General now, and only for this computer
    expect(sections(by("General"))).not.toContain("Claude Desktop");
    expect(text(by("General"))).not.toContain("the Claude Desktop section");
    hostsStore.resetHosts();
  });

  it("Hersir Cloud is PC's own, changed on PC: only the note, neither its account nor Use from other devices", async () => {
    await onPc();
    const cloud = panels(render("cloud")).find((p) => p.label === "Hersir Cloud")?.html ?? "";
    expect(cloud).toContain(LOCK);
    expect(text(cloud)).toContain("Change this on PC");
    expect(text(cloud)).not.toContain("the cloud tab");
    expect(text(cloud)).not.toContain("remote, shown");
    hostsStore.resetHosts();
  });

  it("Save settings is off on a read-only tab, on for Appearance and Notifications; on this computer nothing is locked", async () => {
    await onPc();
    const save = (tab: string) => /<div class="actions"><button class="btn primary"( disabled="")?>Save settings<\/button>/.exec(render(tab))?.[1] === undefined;
    expect(KEYS.map((k) => [k, save(k)])).toEqual([["general", false], ["appearance", true], ["notifications", true], ["clis", false], ["defaults", false], ["runs", false], ["team", false], ["github", false], ["cloud", false]]);
    hostsStore.resetHosts();
    const html = render();
    expect(html).not.toContain("host-lock");
    expect(html).not.toContain("host-locked");
    expect(KEYS.every((k) => save(k))).toBe(true);
  });
});

// GA-393 QA: a Memory for agent runs, Memory per run or CPU for agents value that Save settings refuses (its own check or the
// backend's "may be between" refusal) shows in full under its own row, as well as in the message, and the row keeps its
// hint with this computer's GB or cores beside it. Another refusal, or a save that works, shows under no row.
describe("a refused Memory or CPU value under its row (GA-393)", () => {
  const RUNS: Settings = { ...SETTINGS, runsMemoryGb: 32, runsMemoryPerRunGb: 16, computerMemoryGb: 64, runsMemoryEnforced: true,
    runsCpuCores: 12, computerCores: 16, runsCpuCap: "slice", runsMissingControllers: [], runsControllersFix: null };
  const IDS = { memory: "s-memory", perRun: "s-memory-run", cpu: "s-cpu" } as const;
  const HINTS = { memory: "All agent runs together. This computer has 64 GB.", perRun: "One run and all it starts. Half of Memory for agent runs until you set it.",
    cpu: "This computer has 16 cores. All agents together, at low priority." } as const;
  /** The page as it shows with `runsErr`, the refused value it keeps (its seventh state). */
  const withRefused = (runsErr: unknown, s: Settings = RUNS) => {
    queue.push(...states(s, "", runsErr));
    try { return renderToStaticMarkup(<SettingsPage tab="runs" />); } finally { queue.length = 0; }
  };
  /** One field's markup, from its label to the next field. */
  const row = (html: string, id: string) => {
    const from = html.indexOf(`<label for="${id}">`);
    expect(from).toBeGreaterThan(-1);
    return html.slice(from, html.indexOf('<div class="field', from));
  };
  const saveButton = (t: ReactNode) =>
    findAll(t, (p) => p.className === "btn primary" && typeof p.onClick === "function")[0] as { onClick: () => void };
  const edit = (id: string, value: string) => {
    const first = tree("runs", RUNS);
    (findAll(first.t, (p) => p.id === id)[0] as { onChange: (e: unknown) => void }).onChange({ target: { value } });
    return first.got[0]?.[0] as Settings;
  };
  /** Save settings on `s`: what the page set as its message (third state) and as the refused value (seventh). */
  const save = async (s: Settings, refused?: string) => {
    const api = await import("../api");
    const spy = refused ? vi.spyOn(api, "saveSettings").mockRejectedValueOnce(refused) : null;
    const r = tree("runs", s);
    saveButton(r.t).onClick();
    await settle();
    await settle();
    spy?.mockRestore();
    return { msg: r.got[2], runsErr: r.got[6] };
  };

  it("shows a refused value in full under its own row, after the row's hint, and under no other row", () => {
    const texts = {
      memory: "memory for agent runs may be between 2 and 64 GB: this computer has 64 GB",
      perRun: "memory per run may be between 2 and 32 GB: memory for agent runs is 32 GB",
      cpu: "CPU for agents may be between 1 and 16 cores: this computer has 16",
    } as const;
    for (const key of ["memory", "perRun", "cpu"] as const) {
      const html = withRefused({ key, text: texts[key] });
      expect(row(html, IDS[key])).toMatch(new RegExp(`<span class="hint">${HINTS[key]}</span><span class="error">${texts[key]}</span></div>$`));
      for (const other of (["memory", "perRun", "cpu"] as const).filter((k) => k !== key)) {
        expect(row(html, IDS[other])).not.toContain('class="error"');
        expect(row(html, IDS[other])).toContain(`<span class="hint">${HINTS[other]}</span>`);
      }
    }
  });
  it("shows no error under the rows when nothing was refused", () => {
    const html = withRefused(null);
    for (const key of ["memory", "perRun", "cpu"] as const) {
      expect(row(html, IDS[key])).toMatch(new RegExp(`<span class="hint">${HINTS[key]}</span></div>$`));
    }
  });
  it("keeps Settings' own refusal of an emptied field for the field it is about, with the message", async () => {
    const own = [
      ["s-memory", "1", "memory", "Memory for agent runs is a whole number of GB, 2 or more."],
      ["s-memory-run", "", "perRun", "Memory per run is a whole number of GB, 2 or more."],
      ["s-cpu", "0", "cpu", "CPU for agents is a whole number of cores, 1 or more."],
    ] as const;
    for (const [id, value, key, text] of own) {
      calls.length = 0;
      const got = await save(edit(id, value));
      expect(calls.filter(([k]) => k === "saveSettings")).toEqual([]);
      expect(got.msg).toEqual([{ ok: false, text }]);
      expect(got.runsErr).toEqual([{ key, text }]);
    }
  });
  it("keeps the backend's refusal for the field it names: Memory per run's names Memory for agent runs too, and is Memory per run's", async () => {
    const backend = [
      ["memory for agent runs may be between 2 and 64 GB: this computer has 64 GB", "memory"],
      ["memory per run may be between 2 and 32 GB: memory for agent runs is 32 GB", "perRun"],
      ["CPU for agents may be between 1 and 16 cores: this computer has 16", "cpu"],
    ] as const;
    for (const [text, key] of backend) {
      const got = await save({ ...RUNS, runsMemoryGb: 33 }, text);
      expect(got.msg).toEqual([{ ok: false, text }]);
      // cleared before the save, then the refusal
      expect(got.runsErr).toEqual([null, { key, text }]);
    }
  });
  it("shows another refusal in the message only, and a save that works clears the refused value", async () => {
    const other = await save(RUNS, "database is locked");
    expect(other.msg).toEqual([{ ok: false, text: "database is locked" }]);
    expect(other.runsErr).toEqual([null]);
    const ok = await save(RUNS);
    expect(ok.msg).toEqual([{ ok: true, text: "Settings saved." }]);
    expect(ok.runsErr).toEqual([null]);
  });
});

// HT-43 QA: the computers moved from the rail into Settings → Hersir Cloud, whose first section is Computers (the real
// ComputersSettings, RemoteScreens.test.tsx tests its rows): on this computer before Hersir Cloud's account and Use from other
// devices, on PC's workspace before "Change this on PC". Its Show closes the Settings window (SettingsPage hands it onClose).
// On another computer that can't be reached the page reads no settings (they are refused at once, "PC is offline."): its
// Hersir Cloud tab still shows Computers, the chip's way back, and the other tabs say the refusal.
describe("Settings → Hersir Cloud starts with Computers (HT-43)", () => {
  const mac = { id: "this", name: "MacBook", state: "this" as const, offlineSince: null, inbox: 0, message: null, projects: [] };
  const pc = { id: "pc", name: "PC", state: "connected" as const, offlineSince: null, inbox: 2, message: null, projects: [] };
  /** Each section's title in the panel, Computers (which has an id) too. */
  const all = (panel: string) => [...panel.matchAll(/<section class="form-section"(?: id="[^"]*")?><header><h3>([^<]+)<\/h3>/g)].map((m) => m[1]);
  const cloudOf = (html: string) => panels(html).find((p) => p.label === "Hersir Cloud")?.html ?? "";
  const rowsOf = (panel: string) => [...panel.matchAll(/<li class="host-row[^"]*" data-state="[^"]*"[^>]*>([\s\S]*?)<\/li>/g)].map((m) => text(m[1]));

  it("on this computer: Computers first, then Hersir Cloud and Use from other devices; MacBook reads This computer and Shown now", async () => {
    hostsStore.resetHosts(); hostsStore.putHosts([mac, pc]);
    try {
      const cloud = cloudOf(render("cloud"));
      expect(all(cloud)).toEqual(["Computers", "Hersir Cloud", "Use from other devices"]);
      expect(cloud).toContain('<section class="form-section" id="computers">');
      expect(rowsOf(cloud)).toEqual(["MacBook This computer Shown now", "PC PC Connected 2 Show"]);
      // HT-176: the account's computers are listed by themselves; nothing pairs them
      expect(text(cloud)).not.toContain("Add a computer");
      // the other tabs have no Computers
      for (const p of panels(render("cloud")).filter((x) => x.label !== "Hersir Cloud")) expect(p.html).not.toContain('id="computers"');
    } finally { hostsStore.resetHosts(); }
  });

  it("on PC's workspace: Computers first, then Change this on PC; PC is Shown now and MacBook has Show", async () => {
    hostsStore.resetHosts(); hostsStore.putHosts([mac, pc]); await hostsStore.select("pc");
    try {
      const cloud = cloudOf(render("cloud"));
      expect(all(cloud)[0]).toBe("Computers");
      expect(cloud.indexOf('id="computers"')).toBeLessThan(cloud.indexOf('<div class="host-lock" role="note">'));
      expect(rowsOf(cloud)).toEqual(["MacBook This computer Show", "PC PC Connected 2 Shown now"]);
    } finally { hostsStore.resetHosts(); }
  });

  it("without Remote (no hosts): no Computers section", () => {
    hostsStore.resetHosts();
    const cloud = cloudOf(render("cloud"));
    expect(all(cloud)).toEqual(["Hersir Cloud", "Use from other devices"]);
    expect(cloud).not.toContain("computers");
  });

  it("the page hands Computers the window's onClose, so Show closes Settings (Show's switch: RemoteScreens.test.tsx)", async () => {
    hostsStore.resetHosts(); hostsStore.putHosts([mac, pc]);
    try {
      const closed: string[] = [];
      const onClose = () => closed.push("closed");
      sets = [];
      queue.push(...states());
      let page: ReactNode;
      try { page = SettingsPage({ tab: "cloud", onClose }); } finally { sets = null; queue.length = 0; }
      const computers = findAll(page, (p) => "onShown" in p);
      expect(computers).toHaveLength(1);
      expect(computers[0].onShown).toBe(onClose);
    } finally { hostsStore.resetHosts(); }
  });

  it("on PC while PC can't be reached: the Hersir Cloud tab shows Computers alone (no refusal there), another tab says PC is offline.", async () => {
    hostsStore.resetHosts(); hostsStore.putHosts([mac, { ...pc, state: "offline" as const, offlineSince: null }]); await hostsStore.select("pc");
    try {
      const at = (tab: string) => {
        // no settings (getSettings was refused), and the refusal as the page's message
        queue.push(null, "", { ok: false, text: "PC is offline." }, false, 0, null, null, []);
        try { return renderToStaticMarkup(<SettingsPage tab={tab} />); } finally { queue.length = 0; }
      };
      const cloud = at("cloud");
      expect(all(cloud)).toEqual(["Computers"]);
      expect(rowsOf(cloud)).toEqual(["MacBook This computer Show", "PC PC Offline Shown now"]);
      expect(text(cloud)).not.toContain("PC is offline.");
      expect(title(cloud)).toBe("Hersir Cloud");
      const general = at("general");
      expect(text(general)).toContain("PC is offline.");
      expect(general).not.toContain('id="computers"');
      expect(title(general)).toBe("General");
    } finally { hostsStore.resetHosts(); }
  });
});
