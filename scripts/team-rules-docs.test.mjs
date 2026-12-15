// HT-113 QA: the docs say where team rules live, word for word: docs/features/chief.md → Team rules (the Coordinators'
// doc), docs/features/memory.md → Team rules, and docs/settings.md's Team row and its line on what only the host changes.
import { readFileSync } from "node:fs";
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

const CHIEF = `
Team rules are one short text per team with the working rules every Coordinator follows, such as which column new cards go to. They are at most 3,000 characters: a longer text is refused, with the reason.

- Every Coordinator of the team gets them with each turn, board check and look at an agent's question, under the heading "Team rules", after its role's instructions. The Chief gets every team's.
- A chat turn gets them in its message only when they changed since its session last had them, so the prompt cache holds.
- You edit them in Settings → Team, in one text box with its character count. The Chief changes them with \`set_team_rules\`; a Coordinator is refused, and so is a board check.
- At the first start with team rules, a team whose rules are empty gets them once: the section "## Team rules" of the first of its Coordinators' instructions that has one, word for word without its heading line; else the notes in \`Standards/\` (or \`Chief/Archive/Standards/\`), each under its title, within the limit; else nothing. Hersir changes no agent's instructions.
- A project's decisions stay in its decision records (\`record_decision\`), and what its agents need in its AGENTS.md.

`;

const MEMORY = `
Working rules every Coordinator follows are no notes: they are the team rules, one short text per team that every Coordinator and the Chief get with each turn ([Team rules](chief.md#team-rules)). You edit them in Settings → Team. At the first start with them, a team without team rules gets the notes in \`Standards/\` (or \`Chief/Archive/Standards/\`) once, when no Coordinator's instructions have a team rules section.

`;

describe("docs → Team rules (HT-113)", () => {
  it("the Coordinators' doc has its Team rules section word for word, after the Coordinators and before The chat", () => {
    const chief = read("docs/features/chief.md");
    expect(section(chief, "Team rules")).toBe(CHIEF);
    expect(chief.indexOf("## Team rules\n")).toBeLessThan(chief.indexOf("## The chat\n"));
  });

  it("Memory says working rules are team rules, not notes, and links to that section", () => {
    const memory = read("docs/features/memory.md");
    expect(section(memory, "Team rules")).toBe(MEMORY);
    expect(memory.indexOf("## Team rules\n")).toBeLessThan(memory.indexOf("## The Memory page\n"));
  });

  it("Settings has the Team row, links it to the section, and names the team rules among what only the host changes", () => {
    const settings = read("docs/settings.md");
    expect(settings).toContain("| Team | The team rules: one short text per team that every Coordinator and the Chief get, at most 3,000 characters, with its count and Save team rules |\n");
    expect(settings).toContain("[Team](features/chief.md#team-rules)");
    expect(settings).toContain("its agents' settings, the team rules (Team) and the Settings tabs that run programs or sign in to accounts");
  });

  it("the words on screen are the docs' (Save team rules, the count's limit)", () => {
    expect(read("src/components/TeamRulesSettings.tsx")).toContain('"Save team rules"');
    expect(read("src/lib/teamRules.ts")).toContain("export const TEAM_RULES_MAX = 3000;");
  });
});
