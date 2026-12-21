// HT-102 QA: Bring your own CLI (docs/features/cli.md) says, word for word, that Codex runs the Chief's chat on its own app
// server: the first start's line with only Codex installed (it was "runs every agent but the Chief on it"), the Chief's and
// the Coordinators' lines under Defaults, Codex under What each CLI gets, and its own section before Read more. Its words say
// what the code does: the app server, the sign-in command, the old Codex's line, minimal as low and the three answers to a
// question. HT-108: a card's run on Codex goes through the app server too, with no -c, and asks in the chat. Read with LF
// line ends: a checkout on Windows can have CRLF. HT-123: the chat's pills became one trigger with a
// panel, which lists Codex's models and greys out an old Codex.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8").replace(/\r\n/g, "\n");

const FIRST_START = "With only Codex installed, Hersir adds it under Settings → Coding CLIs and runs every agent on it, the Chief too ([Codex](#codex)).";
// HT-106: any account that can run the chat
const CHIEF_LINE = "- **The Chief:** answers you and hands out the work. Its line is on any account that can run the chat.";
// HT-108: what its sandbox doesn't allow asks in the chat (it was "its sandbox blocks what it doesn't allow")
const GETS = "- **Codex** runs the chat, board checks and cards ([Codex](#codex)). It has its own web search, and what its sandbox doesn't allow asks you in the chat.";
const SECTION = `## Codex

The Chief and the Coordinators can answer on Codex, and agents can run cards on it. Hersir starts it as \`codex app-server\` for each answer, a board check, the heartbeat and a card's run, with no \`-c\` of its own. What it sets for a card's run is in [Tools per agent](tools.md).

- **It asks in the chat.** What Codex's sandbox or rules don't allow comes to the chat as a question with Allow, Always allow and Deny. Always allow counts for the rest of that session. A board check nobody watches gets Deny at once. Hersir's own tools never ask.
- **A card's run** asks under Waiting for you and waits for your answer: Deny lets it go on without. A stopped run continues its thread when it runs again.
- **A message during an answer** goes into it, as with Claude Code.
- **Model and effort:** the panel under the chat's text box lists Codex's own models, and each model's own efforts. An agent with the effort minimal saved runs on low, and its run's log says so.
- **Limits:** a chat answer or a card's run on Codex reports your plan's two windows itself, so Usage → Subscription shows them as it goes.
- **Signing in:** Settings → Coding CLIs says when you aren't signed in: type \`codex login\` in a terminal. An answer that fails for it says the same.
- **An old Codex** whose app server can't run the chat says so in its row, and is greyed out in the chat's panel until you update it.
- Hersir's MCP server goes in for that answer only, never in Codex's own settings.
`;

describe("Bring your own CLI says how the Chief runs on Codex (HT-102)", () => {
  const cli = read("docs/features/cli.md");
  const kind = read("crates/gizai-agents/src/kinds/codex.rs");
  const wire = read("crates/gizai-agents/src/wires/codex.rs");

  it("the first start with only Codex puts the Chief on it too, word for word, and the old line is gone", () => {
    expect(cli).toContain(`\n${FIRST_START}\n`);
    expect(cli).not.toContain("runs every agent but the Chief on it");
  });

  it("Defaults: the Chief's and the Coordinators' lines are on a CLI that runs the chat, not only Claude Code", () => {
    expect(cli).toContain(`\n${CHIEF_LINE}\n`);
    expect(cli).toContain("runs its board. On any account that can run the chat too.");
    expect(cli).not.toContain("Its line is a Claude Code account.");
    expect(cli).not.toContain("A Claude Code account too.");
  });

  it("What each CLI gets says Codex runs the chat", () => {
    const gets = cli.slice(cli.indexOf("## What each CLI gets"));
    expect(gets.slice(0, gets.indexOf("\n## ", 5))).toContain(`\n${GETS}\n`);
  });

  it("has the Codex section word for word, once, right before Read more, and each link reaches a section", () => {
    expect(cli).toContain(`\n${SECTION}\n## Read more\n`);
    expect(cli.split("\n## Codex\n").length).toBe(2);
    expect(read("docs/features/tools.md").length).toBeGreaterThan(0);
  });

  it("says what the code does: the app server, codex login, minimal as low, the three answers and an old Codex", () => {
    expect(kind).toContain('pub const APP_SERVER: &str = "app-server";');
    expect(kind).toContain('pub const LOGIN: &str = "codex login";');
    expect(kind).toContain('login_check: Some(&["login", "status"])');
    expect(kind).toMatch(/eq_ignore_ascii_case\("minimal"\) \{ "low" \}/);
    expect(kind).toContain("too old for the chat: update Codex");
    expect(wire).toContain('Pick::Allow => "accept", Pick::Always => "acceptForSession", Pick::Deny => "decline"');
    expect(wire).toContain('json!("on-request")');
  });

  it("a card's run is the app server too, with no -c and no codex exec (HT-108)", () => {
    expect(cli).not.toContain("codex exec");
    expect(kind).toContain("pub fn task(cli: &CliSpec, _run: &TaskRun) -> Exec {\n    app_server(cli, None)\n}");
    expect(kind).not.toContain('"-c"');
    expect(kind).not.toContain('"exec"');
    expect(wire).toContain('p.insert("approvalPolicy".into(), json!("on-request"));');
    expect(wire).toContain('p.insert("sandbox".into(), json!("workspace-write"));');
  });
});
