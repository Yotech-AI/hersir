// HT-156 QA: the sidebar shows a project's website icon in its colour dot's place, under Projects and under Docs: an <img>
// of 16 × 16 with the kept data URL, alt "", rounded (radius 4), in the same 16 px box the dot takes (8 across with 4 on each
// side), so the name beside it doesn't shift; without an icon, the coloured dot as before. HT-79's work dot at the row's
// right end stays. Rendered to HTML on the server with its data handed in, as in SidebarHost.test.tsx.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import type { CoordinatorState, Member, Project } from "../types";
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

const state = vi.hoisted(() => ({ data: {} as Record<string, unknown> }));
vi.mock("../api", async (orig) => {
  const as = (key: string) => () => { const p = { key, catch: () => p }; return p; };
  return { ...(await orig<object>()), listProjects: as("projects"), listTasks: as("tasks"), getTeam: as("team"), memoryNotes: as("notes"), listChatThreads: as("threads"),
    coordinators: as("coordinators"), memorySize: as("size") };
});
vi.mock("../lib/useData", () => ({
  useData: (fetch: () => { key: string }) => ({ data: state.data[fetch().key] ?? null, error: null, reload: () => {}, setData: () => {} }),
}));
vi.mock("../lib/team", async (orig) => ({ ...(await orig<object>()), useCurrentTeam: () => ["t1", () => {}] }));
vi.mock("../lib/useLiveRuns", () => ({ useLiveRuns: () => [] }));
vi.mock("../lib/drawers", async (orig) => ({ ...(await orig<object>()), useDrawer: () => () => {} }));
vi.mock("./chat/useChat", () => ({ useChatLive: () => [] }));
vi.mock("./UpdateNotice", () => ({ UpdateNotice: () => null }));
vi.mock("../lib/useRemote", () => ({ useRemote: () => ({ status: null, error: null, take: () => {} }) }));

const { Sidebar } = await import("./Sidebar");
vi.stubGlobal("localStorage", { getItem: () => null, setItem: () => {}, removeItem: () => {} });
// Vitest hands .css back empty: read it from disk (as in lib/sidebarClosedCss.test.ts)
const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
const componentsCss: string = fs.readFileSync(new URL("../styles/components.css", import.meta.url), "utf8");

const PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const you: Member = { actorId: "u1", name: "Jeffrey", kind: "user", roleKey: "owner", handle: "jeffrey", status: "active", isLead: false, chatEnabled: false };
const base = { status: "active", number: "1", defaultBranch: "main", openTasks: 0, doneTasks: 0, updatedAt: 1, worktreeCopy: [], worktreeInstall: false, devDocs: true };
const kade = { ...base, id: "kade", key: "KADE", name: "Kade portal", color: "#e3bd3c", websiteUrl: "https://kade.example", siteIcon: PNG } as unknown as Project;
const shop = { ...base, id: "shop", key: "SHOP", name: "Shop", color: "#3fb8a0", websiteUrl: null, siteIcon: null } as unknown as Project;
// a website read without an icon, and an icon that isn't the kept PNG data URL: both the dot
const blog = { ...base, id: "blog", key: "BLOG", name: "Blog", color: "#a98bfa", websiteUrl: "https://blog.example", siteIcon: "https://blog.example/favicon.ico" } as unknown as Project;

const html = (route: Route = { page: "tasks" } as Route) => { slot = 0; slots.length = 0; return renderToStaticMarkup(<Sidebar route={route} youId="u1" onClose={vi.fn()} />); };
/** Each project row's link under a section, by its href's page: [what comes before the name, the name]. */
function rows(s: string, page: "project" | "devdocs") {
  return [...s.matchAll(new RegExp(`<a class="nav-item[^"]*" href="#/${page}/([a-z]+)">(.*?)<span>([^<]*)</span>(.*?)</a>`, "g"))]
    .map((m) => ({ id: m[1], mark: m[2], name: m[3], after: m[4] }));
}
/** The declarations of the rule for exactly `selector`. */
const rule = (css: string, selector: string) => {
  const flat = css.replace(/\/\*[\s\S]*?\*\//g, "");
  const m = new RegExp(`(?:^|\\})\\s*${selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*\\{([^}]*)\\}`, "m").exec(flat);
  return m?.[1] ?? "";
};
const px = (decl: string, prop: string) => Number(new RegExp(`(?:^|;)\\s*${prop}:\\s*(\\d+)px`).exec(decl)?.[1] ?? NaN);

beforeEach(() => {
  state.data = { projects: [kade, shop, blog], team: { id: "t1", name: "Software", members: [you], states: [], labels: [] }, notes: [], tasks: [], threads: [],
    coordinators: [] as CoordinatorState[] };
});

describe("the sidebar's project marks (HT-156)", () => {
  for (const page of ["project", "devdocs"] as const) {
    it(`${page === "project" ? "Projects" : "Docs"}: the 16 px icon for a project with one, the coloured dot for the others`, () => {
      const r = rows(html(), page);
      expect(r.map((x) => x.name).sort()).toEqual(["Blog", "Kade portal", "Shop"]);
      const byId = Object.fromEntries(r.map((x) => [x.id, x]));
      expect(byId.kade.mark).toBe(`<img class="site-icon" src="${PNG}" alt="" width="16" height="16" draggable="false" style="width:16px;height:16px;border-radius:4px"/>`);
      expect(byId.shop.mark).toBe('<span class="dot" style="background:#3fb8a0"></span>');
      expect(byId.blog.mark, "an icon that isn't the kept data URL is never put in an <img>").toBe('<span class="dot" style="background:#a98bfa"></span>');
    });
  }

  it("a project without a colour keeps the dot's own grey", () => {
    state.data.projects = [{ ...shop, color: null }];
    expect(rows(html(), "project")[0].mark).toBe('<span class="dot" style="background:var(--text-3)"></span>');
  });

  it("the only image the sidebar's projects draw is the kept data URL: nothing loads from a site", () => {
    const s = html();
    const srcs = [...s.matchAll(/<img [^>]*src="([^"]*)"/g)].map((m) => m[1]);
    expect(srcs.filter((x) => !x.startsWith("data:"))).toEqual([]);
    expect(s).not.toContain("blog.example");
    expect(s).not.toContain("kade.example");
  });

  it("the icon takes the dot's box, 16 px across, and never shrinks, so the name doesn't shift", () => {
    const dot = rule(componentsCss, ".nav-item .dot");
    const dotBox = px(dot, "width") + 2 * Number(/margin:\s*0 (\d+)px/.exec(dot)?.[1] ?? NaN);
    expect(dotBox, "the dot: 8 across, 4 on each side").toBe(16);
    expect(dot).toMatch(/flex: none/);
    expect(rule(componentsCss, ".site-icon")).toMatch(/flex: none/);
    // the icon is 16 × 16 with no margin of its own
    const icon = rows(html(), "project").find((x) => x.id === "kade")!.mark;
    expect(icon).toContain("width:16px;height:16px");
    expect(icon).not.toContain("margin");
    expect(rule(componentsCss, ".site-icon")).not.toMatch(/margin/);
  });

  it("HT-79's work dot at the row's right end stays beside an icon", () => {
    state.data.coordinators = [{ projectId: "kade", key: "KADE", color: "#e3bd3c", name: "KADE Coordinator", threadId: "c-kade", state: "waits",
      working: false, handed: false }] as unknown as CoordinatorState[];
    const r = rows(html(), "project");
    expect(r[0].id, "the project whose Coordinator waits comes first").toBe("kade");
    expect(r[0].mark).toContain('class="site-icon"');
    expect(r[0].after).toMatch(/<span class="meta"><span class="work-dot [a-z]+" role="img"/);
  });
});
