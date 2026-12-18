// HT-136 QA: Hersir Cloud Teams' commands (research 5.3, word for word on the card). src/types.ts holds the types word for
// word; src/api.ts sends each command by its name with the argument names Tauri passes on (workspaceId, projectId, id) and
// listens to `workspaces-changed` and `outbox-changed`; each command is registered with Tauri and is on ALLOWED or
// HOST_ONLY in src-tauri/src/remote/dispatch.rs as the card marks it. And the Teams switch: src/lib/teams.ts word for word;
// without VITE_HERSIR_TEAMS=1 (a release build) Share with a workspace and Settings → Hersir Cloud → Workspaces show
// nothing, with it they show.
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";
import typesTs from "./types.ts?raw";
import teamsTs from "./lib/teams.ts?raw";
import libRs from "../src-tauri/src/lib.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import workspacesRs from "../src-tauri/src/workspaces.rs?raw";
import cloudCopyRs from "../crates/gizai-core/src/cloud_copy.rs?raw";
import viteConfig from "../vite.config.ts?raw";
import appReady from "../scripts/app-ready.sh?raw";
import tauriConf from "../src-tauri/tauri.conf.json?raw";

const invoked: [string, unknown][] = [];
const listened: string[] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve([]); } }));
vi.mock("@tauri-apps/api/event", () => ({ listen: (name: string) => { listened.push(name); return Promise.resolve(() => {}); } }));

const api = await import("./api");

// The card's contract, as it is written there
const CONTRACT = `
type WorkspaceRole = "owner" | "admin" | "member" | "viewer";
type Workspace = { id: string; name: string; role: WorkspaceRole; memberId: string; openHere: boolean };
type SharedProject = { projectId: string; workspaceId: string; mode: "host" | "copy" };
type OutboxItem = { id: string; what: string; at: number; refused: string | null };`;

// HT-139's contract, as it is written there (\`Member\`; src/types.ts names it WorkspaceMember, beside a team's Member)
const MEMBER_CONTRACT = `type Member = { memberId: string; actorId: string; name: string; role: WorkspaceRole; isYou: boolean };`;

/** A type as words, without comments, `export` and the spacing. */
const squash = (s: string) => s.replace(/\/\/.*$/gm, "").replace(/^export /gm, "").replace(/\s+/g, " ").replace(/\s*([{};:|,()])\s*/g, "$1").trim();
const typeText = (src: string, name: string) => {
  const at = src.search(new RegExp(`^(export )?type ${name} =`, "m"));
  if (at < 0) throw new Error(`no type ${name}`);
  let depth = 0;
  for (let i = at; i < src.length; i++) {
    const c = src[i];
    if (c === "{") depth++;
    else if (c === "}") depth--;
    else if (c === ";" && depth === 0) return squash(src.slice(at, i + 1));
  }
  throw new Error(`type ${name} doesn't end`);
};

const allowed = dispatchRs.slice(dispatchRs.indexOf("remote_commands! {"), dispatchRs.indexOf("pub const HOST_ONLY"));
const hostOnly = /pub const HOST_ONLY: &\[&str\] = &\[([\s\S]*?)\];/.exec(dispatchRs)?.[1] ?? "";

describe("the types (src/types.ts) are the card's contract, word for word", () => {
  for (const name of ["WorkspaceRole", "Workspace", "SharedProject", "OutboxItem"])
    it(name, () => { expect(typeText(typesTs, name)).toBe(typeText(CONTRACT, name)); });

  it("HT-139: WorkspaceMember is the card's Member, word for word", () => {
    expect(typeText(typesTs, "WorkspaceMember").replace("type WorkspaceMember =", "type Member =")).toBe(typeText(MEMBER_CONTRACT, "Member"));
  });

  it("HT-139: the Rust Member sends the same fields, camelCased", () => {
    expect(cloudCopyRs).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\s*pub struct Member \{\s*pub member_id: String,\s*pub actor_id: String,\s*pub name: String,\s*pub role: String,\s*pub is_you: bool,\s*\}/);
    expect(workspacesRs).toMatch(/pub async fn members\(st: tauri::State<'_, AppState>, workspace_id: String\) -> R<Vec<Member>>/);
    expect(workspacesRs).toMatch(/pub async fn open_shared_project\(st: tauri::State<'_, AppState>, workspace_id: String, project_id: String, folder: String,\s*columns: BTreeMap<String, Vec<String>>\) -> R<\(\)>/);
  });

  it("the Rust side sends the same fields, camelCased", () => {
    expect(workspacesRs).toMatch(/#\[serde\(rename_all = "camelCase"\)\]\s*pub struct Workspace \{[\s\S]*?pub id: String,[\s\S]*?pub name: String,[\s\S]*?pub role: String,[\s\S]*?pub member_id: String,[\s\S]*?pub open_here: bool,\s*\}/);
  });
});

describe("the commands (src/api.ts)", () => {
  // [function, call, Tauri command, its arguments, ALLOWED (read or write) or HOST_ONLY]
  const cases: [string, () => Promise<unknown>, string, unknown, "read" | "write" | "host"][] = [
    ["workspaces", () => api.workspaces(), "workspaces", undefined, "read"],
    ["workspaceOpen", () => api.workspaceOpen("ws1"), "workspace_open", { workspaceId: "ws1" }, "host"],
    ["workspaceClose", () => api.workspaceClose("ws1"), "workspace_close", { workspaceId: "ws1" }, "host"],
    ["shareProject", () => api.shareProject("p1", "ws1"), "share_project", { projectId: "p1", workspaceId: "ws1" }, "host"],
    ["unshareProject", () => api.unshareProject("p1"), "unshare_project", { projectId: "p1" }, "host"],
    ["sharedProjects", () => api.sharedProjects(), "shared_projects", undefined, "read"],
    ["outbox", () => api.outbox(), "outbox", undefined, "read"],
    ["outboxRetry", () => api.outboxRetry("o1"), "outbox_retry", { id: "o1" }, "write"],
    ["outboxDrop", () => api.outboxDrop("o1"), "outbox_drop", { id: "o1" }, "write"],
    // HT-139
    ["openSharedProject", () => api.openSharedProject("ws1", "p1", "/home/me/kade", { s1: ["a1", "a2"] }), "open_shared_project",
      { workspaceId: "ws1", projectId: "p1", folder: "/home/me/kade", columns: { s1: ["a1", "a2"] } }, "host"],
    ["members", () => api.members("ws1"), "members", { workspaceId: "ws1" }, "read"],
  ];
  for (const [fn, call, cmd, args, where] of cases) {
    it(`${fn} sends ${cmd}${args ? ` with ${Object.keys(args).join(", ")}` : ""}, registered with Tauri, ${where === "host" ? "on HOST_ONLY" : `a ${where} on ALLOWED`}`, async () => {
      invoked.length = 0;
      await call();
      expect(invoked).toEqual([[cmd, args]]);
      expect(libRs).toContain(`workspaces::${cmd}`);
      const onAllowed = new RegExp(`\\b(read|write) ${cmd} = workspaces::${cmd} \\[st\\]`).exec(allowed);
      if (where === "host") {
        expect(hostOnly).toContain(`"${cmd}"`);
        expect(onAllowed).toBeNull();
      } else {
        expect(onAllowed?.[1]).toBe(where);
        expect(hostOnly).not.toContain(`"${cmd}"`);
      }
    });
  }

  it("onWorkspacesChanged and onOutboxChanged listen to workspaces-changed and outbox-changed", async () => {
    listened.length = 0;
    await api.onWorkspacesChanged(() => {});
    await api.onOutboxChanged(() => {});
    expect(listened).toEqual(["workspaces-changed", "outbox-changed"]);
  });
});

describe("the Teams switch", () => {
  afterEach(() => { vi.unstubAllEnvs(); vi.resetModules(); });

  it("src/lib/teams.ts exports TEAMS_ON word for word", () => {
    expect(teamsTs).toContain('export const TEAMS_ON: boolean = import.meta.env?.VITE_HERSIR_TEAMS === "1";');
  });

  async function screens(on: string) {
    vi.stubEnv("VITE_HERSIR_TEAMS", on);
    vi.resetModules();
    const teams = await import("./lib/teams");
    const { ShareProjectButton } = await import("./components/ShareProject");
    const { WorkspacesSettings } = await import("./components/WorkspacesSettings");
    return {
      on: teams.TEAMS_ON,
      share: renderToStaticMarkup(createElement(ShareProjectButton, { projectId: "p1", projectKey: "KADE" })),
      settings: renderToStaticMarkup(createElement(WorkspacesSettings, { shown: false })),
    };
  }

  it("without VITE_HERSIR_TEAMS=1, as a release build, no Teams screen shows", async () => {
    for (const off of ["", "0", "true"]) {
      const s = await screens(off);
      expect(s.on).toBe(false);
      expect(s.share).toBe("");
      expect(s.settings).toBe("");
    }
  });

  it("with VITE_HERSIR_TEAMS=1 they show", async () => {
    const s = await screens("1");
    expect(s.on).toBe(true);
    expect(s.share).toContain("Share with a workspace");
    expect(s.settings).toContain("Workspaces");
  });

  it("only npm run dev and the UI tests' build set it; the release build (tauri.conf's npm run build) doesn't", () => {
    expect(viteConfig).toContain('if (command === "serve" && mode === "development") process.env.VITE_HERSIR_TEAMS ??= "1";');
    expect(viteConfig.match(/VITE_HERSIR_TEAMS/g)?.length).toBe(2);
    expect(appReady).toContain("VITE_HERSIR_TEAMS=1 npm run tauri build -- --no-bundle");
    expect(tauriConf).toContain('"beforeBuildCommand": "npm run build"');
    expect(tauriConf).not.toContain("VITE_HERSIR_TEAMS");
  });
});
