// HT-44 QA: the Team page lists each project's Coordinator under the heading "Coordinators", after the board's agents (the
// organisation chart), with the key of the project it coordinates. A Coordinator works on no column, so it isn't on the chart.
// A team without Coordinators shows no such heading. Rendered to HTML on the server, as TeamPick.test.tsx does: each api call
// names itself, so the replaced useData hands back its fixture.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { Team, TeamSummary } from "../types";

const page = vi.hoisted(() => ({ data: {} as Record<string, unknown> }));
vi.mock("react", async (orig) => {
  const R = await orig<typeof import("react")>();
  const useSyncExternalStore = ((_subscribe: unknown, snapshot: () => unknown) => snapshot()) as typeof R.useSyncExternalStore;
  return { ...R, default: { ...R, useSyncExternalStore }, useSyncExternalStore };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("../api", async (orig) => {
  const as = (key: string) => { const p = { key, catch: () => p }; return p; };
  return { ...(await orig<object>()), listProjects: () => as("projects"), listTeams: () => as("teams"), getTeam: () => as("team") };
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => { key?: string }) => ({ data: page.data[fetch()?.key ?? ""] ?? null, error: null, reload: () => {}, setData: () => {} }),
}));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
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
