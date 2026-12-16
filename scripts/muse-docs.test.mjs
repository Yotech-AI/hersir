// HT-105 QA: Bring your own CLI (docs/features/cli.md) says, word for word, how Hersir runs Muse Code: the key a run on it
// keeps (none), its line under What each CLI gets, and that the Chief's chat runs on it (in chief.md too). Its lines say what
// the code does: what to type to sign in is `kinds::muse::LOGIN` (`muse`: its docs name no `muse login`), it keeps no key
// (`kinds::muse::KEEPS`), its questions have Always allow (its row's `always_allow`), it never writes in ~/.config/muse
// (`prompt::MUSE_SETUP`), and Settings finds `muse` as Muse Code after Grok Build (`KNOWN` in src-tauri/src/clis.rs).
// Read with LF line ends: a checkout on Windows can have CRLF.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8").replace(/\r\n/g, "\n");

const KEYS = "  - Antigravity: `GEMINI_API_KEY`.\n  - Muse Code: none. It signs in with your Meta account only, so `META_API_KEY` "
  + "stays out of its runs.\n  - Another CLI: none.";
const GETS = "- **Muse Code** (`muse`) runs the chat, board checks and cards. Its questions have Allow, Always allow and Deny. It takes "
  + "your Meta account, not an API key: type `muse` in a terminal and sign in with your browser (`/login` in it asks again). Until "
  + "you do, its row in Settings → Coding CLIs says you aren't signed in. Its own memory stays as your Muse Code settings have it: "
  + "it has no switch for one run. Hersir never writes in `~/.config/muse`. Hersir's part for it is built from Meta's docs.\n"
  // HT-106: Other's two forms
  + "- **Other CLIs** have two forms. One that reads plain text runs cards only. One that speaks ACP runs the chat, board checks and "
  + "cards, started with its arguments, like `acp`.";
// HT-106: any account that can run the chat, an ACP Other too
const CHIEF_CLI = "The Chief's chat runs on any account that can run the chat: Claude Code, Codex, OpenCode, Grok Build, Muse Code, Antigravity, or another CLI that speaks ACP.";
const CHIEF = "Its chat runs on any account that can run the chat: Claude Code, Codex, OpenCode, Grok Build, Muse Code, Antigravity, or another CLI that speaks ACP ([Bring your own CLI](cli.md)). So does each Coordinator's.";

describe("the docs on Muse Code (HT-105)", () => {
  const cli = read("docs/features/cli.md");
  const kind = read("crates/gizai-agents/src/kinds/muse.rs");

  it("cli.md: it keeps no key, after Antigravity's", () => {
    expect(cli).toContain(KEYS);
    expect(kind).toContain("pub const KEEPS: &[&str] = &[];");
  });

  it("cli.md: its line under What each CLI gets, word for word, last before Other CLIs", () => {
    const gets = cli.slice(cli.indexOf("## What each CLI gets"));
    expect(gets).toContain(GETS);
    expect(kind).toContain('pub const LOGIN: &str = "muse";');
    expect(kind).toMatch(/always_allow: true/);
    expect(read("crates/gizai-agents/src/prompt.rs")).toContain("never write in ~/.config/muse");
    // no beta or untested mark (Jefsev, 15 Dec)
    expect(GETS).not.toMatch(/beta|untested/i);
    expect(cli).not.toContain("muse login");
  });

  it("the Chief's chat runs on it, in cli.md and chief.md", () => {
    expect(cli).toContain(`## The Chief's CLI\n\n${CHIEF_CLI} `);
    expect(read("docs/features/chief.md")).toContain(`\n${CHIEF}\n`);
  });

  it("Settings finds muse as Muse Code, after Grok Build", () => {
    const clis = read("src-tauri/src/clis.rs");
    expect(clis).toContain('    ("grok", "grok", "Grok Build", ""),\n    ("muse", "muse", "Muse Code", ""),\n');
  });
});
