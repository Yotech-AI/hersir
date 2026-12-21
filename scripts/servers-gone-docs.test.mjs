// HT-20 QA: Hersir keeps no MCP servers. docs/agent-tools.md (and its short form in docs/features/tools.md and
// docs/settings.md) describe what is left, word for word: no MCP servers tab and no Tools section, Hersir's own `hersir`
// server as the only one in the config Hersir writes, the one-time clean-up at the first start after the update (the
// keychain keys, the settings and the note), and Hersir's own browser and screenshot runs kept without a place in the app.
// The words match the code they describe (crates/gizai-core/src/servers_gone.rs and the agents crate).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
/** A `## title` (or deeper) section's text, up to the next heading of its level or higher; null when it isn't there. */
const section = (md, title, level = 2) => {
  const head = `${"#".repeat(level)} ${title}\n`;
  const at = md.indexOf(head);
  if (at < 0) return null;
  const rest = md.slice(at + head.length);
  const next = rest.search(new RegExp(`^#{1,${level}} `, "m"));
  return next < 0 ? rest : rest.slice(0, next);
};

const agentTools = read("docs/agent-tools.md");
const tools = read("docs/features/tools.md");
const settings = read("docs/settings.md");
const gone = read("crates/gizai-core/src/servers_gone.rs");
const NOTE = "Hersir no longer keeps a list of MCP servers. It had: otus, figma. Add the ones you still want to your CLI, for example with claude mcp add.";

describe("docs/agent-tools.md: what is left of MCP servers in Hersir (HT-20)", () => {
  it("says the CLI decides: no MCP servers tab in Settings and no Tools section in the agent form", () => {
    // HT-21: and no tool rules: no permission mode and no allowed commands in the agent form either
    expect(agentTools).toContain("Hersir keeps no list of MCP servers, no tool switches and no tool rules of its own: there is no MCP servers tab in Settings, and the agent form has no Tools section, no permission mode and no allowed commands.");
    expect(section(agentTools, "MCP servers")).toContain("Add the MCP servers you want to your CLI, the way it adds them, for example with `claude mcp add`.");
  });

  it("names Hersir's own server as the only one in the config Hersir writes, and none for a card's Claude Code run", () => {
    const mcp = section(agentTools, "MCP servers");
    expect(mcp).toContain("get one MCP config from Hersir: the `hersir` server, Hersir's MCP shim with that answer's socket and key, and nothing else.");
    expect(mcp).toContain("Hersir passes such a run no MCP config of its own, so it gets no `--mcp-config` and no `--strict-mcp-config`.");
    // the code: a config holds the servers it is given and nothing else, and every chat config gets only Hersir's
    expect(read("crates/gizai-agents/src/mcp_run.rs")).toContain("pub fn config(servers: Vec<(String, Value)>) -> Value {");
    const chat = read("src-tauri/src/chat.rs");
    // HT-100: every turn's servers are `own_setup`'s one, Hersir's; the chat, the board check (`&plan.shim`, HT-47), the
    // Chief's heartbeat (HT-72) and the look at a question build their turn with it, and the kind writes the config.
    expect(chat.match(/mcp: vec!\[hersir_server\(st, shim, token\)\],/g)).toHaveLength(1);
    expect(chat.match(/mcp: /g)).toHaveLength(1);
    expect(chat.match(/own_setup\(st, [^\n]*(?:shim|&plan\.shim), &token\)/g)).toHaveLength(4);
    expect(chat).not.toContain("mcp_run::config(");
    const claude = read("crates/gizai-agents/src/kinds/claude_code.rs");
    expect(claude.match(/mcp_run::config\(/g)).toHaveLength(1);
    expect(claude).toContain("let servers = turn.mcp.iter().map(|m| (m.name.clone(), server(m))).collect();");
    expect(read("src-tauri/src/runs.rs")).toContain("let mcp_config: Option<PathBuf> = None;");
  });

  it("says what the first start after the update clears, once, and that a note comes only when there were servers", () => {
    const had = section(agentTools, "The servers Hersir had (HT-20)", 3);
    expect(had).not.toBeNull();
    // HT-127: their old items stay in the keychain, unused: deleting each would make macOS ask for the password again
    expect(had).toContain("- each server's secrets in your keychain (`mcp/<server id>/env/<name>`, `mcp/<server id>/header/<name>` and `mcp/<server id>/oauth`, under the service `hersir` and `gizai` from before 0.17.0) are no longer used. 0.30.0 deleted them; since HT-127 they stay where they are, as deleting each would make macOS ask for the keychain password again;");
    expect(had).toContain("- the settings `mcp_servers`, `mcp_tools`, `mcp_last_run`, `cli_tools_seen` and `cli_tools_asked` go from Hersir's database, in the same write as the note below;");
    expect(had).toContain(`- when there were servers, your chat with the Chief gets one note with their names, like "${NOTE}" Without servers there is no note.`);
    expect(had).toContain("no database column is dropped");
  });

  it("names the keys, the settings and the note as the code has them", () => {
    expect(gone).toContain('pub const KEYS: [&str; 5] = ["mcp_servers", "mcp_tools", "mcp_last_run", "cli_tools_seen", "cli_tools_asked"];');
    for (const key of ['format!("mcp/{id}/env/{n}")', 'format!("mcp/{id}/header/{n}")', 'format!("mcp/{id}/oauth")']) expect(gone).toContain(key);
    // the note's format string, joined across its continued line, is the doc's example with {} for the names
    const note = /format!\("(Hersir no longer keeps[^"]*)", names\.join\(", "\)\)/.exec(gone.replace(/\\\n\s*/g, ""))?.[1];
    expect(note).toBe("Hersir no longer keeps a list of MCP servers. It had: {}. Add the ones you still want to your CLI, for example with claude mcp add.");
    expect(note?.replace("{}", "otus, figma")).toBe(NOTE);
  });

  it("keeps the browser and the screenshot runs as Hersir's own tools, with no place in Settings or the agent form", () => {
    const browser = section(agentTools, "The browser and screenshots");
    expect(browser).toContain("are Hersir's own tools, like `hersir`.");
    expect(browser).toContain("its setting `mcp_browser` (its version and browser program)");
    expect(browser).toContain("`HERSIR_PREVIEW_PORT`, `HERSIR_PREVIEW_URL` and `HERSIR_PREVIEW_DIR`");
    expect(browser).toContain("None of them has a place in Settings or the agent form now.");
    // the code keeps them: the setting, the browser's name and the preview's variables
    const cliTools = read("crates/gizai-core/src/cli_tools.rs");
    expect(cliTools).toContain('const BROWSER_KEY: &str = "mcp_browser";');
    expect(cliTools).toContain('pub const BROWSER: &str = "chrome-devtools";');
    expect(gone).not.toContain('"mcp_browser"');
  });

  it("points nobody at Settings → MCP servers or the agent form's Tools as a place that is there", () => {
    for (const [name, doc] of [["docs/agent-tools.md", agentTools], ["docs/features/tools.md", tools], ["docs/settings.md", settings]]) {
      const lines = doc.split("\n").filter((l) => /Settings → MCP servers|form → Tools|Tools → (Web|Browser|Built-in)/.test(l));
      // only the lines that say what was there before HT-20
      expect(lines.every((l) => /Before HT-20/.test(l)), `${name}: ${lines.join("\n")}`).toBe(true);
    }
  });
});

describe("docs/features/tools.md and docs/settings.md say the same, in short (HT-20)", () => {
  it("tools.md: Hersir keeps no list, its only server is hersir, and the note on the servers it had", () => {
    const mcp = section(tools, "MCP servers");
    expect(mcp).toContain("Hersir keeps no list of MCP servers and no secrets for them (HT-20). Its only server is its own, `hersir`");
    expect(mcp).toContain(`your chat with the Chief gets one note with their names: "${NOTE}"`);
    expect(mcp).toContain("](../agent-tools.md#mcp-servers)");
  });

  it("settings.md: no MCP servers tab, Claude Desktop under General, and the Chief's one setting in its agent form (HT-49: no Permissions section)", () => {
    const tabs = section(settings, "The tabs");
    expect(tabs).toContain("Hersir has no MCP servers tab: the Chief and the agents use your CLI's own MCP servers, tools and logins ([Agent tools](agent-tools.md#mcp-servers)).");
    expect(tabs).toContain("the Chief's one setting for tools from outside Hersir, Ask for my OK or Auto, is in its agent form.");
    expect(tabs).not.toContain("form → Permissions");
    expect(tabs).toMatch(/^\| General \| Quit, Updates, the Editor's folders, \[Claude Desktop\]\(features\/claude-desktop\.md\), Data/m);
    expect(tabs).not.toMatch(/^\| MCP servers \|/m);
  });
});
