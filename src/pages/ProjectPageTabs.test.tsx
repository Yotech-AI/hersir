// GA-331: a project's page has Island tabs in its island's header, Overview (the page as it was) and Time tracking.
// HT-80: before them a first tab, Coordinator, the project's Coordinator's conversation: the side panel's own
// CoordinatorChatBody (components/chat/CoordinatorChat.tsx), not a copy. #/project/<id> is the first tab, Overview is
// #/project/<id>/overview and Time tracking #/project/<id>/time; a tab's click goes to its address, so Back and Forward go
// between them. A project useCoordinators() doesn't list (done or archived), and the web app, have Overview and Time tracking
// only, and #/project/<id> is Overview; until the Coordinators are known, #/project/<id> shows the tabs' row and nothing
// under it, not a flash of Overview.
// Rendered to HTML on the server: useData hands over the project at once; the Time tracking tab and the Coordinator's
// conversation are stand-ins here (ProjectTime.test.tsx and chat/CoordinatorsOnScreen.test.tsx test them); the list of
// Coordinators and the web app's mark are set by each test. The CSS is read from disk (Vitest hands .css back empty).
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { CoordinatorState, Project } from "../types";

const state = vi.hoisted(() => ({
  went: [] as unknown[], tabs: null as null | Record<string, unknown>, PROJECT: Symbol("project"),
  coordinators: null as CoordinatorState[] | null, web: false, asked: [] as (boolean | undefined)[], bodies: [] as Record<string, unknown>[],
}));
vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()),
  getProject: () => state.PROJECT, listDocs: () => [], listTeams: () => [] }));
vi.mock("../lib/useData", () => ({
  useData: (load: () => unknown) => {
    const got = load();
    return { data: got === state.PROJECT ? project : got, error: null, reload: () => {}, setData: () => {} };
  },
}));
vi.mock("../lib/coordinators", async (orig) => ({ ...(await orig<typeof import("../lib/coordinators")>()),
  useCoordinators: (on?: boolean) => { state.asked.push(on); return state.coordinators; } }));
vi.mock("../lib/webApp", async (orig) => ({ ...(await orig<typeof import("../lib/webApp")>()), isWebApp: () => state.web }));
vi.mock("../components/chat/CoordinatorChat", async (orig) => ({ ...(await orig<typeof import("../components/chat/CoordinatorChat")>()),
  CoordinatorChatBody: (p: { projectKey: string }) => {
    state.bodies.push(p);
    return <div className="coord-body-stand-in">Conversation of {p.projectKey}</div>;
  } }));
vi.mock("../lib/drawers", () => ({ useDrawer: () => () => {} }));
vi.mock("../router", async (orig) => ({ ...(await orig<typeof import("../router")>()), go: (r: unknown) => { state.went.push(r); } }));
vi.mock("../components/FileDrop", () => ({ FileDrop: () => <div className="file-drop-stand-in" /> }));
vi.mock("../components/ProjectTime", () => ({ ProjectTime: ({ projectId }: { projectId: string }) => <div className="time-tab">Time of {projectId}</div> }));
vi.mock("../components/Tabs", async (orig) => {
  const m = await orig<typeof import("../components/Tabs")>();
  return { ...m, Tabs: (p: Parameters<typeof m.Tabs>[0]) => { state.tabs = p as unknown as Record<string, unknown>; return m.Tabs(p); } };
});

const project: Project = {
  id: "p-kade", number: "P-1", key: "KADE", name: "Kade portal", status: "active", defaultBranch: "main", openTasks: 3, doneTasks: 1, updatedAt: 0,
  aiCostUsdMicros: 0, aiUnknownCostRuns: 0, worktreeCopy: [], worktreeInstall: false, goalMd: "Ship the portal.",
  screenshots: { on: true, sizes: [], bothThemes: false, fullPage: false }, previewCommand: null, previewStartSecs: 120,
};
const coordinator = (projectId: string, key: string): CoordinatorState =>
  ({ projectId, key, name: key, threadId: `t-${key}`, state: "idle", working: false, handed: false });
/** KADE's Coordinator, and another project's. */
const WITH_KADE = [coordinator("p-ht", "HT"), coordinator("p-kade", "KADE")];
/** KADE is done or archived: only the other project has one. */
const WITHOUT_KADE = [coordinator("p-ht", "HT")];

const { ProjectPage } = await import("./ProjectPage");
const { href } = await import("../router");
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const read = (path: string): string => fs.readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const text = (html: string) => html.replace(/<[^>]+>/g, "|").replace(/\|+/g, "|");
/** The island's header: its tabs (and the period's chips on Time tracking). */
const headOf = (html: string) => {
  const from = html.indexOf('<div class="island-head project-head">');
  return html.slice(from, html.indexOf('<div class="content', from));
};
const tabNames = (html: string) => [...headOf(html).matchAll(/<button class="tab" role="tab"[^>]*>[\s\S]*?<\/svg>([^<]*)<\/button>/g)].map((m) => m[1]);
const selected = (html: string) => [...headOf(html).matchAll(/<button class="tab" role="tab" aria-selected="true">[\s\S]*?<\/svg>([^<]*)<\/button>/g)].map((m) => m[1]);
const OVERVIEW_BITS = ["|Ask the Chief for a card|", "|Goal|", "|Ship the portal.|", "|Repository|", "|Budget|"];
/** Where each tab's click goes, as addresses. */
function clicks(...tabs: string[]): string[] {
  const onOpen = state.tabs!.onOpen as (t: string) => void;
  for (const t of tabs) onOpen(t);
  return state.went.map((r) => href(r as Parameters<typeof href>[0]));
}

beforeEach(() => { state.went = []; state.tabs = null; state.coordinators = WITH_KADE; state.web = false; state.asked = []; state.bodies = []; });

describe("a project's tabs (HT-80)", () => {
  it("are Coordinator, Overview and Time tracking, in that order, Island tabs in the island's header under the top bar, and no toolbar", () => {
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" />);
    const head = headOf(html);
    expect(html.indexOf('<div class="topbar">')).toBeLessThan(html.indexOf('<div class="island-head project-head">'));
    expect(head.startsWith('<div class="island-head project-head"><div class="tabs island-tabs" role="tablist" aria-label="Project">')).toBe(true);
    expect(tabNames(html)).toEqual(["Coordinator", "Overview", "Time tracking"]);
    expect(head).toMatch(/aria-selected="true"><svg[^>]*lucide-messages-square[^>]*>[\s\S]*?<\/svg>Coordinator<\/button>/);
    expect(head).toMatch(/aria-selected="false"><svg[^>]*lucide-layout-dashboard[^>]*>[\s\S]*?<\/svg>Overview<\/button>/);
    expect(head).toMatch(/aria-selected="false"><svg[^>]*lucide-timer[^>]*>[\s\S]*?<\/svg>Time tracking<\/button>/);
    expect(html).not.toContain('class="toolbar');
  });

  it("#/project/<id> opens on Coordinator: the project's Coordinator's conversation (CoordinatorChatBody with its key), and no Overview", () => {
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" />);
    expect(selected(html)).toEqual(["Coordinator"]);
    expect(state.bodies).toEqual([{ projectKey: "KADE" }]);
    // the conversation fills the page under the tabs, in the tab's own content area
    expect(html).toContain('<div class="content project-coord"><div class="coord-body-stand-in">Conversation of KADE</div></div>');
    for (const s of OVERVIEW_BITS) expect(text(html)).not.toContain(s);
    expect(html).not.toContain("time-tab");
    expect(html).not.toContain("file-drop-stand-in");
    // the same top bar: Projects / the project's name
    expect(text(html)).toContain("|Projects|/|Kade portal|");
    // the app asks the host which projects have a Coordinator
    expect(state.asked.every((on) => on !== false)).toBe(true);
  });

  it("#/project/<id>/overview is Overview: the page as it was, and no Time tracking list or conversation", () => {
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" view="overview" />);
    const t = text(html);
    expect(selected(html)).toEqual(["Overview"]);
    for (const s of ["|Kade portal|", "|Ask the Chief for a card|", "|Open tasks|", "|Edit|", "|Goal|", "|Ship the portal.|", "|Docs|", "|Files|", "|Tasks|", "|1 / 4|",
      "|Repository|", "|Budget|"]) expect(t).toContain(s);
    expect(html).toContain('class="file-drop-stand-in"');
    expect(html).not.toContain("time-tab");
    expect(html).not.toContain("project-coord");
    expect(state.bodies).toEqual([]);
    // HT-14: no New task; Ask the Chief for a card, a quiet line before Open tasks, and no Press N
    expect(t).not.toMatch(/New task|Press N/);
    // HT-136: Share with a workspace (TEAMS_ON, which tests set) before Edit
    expect(t).toContain("|Ask the Chief for a card|Open tasks|Share with a workspace|Edit|");
    expect(html).toContain('<button type="button" class="link">Ask the Chief for a card</button>');
  });

  it("on Time tracking shows the project's list instead, the same top bar and three tabs above it", () => {
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" view="time" />);
    expect(html).toContain('<div class="time-tab">Time of p-kade</div>');
    expect(tabNames(html)).toEqual(["Coordinator", "Overview", "Time tracking"]);
    expect(selected(html)).toEqual(["Time tracking"]);
    expect(text(html)).toContain("|Projects|/|Kade portal|");
    for (const s of ["|Goal|", "|Repository|", "|Budget|", "|New task|", "|Ask the Chief for a card|"]) expect(text(html)).not.toContain(s);
    expect(state.bodies).toEqual([]);
  });

  it("a tab goes to its address: #/project/<id> for Coordinator, #/project/<id>/overview for Overview, #/project/<id>/time for Time tracking", () => {
    renderToStaticMarkup(<ProjectPage id="p-kade" view="time" />);
    expect(clicks("overview", "time", "coordinator")).toEqual(["#/project/p-kade/overview", "#/project/p-kade/time", "#/project/p-kade"]);
  });

  it("a project with a Coordinator opens on it from any of its links: they all go to #/project/<id>", () => {
    // the sidebar, the Projects page and a client's page link to href({ page: "project", id }), with no view
    expect(href({ page: "project", id: "p-kade" })).toBe("#/project/p-kade");
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" />);
    expect(selected(html)).toEqual(["Coordinator"]);
  });
});

describe("a project without a Coordinator, and the web app (HT-80)", () => {
  it("a done or archived project (not in useCoordinators()) has Overview and Time tracking only, and #/project/<id> is Overview", () => {
    state.coordinators = WITHOUT_KADE;
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" />);
    expect(tabNames(html)).toEqual(["Overview", "Time tracking"]);
    expect(selected(html)).toEqual(["Overview"]);
    for (const s of OVERVIEW_BITS) expect(text(html)).toContain(s);
    expect(html).not.toContain("project-coord");
    expect(state.bodies).toEqual([]);
    // Overview's click goes to its own address, Time tracking's to its
    expect(clicks("overview", "time")).toEqual(["#/project/p-kade/overview", "#/project/p-kade/time"]);
  });

  it("with no Coordinators at all, the same", () => {
    state.coordinators = [];
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" />);
    expect(tabNames(html)).toEqual(["Overview", "Time tracking"]);
    expect(selected(html)).toEqual(["Overview"]);
    expect(state.bodies).toEqual([]);
  });

  it("its #/project/<id>/overview and #/project/<id>/time open their tab, with the two tabs", () => {
    state.coordinators = WITHOUT_KADE;
    for (const [view, tab] of [["overview", "Overview"], ["time", "Time tracking"]] as const) {
      const html = renderToStaticMarkup(<ProjectPage id="p-kade" view={view} />);
      expect(tabNames(html)).toEqual(["Overview", "Time tracking"]);
      expect(selected(html)).toEqual([tab]);
    }
  });

  it("the web app keeps its project page: Overview and Time tracking only, #/project/<id> is Overview, and it doesn't ask for Coordinators", () => {
    state.web = true;
    // even where the host would list one, and before any answer
    for (const list of [WITH_KADE, null]) {
      state.coordinators = list;
      state.asked = [];
      const html = renderToStaticMarkup(<ProjectPage id="p-kade" />);
      expect(tabNames(html)).toEqual(["Overview", "Time tracking"]);
      expect(selected(html)).toEqual(["Overview"]);
      for (const s of OVERVIEW_BITS) expect(text(html)).toContain(s);
      expect(state.bodies).toEqual([]);
      expect(state.asked.length).toBeGreaterThan(0);
      expect(state.asked.every((on) => on === false)).toBe(true);
    }
  });
});

describe("until the Coordinators are known (HT-80)", () => {
  it("#/project/<id> shows the tabs' row with none selected and nothing under it: no flash of Overview", () => {
    state.coordinators = null;
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" />);
    expect(html).toContain('<div class="tabs island-tabs" role="tablist" aria-label="Project">');
    expect(selected(html)).toEqual([]);
    expect(html).toContain('<div class="content"></div>');
    for (const s of OVERVIEW_BITS) expect(text(html)).not.toContain(s);
    expect(html).not.toContain("file-drop-stand-in");
    expect(state.bodies).toEqual([]);
  });

  it("an address with a tab opens that tab at once", () => {
    state.coordinators = null;
    const over = renderToStaticMarkup(<ProjectPage id="p-kade" view="overview" />);
    expect(selected(over)).toEqual(["Overview"]);
    for (const s of OVERVIEW_BITS) expect(text(over)).toContain(s);
    const time = renderToStaticMarkup(<ProjectPage id="p-kade" view="time" />);
    expect(selected(time)).toEqual(["Time tracking"]);
    expect(time).toContain('<div class="time-tab">Time of p-kade</div>');
  });
});

// The Coordinator tab's look (app.css with the side panel's terminal.css): the conversation fills the page under the tabs
// down to the window's foot; the page doesn't scroll there, the conversation's own list does, and its text box stays at the
// foot; its messages and text box centred and at most 760 wide, as the Chief chat's column.
describe("the Coordinator tab's CSS (HT-80)", () => {
  /** The declarations of every rule for exactly `selector`, merged in order. */
  function decl(css: string, selector: string): Record<string, string> {
    const flat = css.replace(/\/\*[\s\S]*?\*\//g, "");
    const out: Record<string, string> = {};
    for (const m of flat.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
      if (!(m[1] ?? "").split(",").map((s) => s.trim().replace(/\s+/g, " ")).includes(selector)) continue;
      for (const d of (m[2] ?? "").split(";")) {
        const at = d.indexOf(":");
        if (at > 0) out[d.slice(0, at).trim()] = d.slice(at + 1).trim().replace(/\s+/g, " ");
      }
    }
    return out;
  }
  const app = read("src/styles/app.css");
  const terminal = read("src/styles/terminal.css");

  it("the page's content area doesn't scroll on this tab: a column the conversation fills", () => {
    expect(decl(app, ".content")).toMatchObject({ flex: "1", "min-height": "0" });
    expect(decl(app, ".content.project-coord")).toEqual({ display: "flex", "flex-direction": "column", overflow: "hidden" });
  });

  it("only the conversation's list scrolls, and the text box stays under it at the foot", () => {
    expect(decl(terminal, ".coord-chat")).toMatchObject({ display: "flex", "flex-direction": "column", flex: "1", "min-height": "0" });
    expect(decl(terminal, ".coord-scroll")).toMatchObject({ flex: "1", "min-height": "0", "overflow-y": "auto" });
    expect(decl(terminal, ".coord-composer")).toMatchObject({ flex: "none" });
  });

  it("its messages and text box are centred and at most 760 wide, as the Chief chat's column; the side panel keeps its sizes", () => {
    const side = "max(24px, calc((100% - 760px * var(--chat-scale, 1)) / 2))";
    expect(decl(app, ".project-coord .coord-scroll").padding).toBe(`24px ${side} 0`);
    expect(decl(app, ".project-coord .coord-composer").padding).toBe(`8px ${side} 16px`);
    // the Chief chat's column: 760 (times the chat's scale) wide between its 24px sides
    expect(read("src/styles/components.css")).toContain(".chat-col { max-width: calc(760px * var(--chat-scale, 1) + 48px); margin: 0 auto; padding: 24px; }");
    expect(decl(terminal, ".coord-scroll").padding).toBe("12px 16px 0");
    expect(decl(terminal, ".coord-composer").padding).toBe("8px 12px 12px");
  });
});

// GA-372 QA: Open tasks (the header's button and the Tasks section's link) goes to the project's own tasks,
// #/tasks/project/<id>, instead of #/tasks with the project kept on this computer (which then stuck to the sidebar's Tasks).
describe("Open tasks (GA-372)", () => {
  it("both links go to the project's tasks, #/tasks/project/<id>, and none to #/tasks", () => {
    const html = renderToStaticMarkup(<ProjectPage id="p-kade" view="overview" />);
    const open = [...html.matchAll(/<a [^>]*href="([^"]*)"[^>]*>(?:<svg[\s\S]*?<\/svg>)?Open tasks<\/a>/g)].map((m) => m[1]);
    expect(open).toEqual(["#/tasks/project/p-kade", "#/tasks/project/p-kade"]);
    expect(open[0]).toBe(href({ page: "tasks", project: "p-kade" }));
    expect(html).not.toContain('href="#/tasks"');
  });
});
