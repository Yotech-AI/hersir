// HT-98 QA: docs/features/cli.md → Subscription limits says what Usage → Subscription shows now: a Claude Code account its
// weekly and Fable limits (no session limit), a Codex account its two windows, and no list of the agents and chats on an
// account. Checked against the code that does it: CLAUDE_LIMITS in crates/gizai-core/src/limits.rs and LimitsBlock in
// src/pages/UsagePage.tsx. Settings → Coding CLIs' line about what runs on an account (Another account) is another page:
// it stays. HT-108: a Codex card's run reports its windows on Codex's app server, as a chat turn does: no session log is read.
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

const cli = read("docs/features/cli.md");
const limitsRs = read("crates/gizai-core/src/limits.rs");
const usagePage = read("src/pages/UsagePage.tsx");

const SUBSCRIPTION = `Usage → Subscription, the tab the page opens on, has a block per coding CLI in Settings, so two accounts of one CLI show apart.

- A Claude Code account shows its weekly and Fable limits; a Codex account its plan's two windows (usually 5 hours and a week).
- Each shows how much is used, when it resets and when the number was read, amber from 80% and red when reached.
- Any other CLI says it doesn't report your plan's limits to Hersir.

The numbers are the newest the CLI itself reported in a run or chat turn: Claude Code in its stream, Codex on its app server, and a run that hit a limit. Hersir never reads their logins or asks Anthropic or OpenAI.
`;

describe("docs/features/cli.md → Subscription limits (HT-98)", () => {
  it("says a Claude Code account shows its weekly and Fable limits and no longer lists agents or chats, word for word", () => {
    expect(section(cli, "Subscription limits")?.trim()).toBe(SUBSCRIPTION.trim());
    expect(section(cli, "Subscription limits")).not.toMatch(/session limit|its session, weekly|agents on it|chats that run there|session log|CODEX_HOME/i);
  });

  it("matches the code: Claude Code always shows the weekly and Fable limits, and a block has no agents or chats", () => {
    expect(limitsRs).toMatch(/const CLAUDE_LIMITS: \[&str; 2\] = \[SEVEN_DAY, FABLE\];/);
    // a session reading Claude Code kept doesn't follow the two either
    expect(limitsRs).toMatch(/"claude_code" => \(&CLAUDE_LIMITS, \|k\| [^\n]*k != FIVE_HOUR\)/);
    const block = /function LimitsBlock[\s\S]*?\n}\n/.exec(usagePage)?.[0] ?? "";
    expect(block).not.toBe("");
    expect(block).not.toMatch(/limits-agents|Agents on it|agents|chats/);
  });

  it("leaves Another account's line about what runs on an account as it was (Settings → Coding CLIs)", () => {
    expect(section(cli, "Another account")).toContain("- Each account shows its command and what runs on it: the Chief, and the agents on it.\n");
  });
});
