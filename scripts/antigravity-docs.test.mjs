// HT-107 QA: Bring your own CLI (docs/features/cli.md) and The Chief (docs/features/chief.md) say, word for word, how Hersir
// runs Antigravity: the key a run on it keeps, its line under What each CLI gets, and that the Chief's chat runs on it. Its
// lines say what the code does: the sign-in command is `kinds::antigravity::LOGIN`, the key `kinds::antigravity::KEEPS`, its
// questions have no Always allow (its row's `always_allow`), and Settings finds `agy` as Antigravity (`KNOWN` in
// src-tauri/src/clis.rs). Read with LF line ends: a checkout on Windows can have CRLF.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8").replace(/\r\n/g, "\n");

// HT-105 QA: Muse Code's line comes after it
const KEYS = "  - Grok Build: `XAI_API_KEY`.\n  - Antigravity: `GEMINI_API_KEY`.\n  - Muse Code: none.";
const GETS = "- **Antigravity** (`agy`) runs the chat, board checks and cards. Its questions have Allow and Deny. Type `agy login` in a "
  + "terminal to sign in: it keeps the login in your system's keyring, and when it can't reach one, its row in Settings → Coding CLIs "
  + "says what `agy` said. Its own memory stays as your Antigravity settings have it: it has no switch for one run. Hersir never "
  + "writes in `~/.gemini`.\n- **Muse Code** (`muse`)";
// HT-106: any account that can run the chat, an ACP Other too
const CHIEF_CLI = "The Chief's chat runs on any account that can run the chat: Claude Code, Codex, OpenCode, Grok Build, Muse Code, Antigravity, or another CLI that speaks ACP.";
const CHIEF = "Its chat runs on any account that can run the chat: Claude Code, Codex, OpenCode, Grok Build, Muse Code, Antigravity, or another CLI that speaks ACP ([Bring your own CLI](cli.md)). So does each Coordinator's.";

describe("the docs on Antigravity (HT-107)", () => {
  const cli = read("docs/features/cli.md");
  const kind = read("crates/gizai-agents/src/kinds/antigravity.rs");

  it("cli.md: the key a run on it keeps, after Grok Build's", () => {
    expect(cli).toContain(KEYS);
    expect(kind).toContain('pub const KEEPS: &[&str] = &["GEMINI_API_KEY"];');
  });

  it("cli.md: its line under What each CLI gets, word for word, right before Muse Code's (HT-105)", () => {
    const gets = cli.slice(cli.indexOf("## What each CLI gets"));
    expect(gets).toContain(GETS);
    expect(kind).toContain('pub const LOGIN: &str = "agy login";');
    expect(kind).toMatch(/always_allow: false/);
  });

  it("the Chief's chat runs on it, in cli.md and chief.md", () => {
    expect(cli).toContain(`## The Chief's CLI\n\n${CHIEF_CLI} `);
    expect(read("docs/features/chief.md")).toContain(`\n${CHIEF}\n`);
  });

  it("Settings finds agy as Antigravity, where Gemini CLI was (after Codex)", () => {
    const clis = read("src-tauri/src/clis.rs");
    expect(clis).toContain('    ("codex", "codex", "Codex", ""),\n    ("agy", "antigravity", "Antigravity", ""),\n');
    expect(cli).not.toMatch(/Gemini CLI/);
  });
});
