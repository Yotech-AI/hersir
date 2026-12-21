// GA-393 QA: the section texts and hints that Settings' tabs take from lib/ are one line each, about 80 characters at most,
// and the longer texts other screens show stay as they were (onboarding's Restore from Hersir Cloud keeps RESTORE_TEXT).
import { describe, expect, it } from "vitest";
import { BACKUP_TEXT, CLOUD_TEXT, CLOUD_TEXT_SIGNED_IN, COMPUTERS_HINT, LAPSED_HINT, LIST_HINT, NAME_HINT, NEW_CODE_HINT, PLAN_PRICE, QUOTA_HINT,
  RECOVERY_HINT, RESTORE_TEXT, RESTORE_TEXT_SHORT, SIGN_IN_HINT, WAITING_HINT } from "../lib/cloud";
import { CD_NO_CONFIG, CD_TEXT } from "../lib/claudeDesktop";
import { CAN_NOTHING, CLIS_TEXT, KIND_LABEL, NOT_SIGNED_IN, OPENCODE_ALLOWS, OTHER_FORMS, cantLines } from "../lib/clis";
import type { CliKind } from "../types";
import { pushOverHint } from "../lib/github";
import { LOGS_HINT } from "../lib/logs";
import { AWAKE_HINT, remoteText, useHint } from "../lib/remote";
import { RUNS_MEMORY_PER_RUN_HINT, runsCpuHint, runsMemoryHint } from "../lib/settings";
import { TEAM_RULES_TEXT } from "../lib/teamRules";
import { CAP_HINT, IDLE_HINT, SCCACHE_HINT, WORKTREES_HINT } from "../lib/worktrees";
import { packageText } from "../lib/update";

const LINE = 80;

describe("Settings' texts from lib/ (GA-393)", () => {
  it("are one line of about 80 characters at most", () => {
    const texts: Record<string, string> = {
      BACKUP_TEXT, CLOUD_TEXT, CLOUD_TEXT_SIGNED_IN, COMPUTERS_HINT, LAPSED_HINT, LIST_HINT, NAME_HINT, NEW_CODE_HINT, PLAN_PRICE, QUOTA_HINT,
      RECOVERY_HINT, RESTORE_TEXT_SHORT, SIGN_IN_HINT, WAITING_HINT, CD_NO_CONFIG, CD_TEXT, LOGS_HINT, AWAKE_HINT, RUNS_MEMORY_PER_RUN_HINT,
      "pushOverHint(ssh)": pushOverHint("ssh"), "pushOverHint(https)": pushOverHint("https"),
      // a long computer name is the user's own; these are with a usual one
      "remoteText(Workstation)": remoteText("Workstation"), "useHint(Workstation)": useHint("Workstation"),
      "packageText(homebrew)": packageText("homebrew"), "packageText(nix)": packageText("nix"),
      // HT-113: Settings → Team's line
      TEAM_RULES_TEXT,
      // HT-116: Settings → Data's card worktrees and their two settings
      CAP_HINT, IDLE_HINT, WORKTREES_HINT,
      // HT-166: the line above the card worktrees when a project has Rust code and sccache is missing
      SCCACHE_HINT,
      "runsMemoryHint(128 GB, not enforced)": runsMemoryHint({ computerMemoryGb: 128, runsMemoryEnforced: false }),
      "runsCpuHint(64 cores, no_cpu)": runsCpuHint({ computerCores: 64, runsCpuCap: "no_cpu" }),
    };
    const long = Object.entries(texts).filter(([, t]) => t.length > LINE || t.includes("\n")).map(([k, t]) => `${k} (${t.length}): ${t}`);
    expect(long).toEqual([]);
  });
  // HT-32: Coding CLIs starts with the card's words, word for word. They are one line, but 88 characters: the card's own
  // sentence, so it is the one text here over 80.
  it("Coding CLIs' first line is the card's sentence, in one line (HT-32)", () => {
    expect(CLIS_TEXT).toBe("Hersir starts the CLIs you already use, with their own settings, MCP servers and logins.");
    expect(CLIS_TEXT).not.toContain("\n");
    expect(CLIS_TEXT.length).toBeLessThanOrEqual(90);
  });
  // HT-106: Settings → Coding CLIs' lines for what a CLI can't do (7.5's table), with each kind's name, and every "can't" a
  // kind that runs the chat could have; the sign-in line with each kind's own command; Other's two forms.
  it("Coding CLIs' can't lines, sign-in line and Other's forms are one line of about 80 characters each (HT-106)", () => {
    const every = { ...CAN_NOTHING, chat: true };
    const kinds = Object.keys(KIND_LABEL) as CliKind[];
    const texts: Record<string, string> = Object.fromEntries([
      ...kinds.flatMap((k) => cantLines(KIND_LABEL[k], { kind: k, can: every }).map((t, i) => [`cantLines(${k})[${i}]`, t])),
      ...["claude auth login", "codex login", "opencode auth login", "grok login", "muse", "agy login"]
        .map((cmd) => [`NOT_SIGNED_IN(${cmd})`, `${NOT_SIGNED_IN[0]} ${cmd} ${NOT_SIGNED_IN[1]}`]),
      ...OTHER_FORMS.map((f) => [`OTHER_FORMS(${f.kind})`, f.label]),
      ["OPENCODE_ALLOWS", OPENCODE_ALLOWS],
    ]);
    expect(Object.keys(texts).length).toBeGreaterThan(40);
    const long = Object.entries(texts).filter(([, t]) => t.length > LINE || t.includes("\n")).map(([k, t]) => `${k} (${t.length}): ${t}`);
    expect(long).toEqual([]);
  });
  it("leave onboarding's Restore from Hersir Cloud text as it was", () => {
    expect(RESTORE_TEXT).toBe("Your data from a backup in Hersir Cloud. It replaces what is on this computer, which Hersir saves first.");
    expect(RESTORE_TEXT_SHORT).not.toBe(RESTORE_TEXT);
  });
});
