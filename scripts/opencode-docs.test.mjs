// HT-103 QA: Bring your own CLI (docs/features/cli.md) says, word for word, how Hersir runs OpenCode: its line under Pick a
// CLI per agent, the key a run on it keeps, and its own section after What each CLI gets. Its lines say what the code does:
// the Settings line is `kinds::opencode::SETTINGS_LINE`, the sign-in command `kinds::opencode::LOGIN`, and every command but
// `acp` has `--standalone`. Read with LF line ends: a checkout on Windows can have CRLF.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8").replace(/\r\n/g, "\n");

const PICK = "- **OpenCode**, found on this computer with Connect, which runs the chat, board checks and cards ([OpenCode](#opencode)).\n";
const KEYS = "  - OpenCode: `OPENCODE_API_KEY`. A provider's key it reads from your environment goes in its lines too.\n";
const SECTION = `## OpenCode

Hersir starts OpenCode as \`opencode acp\`, which runs the chat, board checks and cards.

- **It asks little.** OpenCode allows everything unless your OpenCode permissions say ask or deny, and it has no sandbox. A question it asks comes to the chat as Claude Code's do.
- **Your own OpenCode is left alone.** Every OpenCode command Hersir starts runs with a private server of its own (\`--standalone\`), never the background service your own OpenCode windows use.
- **Signing in:** Settings → Coding CLIs says when you aren't signed in to any provider: type \`opencode auth login\` in a terminal. Until then OpenCode answers on its own free models. An answer OpenCode refuses for a missing login says the same.
- **Hersir's instructions** for the Chief and the Coordinators reach OpenCode as an instructions file of their own, on top of yours.
- **Model:** type it as \`provider/model\`, as \`opencode models\` lists them. The effort is OpenCode's own for that model.
- OpenCode has no memory of its own across sessions, so there is nothing for Hersir to switch off.
- An OpenCode you added as an Other CLI before stays one, and runs as it did.
`;

describe("Bring your own CLI says how Hersir runs OpenCode (HT-103)", () => {
  const cli = read("docs/features/cli.md");
  const code = read("crates/gizai-agents/src/kinds/opencode.rs");

  it("has OpenCode's line under Pick a CLI per agent, after Claude Code and Codex", () => {
    expect(cli).toContain(`- **Claude Code, Codex**, or any other coding CLI, whose output Hersir reads as text.\n${PICK}`);
  });

  it("names the key a run on OpenCode keeps, as the code does", () => {
    expect(cli).toContain(`  - Codex: \`OPENAI_API_KEY\`, \`CODEX_API_KEY\` and \`CODEX_ACCESS_TOKEN\`.\n${KEYS}`);
    expect(code).toContain('pub const KEEPS: &[&str] = &["OPENCODE_API_KEY"];');
  });

  it("has the OpenCode section word for word, once, after What each CLI gets and before AGENTS.md", () => {
    expect(cli).toContain(`Which tools each CLI can use: [Tools per agent](tools.md).\n\n${SECTION}\n## AGENTS.md\n`);
    expect(cli.split("\n## OpenCode\n").length).toBe(2);
  });

  it("says what the code does: its Settings line, its sign-in command, --standalone", () => {
    const line = code.match(/pub const SETTINGS_LINE: &str = "([^"]+)";/)[1];
    expect(SECTION).toContain(line.replace(/\.$/, ""));
    expect(code).toContain('pub const LOGIN: &str = "opencode auth login";');
    expect(code).toContain('pub const LOGIN_CHECK: [&str; 5] = ["auth", "list", "--format", "json", "--standalone"];');
    expect(code).toContain('pub const VERSION: [&str; 2] = ["--version", "--standalone"];');
  });
});
