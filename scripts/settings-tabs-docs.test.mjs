// HT-32 QA: docs/settings.md has Settings' new table of tabs. Agents and runs is split into Coding CLIs, Defaults and Runs,
// so the tabs are General, Appearance, Notifications, Coding CLIs, Defaults, Runs, GitHub and Bitbucket, and Hersir Cloud,
// as the Settings window lists them (src/lib/settingsWindow.ts). Coding CLIs starts with the card's sentence, and the docs
// that sent you to Agents and runs send you to the tab that has it now.
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
/** A `## title` section's text, up to the next heading of its level or higher; null when it isn't there. */
const section = (md, title, level = 2) => {
  const head = `${"#".repeat(level)} ${title}\n`;
  const at = md.indexOf(head);
  if (at < 0) return null;
  const rest = md.slice(at + head.length);
  const next = rest.search(new RegExp(`^#{1,${level}} `, "m"));
  return next < 0 ? rest : rest.slice(0, next);
};

const settings = read("docs/settings.md");
// HT-113: Team, with the team rules, after Runs
const TABS = ["General", "Appearance", "Notifications", "Coding CLIs", "Defaults", "Runs", "Team", "GitHub and Bitbucket", "Hersir Cloud"];
const CLIS = "Hersir starts the CLIs you already use, with their own settings, MCP servers and logins.";
/** The table under ## The tabs: each row's tab and what it holds. */
const rows = () => (section(settings, "The tabs") ?? "").split("\n").filter((l) => l.startsWith("| ") && !l.startsWith("| Tab |"))
  .map((l) => l.split(" | ").map((c) => c.replace(/^\| ?| ?\|$/g, "")));

describe("docs/settings.md → The tabs (HT-32)", () => {
  it("lists the nine tabs in the window's order, and no Agents and runs", () => {
    expect(rows().map(([tab]) => tab)).toEqual(TABS);
    // the window's own labels, word for word (lib/settingsWindow.ts)
    const items = /export const SETTINGS_ITEMS[^=]*=\s*\[([\s\S]*?)\n\];/.exec(read("src/lib/settingsWindow.ts"))?.[1] ?? "";
    expect([...items.matchAll(/\["[a-z]+", \w+, "([^"]+)"\]/g)].map((m) => m[1])).toEqual(TABS);
    expect(settings).not.toContain("Agents and runs");
  });

  it("starts Coding CLIs with the card's sentence; Defaults has the Chief, the agents and Per project; Runs the limits, Pause all agents and Screenshots", () => {
    const of = (tab) => rows().find(([t]) => t === tab)?.[1] ?? "";
    expect(of("Coding CLIs").startsWith(CLIS.replace(/\.$/, ":"))).toBe(true);
    expect(of("Defaults")).toContain("What the Chief, the Coordinators and the agents start on");
    expect(of("Defaults")).toContain("Per project");
    for (const s of ["runs at once", "Pause all agents", "Ask the Chief first", "Screenshots"]) expect([s, of("Runs").includes(s)]).toEqual([s, true]);
    // what a CLI settles has no setting here (HT-20, HT-21)
    for (const [tab, held] of rows()) {
      expect([tab, /\bpermission|\btool rules|MCP servers tab|allowed commands/i.test(held.replace(CLIS.slice(0, -1), ""))]).toEqual([tab, false]);
    }
  });

  it("names the three tabs among those another computer only reads, and the screenshot settings under Settings → Runs", () => {
    expect(settings).toContain("the Settings tabs that run programs or sign in to accounts (General, Coding CLIs, Defaults, Runs, GitHub and Bitbucket, Hersir Cloud)");
    expect(settings).toContain("### Settings → Runs → Screenshots\n");
    expect(settings).toContain("Agents are paused: resume them in Settings → Runs.");
  });

  it("links Defaults to its section in the CLI doc", () => {
    expect(settings).toContain("[Defaults](features/cli.md#defaults)");
    expect(read("docs/features/cli.md")).toMatch(/^## Defaults$/m);
  });
});

describe("the feature docs send you to the new tabs (HT-32)", () => {
  it("no doc in docs/features names Agents and runs", () => {
    const dir = join(ROOT, "docs/features");
    const named = readdirSync(dir).filter((f) => f.endsWith(".md") && readFileSync(join(dir, f), "utf8").includes("Agents and runs"));
    expect(named).toEqual([]);
  });

  it("screenshots.md and chief.md say Settings → Runs", () => {
    const shots = read("docs/features/screenshots.md");
    expect(shots).toContain("a free port from Settings → Runs → Screenshots → Preview ports");
    expect(shots).toContain("| No run has taken any yet | **Screenshot settings** opens Settings → Runs → Screenshots |");
    expect(read("docs/features/chief.md")).toContain("counts at most the run time limit (Settings → Runs).");
  });
});
