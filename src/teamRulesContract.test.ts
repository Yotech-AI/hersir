// HT-113 QA: the team rules' contract, read on both sides as text (Vite's ?raw), so a change on one side without the other
// fails here:
// - `teamRules(): Promise<TeamRules[]>` calls the Tauri command `team_rules`, a read on ALLOWED (not HOST_ONLY), which calls
//   team_rules::list;
// - `setTeamRules(teamId, text): Promise<TeamRules>` calls `set_team_rules`, on HOST_ONLY (not ALLOWED), which saves as you
//   with team_rules::set (refused over 3,000 characters);
// - both registered with Tauri, in src/api.ts and src/types.ts; the Settings tab Team is host-only too;
// - the Chief's tool set_team_rules is in the catalog and the Chief's tools, refused to a Coordinator and in a board check;
// - the limit and the refusal read the same in the UI (src/lib/teamRules.ts) as in core (team_rules.rs).
import { describe, expect, it, vi } from "vitest";
import libRs from "../src-tauri/src/lib.rs?raw";
import commandsRs from "../src-tauri/src/commands.rs?raw";
import dispatchRs from "../src-tauri/src/remote/dispatch.rs?raw";
import toolsRs from "../src-tauri/src/tools/mod.rs?raw";
import coordinatedRs from "../src-tauri/src/tools/coordinated.rs?raw";
import teamRulesRs from "../crates/gizai-core/src/team_rules.rs?raw";
import settingsPage from "./pages/SettingsPage.tsx?raw";
import apiTs from "./api.ts?raw";
import typesTs from "./types.ts?raw";

const invoked: [string, unknown][] = [];
const RULES = [{ teamId: "t1", teamName: "My team", text: "1. One.", chars: 7, max: 3000 }];
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) => { invoked.push([cmd, args]); return Promise.resolve(cmd === "team_rules" ? RULES : RULES[0]); },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));

const api = await import("./api");
const lib = await import("./lib/teamRules");

const allowed = dispatchRs.slice(dispatchRs.indexOf("remote_commands! {"), dispatchRs.indexOf("pub const HOST_ONLY"));
const hostOnly = /pub const HOST_ONLY: &\[&str\] = &\[([\s\S]*?)\];/.exec(dispatchRs)?.[1] ?? "";
const handler = /generate_handler!\[([\s\S]*?)\]\)/.exec(libRs)?.[1] ?? "";
const command = (name: string) => {
  const at = commandsRs.indexOf(`pub async fn ${name}`);
  expect(at, name).toBeGreaterThan(-1);
  return commandsRs.slice(at, commandsRs.indexOf("\n}", at));
};

describe("team rules' commands", () => {
  it("teamRules is in src/api.ts and calls team_rules with nothing", async () => {
    expect(apiTs).toContain('export const teamRules = () => invoke<T.TeamRules[]>("team_rules");');
    invoked.length = 0;
    expect(await api.teamRules()).toEqual(RULES);
    expect(invoked).toEqual([["team_rules", undefined]]);
  });

  it("setTeamRules is in src/api.ts and calls set_team_rules with the team and the text", async () => {
    expect(apiTs).toContain('export const setTeamRules = (teamId: string, text: string) => invoke<T.TeamRules>("set_team_rules", { teamId, text });');
    invoked.length = 0;
    await api.setTeamRules("t1", "1. One.");
    expect(invoked).toEqual([["set_team_rules", { teamId: "t1", text: "1. One." }]]);
  });

  it("its type is in src/types.ts as core's TeamRules gives it", () => {
    expect(typesTs).toContain("export type TeamRules = { teamId: string; teamName: string; text: string; chars: number; max: number };");
    for (const f of ["pub team_id: String", "pub team_name: String", "pub text: String", "pub chars: usize", "pub max: usize"]) {
      expect(teamRulesRs).toContain(f);
    }
    expect(teamRulesRs).toContain('#[serde(rename_all = "camelCase")]\npub struct TeamRules');
  });

  it("team_rules is a read on ALLOWED, not on HOST_ONLY, registered with Tauri, and lists every team's", () => {
    expect(allowed).toContain("read team_rules = commands::team_rules [st] ();");
    expect(hostOnly.length).toBeGreaterThan(100);
    expect(hostOnly).not.toMatch(/"team_rules"/);
    expect(handler).toMatch(/commands::team_rules,/);
    expect(command("team_rules")).toContain("gizai_core::team_rules::list(&st.db)");
  });

  it("set_team_rules is on HOST_ONLY, not on ALLOWED, registered with Tauri, and saves as you", () => {
    expect(hostOnly).toContain('"set_team_rules"');
    expect(allowed).not.toMatch(/\bset_team_rules\b/);
    expect(handler).toMatch(/commands::set_team_rules\b/);
    expect(command("set_team_rules")).toContain("gizai_core::team_rules::set(&st.db, &st.you_id, &team_id, &text)");
  });

  it("Settings → Team is changed only on the host itself", () => {
    expect(settingsPage).toMatch(/const HOST_ONLY_TABS: readonly SettingsTab\[\] = \[[^\]]*"team"[^\]]*\];/);
    expect(settingsPage).toContain("<TeamRulesSettings say={say} />");
  });
});

describe("the Chief's tool set_team_rules", () => {
  it("is in the catalog, among the Chief's tools and the Chief's own, never in a board check, and waits after an outside tool", () => {
    expect(toolsRs).toContain('pub const SET_TEAM_RULES: &str = "set_team_rules";');
    expect(toolsRs).toMatch(/tool\(SET_TEAM_RULES, "Changes a team's rules/);
    const list = (name: string) => new RegExp(`(?:pub )?const ${name}: \\[&str; \\d+\\] = \\[([\\s\\S]*?)\\];`).exec(toolsRs)?.[1] ?? "";
    expect(list("CHIEF_TOOLS")).toContain("SET_TEAM_RULES");
    expect(list("NOT_IN_A_CHECK")).toContain("SET_TEAM_RULES");
    expect(list("NOT_AFTER_OUTSIDE")).toContain("SET_TEAM_RULES");
    expect(coordinatedRs).toMatch(/pub\(crate\) const CHIEFS: \[&str; \d+\] = \[[\s\S]*?super::SET_TEAM_RULES\]/);
    expect(toolsRs).toContain("A board check never changes the team rules: ask the user in the chat (ask_you) instead.");
  });
});

describe("the limit, the same on both sides", () => {
  it("is 3,000 characters, counted after trimming, CRLF as LF", () => {
    expect(teamRulesRs).toContain("pub const MAX_CHARS: usize = 3_000;");
    expect(lib.TEAM_RULES_MAX).toBe(3000);
    expect(lib.tidyRules("\r\n 1. One.\r\n2. Two. \r\n")).toBe("1. One.\n2. Two.");
    expect(lib.rulesChars("\n\n" + "é".repeat(3000) + "\n  ")).toBe(3000);
    expect(lib.rulesTooLong("é".repeat(3000))).toBeNull();
    expect(lib.rulesCount("x".repeat(1234))).toBe("1,234 of 3,000 characters");
    expect(lib.rulesCount("")).toBe("0 of 3,000 characters");
  });

  it("is refused with the backend's own words", () => {
    expect(lib.rulesTooLong("x".repeat(3214))).toBe("Team rules are at most 3,000 characters, and this text has 3,214: make it shorter.");
    expect(lib.rulesTooLong("x".repeat(12345))).toBe("Team rules are at most 3,000 characters, and this text has 12,345: make it shorter.");
    expect(teamRulesRs).toContain('format!("Team rules are at most {} characters, and this text has {}: make it shorter."');
  });
});
