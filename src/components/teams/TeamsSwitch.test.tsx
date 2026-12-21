// HT-142 QA (criterion 5): HT-142's Teams places show only with VITE_HERSIR_TEAMS=1, as src/workspacesContract.test.ts
// checks HT-136's. Each check loads the modules again with the switch as a release build has it ("", "0", "true": off)
// and as tests, `npm run dev` and scripts/ui-test.sh have it ("1"), with a store (lib/useTeams) that has workspaces, shared
// projects and an outbox, so only the switch decides: the sidebar's workspace sections and the outbox's line, and on
// app.hersir.dev the web board's adapter, which answers (and writes) for a workspace only with the switch on.
import { afterEach, describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { createElement } from "react";

const h = vi.hoisted(() => ({ state: null as unknown }));
vi.mock("@tauri-apps/api/event", () => ({ emit: () => Promise.resolve(), listen: () => Promise.resolve(() => {}) }));
vi.mock("../../lib/share", () => ({ forgetKept: () => {} }));

const full = () => ({
  workspaces: [{ id: "ws-y", name: "Yotech", role: "member", memberId: "m-you", openHere: true }],
  shared: [{ projectId: "p-ht", workspaceId: "ws-y", mode: "copy" }],
  outbox: [{ id: "1", what: "Changed HT-12 Sign-in page", at: 0, refused: "Your role in Yotech can't do this." }],
  cloud: "ok", error: null, members: new Map(), projects: new Map(), claims: new Map(), you: null,
});

async function load(on: string) {
  vi.stubEnv("VITE_HERSIR_TEAMS", on);
  vi.resetModules();
  // the store with things in it; the rest of lib/useTeams (teamsHere) as it is, loaded again with this switch
  vi.doMock("../../lib/useTeams", async (orig) => ({ ...(await orig<object>()), useTeams: () => h.state }));
  h.state = full();
  const teams = await import("../../lib/teams");
  const store = await import("../../lib/useTeams");
  const side = await import("./SidebarTeams");
  const cloud = await import("../../web/teams/cloud");
  const projects = [{ id: "p-ht", name: "Hersir", key: "HT", color: "#f97316" }];
  const sections = renderToStaticMarkup(createElement(side.WorkspaceSections, { route: { page: "chat" } as never, projects: projects as never }));
  const outbox = renderToStaticMarkup(createElement(side.OutboxLine));
  const here = store.teamsHere();
  cloud.startCloud({ device: { deviceId: "d", token: "t", server: "https://cloud.test", box: {} as never, hosts: [] }, relayUp: () => true, relay: () => {} });
  vi.stubGlobal("fetch", () => new Promise(() => {}));
  cloud.setCloudRole("ws-y", "member", "m-you");
  cloud.setCloudScope("ws-y");
  const owns = cloud.cloudOwns("update_task");
  cloud.stopCloud();
  return { on: teams.TEAMS_ON, here, sections, outbox, owns };
}

afterEach(() => { vi.unstubAllEnvs(); vi.unstubAllGlobals(); vi.resetModules(); });

describe("HT-142's Teams places and the switch", () => {
  it("without VITE_HERSIR_TEAMS=1, as a release build: no workspace section, no outbox line, and the web board's adapter answers nothing", async () => {
    for (const off of ["", "0", "true"]) {
      const s = await load(off);
      expect(s.on, off).toBe(false);
      expect(s.here, off).toBe(false);
      expect(s.sections, off).toBe("");
      expect(s.outbox, off).toBe("");
      expect(s.owns, off).toBe(false);
    }
  });

  it("with VITE_HERSIR_TEAMS=1 they show", async () => {
    const s = await load("1");
    expect(s.on).toBe(true);
    expect(s.here).toBe(true);
    expect(s.sections).toContain("Yotech");
    expect(s.sections).toContain("Hersir");
    expect(s.outbox).toContain("1 change not sent");
    expect(s.owns).toBe(true);
  });

  it("the Sidebar draws the Teams parts only when teamsHere(), the card page and the chat only through lib/useTeams' switched hooks", async () => {
    const fs = await import(/* @vite-ignore */ ["node", "fs"].join(":"));
    const read = (p: string) => fs.readFileSync(new URL(p, import.meta.url), "utf8") as string;
    const sidebar = read("../Sidebar.tsx");
    expect(sidebar).toContain("{teamsHere() && <Suspense fallback={null}><WorkspaceSections");
    expect(sidebar).toContain("{!host && teamsHere() && <Suspense fallback={null}><OutboxLine />");
    const hooks = read("../../lib/useTeams.ts");
    // every hook the screens read returns nothing while the switch is off
    // HT-171: and a card's refused changes (the deleted card, the secret comment)
    for (const fn of ["useWorkspaceProjectIds", "useSharedOf", "useTeamTags", "useViewOnly", "useWaitingTakes", "useClaims", "useCardRefusals"]) {
      const body = hooks.slice(hooks.indexOf(`export function ${fn}`), hooks.indexOf("\n}\n", hooks.indexOf(`export function ${fn}`)));
      expect(body, fn).toMatch(/teamsHere\(\)/);
    }
    // HT-171: Teams' notices (removed, a viewer now) above the page only when teamsHere(); the store, which raises them,
    // starts only then too
    const app = read("../../App.tsx");
    expect(app).toContain("return teamsHere() && t.notices.length > 0 ? <Suspense fallback={null}><TeamsNotices /></Suspense> : null;");
    expect(app).toContain("<TeamsNoticesSlot />");
    expect(hooks).toContain("if (started || !teamsHere()) return;");
    // the card page's TC02 and a teammate's run come from those hooks and SharedRun, which shows only for a shared card
    const page = read("../../pages/TaskPage.tsx");
    expect(page).toContain("const refusals = useCardRefusals(of ? task?.id ?? id : null);");
    expect(page).toContain("{team && of && !archived ? <SharedRun");
  });
});
