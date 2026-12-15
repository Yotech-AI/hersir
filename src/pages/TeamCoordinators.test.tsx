// HT-44 QA: the Team page lists each project's Coordinator under the heading "Coordinators", after the board's agents (the
// organisation chart), with the key of the project it coordinates. A Coordinator works on no column, so it isn't on the chart.
// A team without Coordinators shows no such heading. Rendered to HTML on the server, as TeamPick.test.tsx does: each api call
// names itself, so the replaced useData hands back its fixture.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Team, TeamSummary } from "../types";

const page = vi.hoisted(() => ({ data: {} as Record<string, unknown>, live: [] as { agentId: string }[] }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useSyncExternalStore = ((_subscribe: unknown, snapshot: () => unknown) => snapshot()) as typeof R.useSyncExternalStore;
  return { ...R, default: { ...R, useSyncExternalStore }, useSyncExternalStore };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("../api", async (orig) => {
  const as = (key: string) => { const p = { key, catch: () => p }; return p; };
  return { ...(await orig<object>()), listProjects: () => as("projects"), listTeams: () => as("teams"), getTeam: () => as("team"),
    // HT-54: what each Coordinator does now (lib/coordinators' useCoordinators reads it)
    coordinators: () => as("coordinators") };
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => { key?: string }) => ({ data: page.data[fetch()?.key ?? ""] ?? null, error: null, reload: () => {}, setData: () => {} }),
}));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => page.live }));
vi.mock("../lib/drawers", async (orig) => ({ ...(await orig<object>()), useDrawer: () => () => {} }));
vi.mock("../components/chat/useChat", () => ({ useChatLive: () => [] }));
vi.mock("../components/UpdateNotice", () => ({ UpdateNotice: () => null }));

const { TeamPage } = await import("./TeamPage");

const agent = (actorId: string, name: string, roleKey: string, extra: object = {}) => ({ actorId, name, kind: "agent", roleKey, handle: actorId,
  status: "active", isLead: false, allowedTools: [], chatEnabled: false, ...extra });
const states = [{ id: "s1", name: "To do", category: "ready", sortKey: "a1", auto: true, agentIds: ["be"] }];
const board = [agent("lead", "Chief", "lead", { chatEnabled: true, isLead: true }), agent("be", "Backend Agent", "backend")];
const coordinators = [agent("cht", "HT Coordinator", "coordinator", { coordinatorOf: "p-ht" }),
  agent("cga", "GA Coordinator", "coordinator", { coordinatorOf: "p-ga", status: "paused" })];
const team = (members: object[]) => ({ id: "my", name: "My team", labels: [], branches: [], members, states }) as unknown as Team;
const teams: TeamSummary[] = [{ id: "my", name: "My team" }];
const projects = [{ id: "p-ht", key: "HT", name: "Hersir trimmed" }, { id: "p-ga", key: "GA", name: "Gizai" }];

beforeEach(() => {
  vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });
  page.data = { team: team([...board, ...coordinators]), teams, projects };
  page.live = [];
});

/** The HTML between the heading `h3` and the next section's heading. */
const section = (html: string, h3: string) => {
  const at = html.indexOf(`<h3>${h3}</h3>`);
  expect(at, h3).toBeGreaterThanOrEqual(0);
  const next = html.indexOf("<h3>", at + 1);
  return html.slice(at, next < 0 ? undefined : next);
};

describe("the Team page's Coordinators", () => {
  it("lists each Coordinator under Coordinators, with the key of its project", () => {
    const html = renderToStaticMarkup(<TeamPage />);
    const list = section(html, "Coordinators");
    expect(list).toContain('data-agent="HT Coordinator"');
    expect(list).toContain("Coordinates HT");
    expect(list).toContain('data-agent="GA Coordinator"');
    expect(list).toContain("Coordinates GA · Paused");
    // a link to its agent page
    expect(list).toContain('href="#/agent/cht"');
    // the board's agents aren't listed there
    expect(list).not.toContain("Backend Agent");
    expect(list).not.toContain('data-agent="Chief"');
  });

  it("comes after the board's agents and before the Workflow, and keeps the Coordinators off the organisation chart", () => {
    const html = renderToStaticMarkup(<TeamPage />);
    const heading = html.indexOf("<h3>Coordinators</h3>");
    const chart = html.indexOf("org-panel");
    expect(chart).toBeGreaterThanOrEqual(0);
    expect(heading).toBeGreaterThan(html.indexOf("Backend Agent"));
    expect(heading).toBeGreaterThan(chart);
    expect(heading).toBeLessThan(html.indexOf("<h3>Workflow</h3>"));
    const onChart = html.slice(chart, heading);
    expect(onChart).toContain("Backend Agent");
    expect(onChart).not.toContain("HT Coordinator");
    expect(onChart).not.toContain("GA Coordinator");
    // only one heading
    expect(html.split("<h3>Coordinators</h3>").length - 1).toBe(1);
  });

  it("shows no Coordinators heading for a team without them", () => {
    page.data.team = team(board);
    const html = renderToStaticMarkup(<TeamPage />);
    expect(html).not.toContain("Coordinators");
    expect(html).toContain("Backend Agent");
  });
});

// HT-54 QA: the organisation chart shows the Coordinators as one node right under the Chief, with the number the Coordinators
// section lists; while some work (a turn in its thread: useCoordinators' `working`, or a card run of its own), it shows Working
// and how many.
describe("the organisation chart's Coordinators node", () => {
  /** 30 projects, each with its Coordinator; the first three of them paused. */
  const keys = Array.from({ length: 30 }, (_, i) => `P${String(i + 1).padStart(2, "0")}`);
  const many = keys.map((k, i) => agent(`c-${k}`, `${k} Coordinator`, "coordinator", { coordinatorOf: `p-${k}`, ...(i < 3 ? { status: "paused" } : {}) }));
  const manyProjects = keys.map((k) => ({ id: `p-${k}`, key: k, name: `Project ${k}` }));
  const state = (k: string, s: "idle" | "working" | "waits", working = s === "working") =>
    ({ projectId: `p-${k}`, key: k, name: `${k} Coordinator`, threadId: `t-${k}`, state: s, working, handed: false });
  /** The chart's HTML: from the chart's panel to the Coordinators heading. */
  const onChart = (html: string) => {
    const from = html.indexOf("org-panel");
    expect(from).toBeGreaterThanOrEqual(0);
    const to = html.indexOf("<h3>Coordinators</h3>");
    return html.slice(from, to < 0 ? html.indexOf("<h3>Workflow</h3>") : to);
  };
  /** The node's HTML: the one button with class org-coordinators. */
  const node = (html: string) => {
    const at = html.indexOf('class="org-node org-coordinators');
    expect(at, "the Coordinators node").toBeGreaterThanOrEqual(0);
    return html.slice(html.lastIndexOf("<", at), html.indexOf("</button>", at) + "</button>".length);
  };

  beforeEach(() => {
    page.data = { team: team([...board, ...many]), teams, projects: manyProjects, coordinators: keys.map((k) => state(k, "idle")) };
  });

  it("shows one node 'Coordinators' under the Chief with the number the Coordinators section lists, and no Coordinator of its own", () => {
    const html = renderToStaticMarkup(<TeamPage />);
    const listed = section(html, "Coordinators").split("data-agent=").length - 1;
    expect(listed).toBe(30);
    const chart = onChart(html);
    expect(chart.split("org-coordinators").length - 1).toBe(1);
    expect(node(html)).toContain(`<b>Coordinators</b><span><i class="org-dot"></i>${listed} · one per project</span>`);
    expect(node(html)).toContain('title="Show the Coordinators"');
    // under the Chief, before the board's branches
    expect(chart.indexOf('data-agent="Chief"')).toBeLessThan(chart.indexOf("org-coordinators"));
    expect(chart.indexOf("org-coordinators")).toBeLessThan(chart.indexOf('data-agent="Backend Agent"'));
    // no Coordinator is a node of its own on the chart
    for (const k of keys) expect(chart, k).not.toContain(`${k} Coordinator`);
    expect(chart.split("data-agent=").length - 1).toBe(2);
    // the heading's HTML stays as it was: it gets a tab stop of -1 only when the node focuses it
    expect(html).toContain("<h3>Coordinators</h3>");
  });

  it("counts the Coordinators the section lists, also before their states are read", () => {
    page.data.coordinators = null;
    page.data.team = team([...board, ...coordinators]);
    page.data.projects = projects;
    const html = renderToStaticMarkup(<TeamPage />);
    expect(section(html, "Coordinators").split("data-agent=").length - 1).toBe(2);
    expect(node(html)).toContain("2 · one per project");
    expect(node(html)).not.toContain("Working");
  });

  it("shows Working and '30 · 2 working' while two Coordinators work", () => {
    page.data.coordinators = keys.map((k, i) => state(k, i === 4 ? "working" : i === 9 ? "waits" : "idle", i === 4 || i === 9));
    const n = node(renderToStaticMarkup(<TeamPage />));
    expect(n).toMatch(/class="org-node org-coordinators live"/);
    expect(n).toContain('<span class="badge live org-badge"><span class="pulse"></span>Working</span>');
    expect(n).toContain('<i class="org-dot live"></i>30 · 2 working');
    expect(n).not.toContain("one per project");
  });

  it("counts a Coordinator's own card run as working, once, beside its turns", () => {
    page.data.coordinators = keys.map((k, i) => state(k, i === 0 ? "working" : "idle"));
    page.live = [{ agentId: "c-P01" }, { agentId: "c-P02" }, { agentId: "be" }];
    const n = node(renderToStaticMarkup(<TeamPage />));
    expect(n).toContain("30 · 2 working");
  });

  it("shows neither Working nor how many work while none does", () => {
    // a Coordinator that waits for you without a turn running, and one of a project of another team, don't count
    page.data.coordinators = [...keys.map((k, i) => state(k, i === 2 ? "waits" : "idle", false)), state("ZZ", "working")];
    page.live = [{ agentId: "be" }];
    const html = renderToStaticMarkup(<TeamPage />);
    const n = node(html);
    expect(n).toMatch(/class="org-node org-coordinators"/);
    expect(n).not.toContain("Working");
    expect(n).not.toContain("working");
    expect(n).toContain("30 · one per project");
    // the Backend Agent's own run still shows on its own node
    expect(onChart(html).split(">Working<").length - 1).toBe(1);
  });

  it("shows no node for a team without Coordinators", () => {
    page.data.team = team(board);
    page.data.coordinators = [state("HT", "working")];
    const html = renderToStaticMarkup(<TeamPage />);
    expect(html).not.toContain("org-coordinators");
    expect(onChart(html).split('<div class="org-stem"></div>').length - 1).toBe(1);
  });
});
