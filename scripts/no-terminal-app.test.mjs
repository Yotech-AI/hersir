// HT-2 QA: Hersir has no terminal app any more. The hersir-tui crate left the workspace and Cargo.lock, its page and its
// design note are gone and nothing links to them, and its name is only where an install of 0.23.0 or 0.24.0, the two
// versions that had it, loses it (HT-1), in the tests, and in the notes of older versions. HT-3: so are the API it used on
// Hersir's socket, its key and that key's part in Settings. HT-4: so is the Chief in a terminal, which only that app opened:
// its code, its commands, the shim's --hook and --status-line, and its part of the docs; its chats stay as earlier chats.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8").replaceAll("\r\n", "\n");
const files = spawnSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], { cwd: ROOT, encoding: "utf8", maxBuffer: 64 * 1000 * 1000 })
  .stdout.split("\0").filter((p) => p && existsSync(join(ROOT, p)));

// What takes hersir-tui off an install of 0.23.0 or 0.24.0, or brings it along from one of those releases.
const REMOVES_IT = [".github/workflows/install.yml", "docs/PLATFORMS.md", "docs/install.md", "install.ps1", "install.sh", "scripts/get.ps1", "scripts/get.sh"];
// The notes of older versions, left as written.
const OLDER_NOTES = /^docs\/(superpowers|research)\/|^docs\/(HANDOFF-|MORNING-|OPEN-ITEMS|v0\.)/;
const isTest = (p) => /\.test\.(mjs|tsx?)$|(^|\/)tests\//.test(p);
const BINARY = /\.(png|jpe?g|gif|webp|ico|icns|woff2?|ttf|otf|wasm|zip|gz|db|pdf|mp4|webm)$/i;

describe("Hersir has no terminal app (HT-2)", () => {
  it("the crate is gone from the workspace, Cargo.lock and crates/", () => {
    expect(read("Cargo.toml")).toContain('members = ["crates/gizai-core", "crates/gizai-agents", "crates/gizai-docs", "crates/gizai-mcp", "crates/gizai-cloud-client", "src-tauri"]');
    const packages = [...read("Cargo.lock").matchAll(/^name = "(.*)"$/gm)].map((m) => m[1]);
    expect(packages).toEqual(expect.arrayContaining(["gizai", "gizai-mcp"]));
    // the app's own libraries for drawing in a terminal went with it
    expect(packages.filter((p) => /^(hersir-tui|ratatui.*|crossterm.*)$/.test(p))).toEqual([]);
    expect(files.filter((p) => p.startsWith("crates/hersir-tui/"))).toEqual([]);
  });

  it("the workspace builds two programs: hersir and hersir-mcp", () => {
    const programs = files.filter((p) => /^(crates\/[^/]+|src-tauri)\/Cargo\.toml$/.test(p)).flatMap((p) => {
      const toml = read(p);
      const named = [...toml.matchAll(/^\[\[bin\]\]\n(?:(?!\[).*\n)*?name = "([^"]+)"/gm)].map((m) => m[1]);
      const main = existsSync(join(ROOT, dirname(p), "src/main.rs"));
      return named.length ? named : main ? [toml.match(/^name = "([^"]+)"/m)[1]] : [];
    });
    expect(programs.sort()).toEqual(["hersir", "hersir-mcp"]);
  });

  it("only what removes it from an older install, the tests and the notes of older versions name hersir-tui", () => {
    const naming = files.filter((p) => !BINARY.test(p) && /hersir.tui/i.test(read(p)));
    expect(naming.filter((p) => !isTest(p) && !OLDER_NOTES.test(p)).sort()).toEqual(REMOVES_IT);
    // the two docs among them name it once, in the line on an update from those versions
    for (const doc of ["docs/install.md", "docs/PLATFORMS.md"]) {
      const said = read(doc).split("\n").filter((l) => /hersir.tui/i.test(l));
      expect(said, doc).toHaveLength(1);
      expect(said[0], doc).toMatch(/0\.23\.0 (and|or) 0\.24\.0/);
    }
  });

  it("its page and its design note are gone, and every link between the docs still leads to a file", () => {
    for (const gone of ["docs/features/terminal-app.md", "design/terminal.md"]) expect(existsSync(join(ROOT, gone)), gone).toBe(false);
    expect(read("docs/remote.md")).not.toMatch(/terminal app/i);
    const docs = files.filter((p) => /^(README\.md|SECURITY\.md|CONTRIBUTING\.md|docs\/[^/]+\.md|docs\/features\/[^/]+\.md)$/.test(p) && !OLDER_NOTES.test(p));
    expect(docs.length).toBeGreaterThan(15);
    const broken = docs.flatMap((doc) => [...read(doc).matchAll(/\]\(([^)\s]+)\)/g)].map((m) => m[1].split("#")[0])
      .filter((to) => to && !/^[a-z]+:/i.test(to) && !existsSync(join(ROOT, normalize(join(dirname(doc), to))))).map((to) => `${doc}: ${to}`));
    expect(broken).toEqual([]);
  });

  it("the API it used and the key it signed in with are gone from the app, the window and the browser mode (HT-3)", () => {
    for (const gone of ["src-tauri/src/client.rs", "src-tauri/src/terminal_client.rs", "src/components/TerminalAppSettings.tsx", "src/lib/terminalApp.ts"]) {
      expect(existsSync(join(ROOT, gone)), gone).toBe(false);
    }
    const names = /hersir-client|terminal_client|terminalClient|TerminalClientStatus|TerminalAppSettings|CLIENT_PROTOCOL|terminal_key_account|TERMINAL_KEY_SERVICE|terminal_handler|terminal_runner|LOCAL_EVENTS/;
    const naming = files.filter((p) => /^(src|src-tauri|crates|e2e)\//.test(p) && !BINARY.test(p) && !isTest(p) && names.test(read(p)));
    expect(naming).toEqual([]);
    // the one place left that knows the key: what deletes it, once
    const keyed = files.filter((p) => /^(src|src-tauri|crates)\//.test(p) && !BINARY.test(p) && !isTest(p) && /terminal_key_used|"client": "terminal"/.test(read(p)));
    expect(keyed).toEqual(["crates/gizai-core/src/tokens.rs"]);
  });

  it("the Chief in a terminal is gone too (HT-4): its code and its part of the docs; its chats are told as earlier chats", () => {
    for (const gone of ["src-tauri/src/chief_terminal.rs", "crates/gizai-agents/src/chief_terminal.rs", "crates/gizai-mcp/src/hook.rs",
      "crates/gizai-mcp/src/status.rs", "src-tauri/src/tools/items.rs", "crates/gizai-core/src/items.rs"]) {
      expect(existsSync(join(ROOT, gone)), gone).toBe(false);
    }
    const names = /chief_terminal(_open|_thread|_list|::)|ChiefTerminal|terminal_thread|set_chat_usage|lists_items|gizai_mcp::(hook|status)|approve_each|hook_answer|trusted_all|keep_each/;
    const naming = files.filter((p) => /^(src|src-tauri|crates|e2e)\//.test(p) && !BINARY.test(p) && !isTest(p) && names.test(read(p)));
    expect(naming).toEqual([]);
    // the one place left that knows its settings: what deletes them, once
    const keyed = files.filter((p) => /^(src|src-tauri|crates)\//.test(p) && !BINARY.test(p) && !isTest(p) && /chief_terminal_(chat|chats|marks)/.test(read(p)));
    expect(keyed).toEqual(["crates/gizai-core/src/chat.rs"]);
    const chief = read("docs/features/chief.md");
    expect(chief).not.toContain("`hersir chief");
    expect(chief).not.toContain("\n## In a terminal\n");
    expect(chief).toContain('So are the chats of the Chief in a terminal, "Chief in the terminal", from the terminal app of 0.23.0 and 0.24.0.');
    expect(read("docs/agent-tools.md")).not.toMatch(/--hook|--status-line|chief_terminal/);
  });
});
