// GA-434 QA: no text a person sees in Hersir's Rust code says gizai, in any case: hersir-tui's screens and messages, and the
// backend's errors, notes, prompts and log lines (which start with hersir:). GA-232's backend-name.test.mjs checks Gizai
// with a capital; GA-231's src/rebrand.test.ts the window's screens. Every string literal of src-tauri/src and
// crates/*/src is read, outside comments and the unit tests (`#[cfg(test)] mod` to the end of the file). What may still
// say gizai is in KEPT, each with why: identifiers (crates, modules, functions, JSON types and ids), the names the card
// leaves out (the GIZAI_* variables, the data folder of older installs and the files in it, .gizai-tmp, the backup format),
// the names an older install is found by, and the readers that take both names (gizai: links, GIZAI_RESULT:, gizai-…
// snapshots, /var/tmp/gizai-<uid>). Anything else that says gizai fails here, with its file and line.
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const git = (...args) => spawnSync("git", args, { cwd: ROOT, encoding: "utf8", maxBuffer: 64 * 1000 * 1000 });

const rustFiles = () => git("ls-files", "src-tauri/src", "crates").stdout.split("\n")
  .filter((p) => /^(src-tauri\/src|crates\/[^/]+\/src)\/.*\.rs$/.test(p));

/** The text without its unit tests: from `#[cfg(test)]` before a `mod` to the end, as backend-name.test.mjs reads it. */
function withoutTests(text) {
  const at = text.search(/^#\[cfg\(test\)\]\s*\nmod /m);
  return at >= 0 ? text.slice(0, at) : text;
}

/** The string literals of Rust code, outside comments, each with its line: "…", r"…", r#"…"#, b"…" (escapes kept as
 *  written). Char literals and lifetimes are passed over. */
export function literals(text) {
  const out = [];
  let i = 0;
  let line = 1;
  const count = (s) => { for (const ch of s) if (ch === "\n") line++; };
  while (i < text.length) {
    const c = text[i];
    if (c === "\n") { line++; i++; continue; }
    if (c === "/" && text[i + 1] === "/") { while (i < text.length && text[i] !== "\n") i++; continue; }
    if (c === "/" && text[i + 1] === "*") {
      const end = text.indexOf("*/", i + 2);
      const stop = end < 0 ? text.length : end + 2;
      count(text.slice(i, stop));
      i = stop;
      continue;
    }
    if (c === "'") {
      if (text[i + 1] === "\\") { const end = text.indexOf("'", i + 2); i = end < 0 ? i + 1 : end + 1; continue; }
      if (text[i + 2] === "'") { i += 3; continue; }
      i++;
      continue;
    }
    const raw = /^b?r(#*)"/.exec(text.slice(i, i + 16));
    if (raw && !/[A-Za-z0-9_]/.test(text[i - 1] ?? "")) {
      const close = `"${raw[1]}`;
      const start = i + raw[0].length;
      const end = text.indexOf(close, start);
      const value = text.slice(start, end < 0 ? text.length : end);
      out.push({ line, value });
      count(value);
      i = end < 0 ? text.length : end + close.length;
      continue;
    }
    if (c === '"') {
      let j = i + 1;
      let value = "";
      while (j < text.length && text[j] !== '"') {
        if (text[j] === "\\") { value += text.slice(j, j + 2); j += 2; continue; }
        value += text[j];
        j++;
      }
      out.push({ line, value });
      count(value);
      i = j + 1;
      continue;
    }
    i++;
  }
  return out;
}

// What a literal may say gizai in, each with why. A literal that still says gizai (any case) once these are taken out of
// it fails. The ones with ^…$ must be the whole literal: a reader's own name, never a text that says it.
const KEPT = [
  // identifiers: crates and modules (gizai_core, gizai_lib), the run log's own JSON types (gizai_cli, gizai_note,
  // gizai_mcp), commands (restart_gizai), plugin, menu, tray and request ids, markers in a script
  /\bgizai_[a-z_]+\b/g,
  /\b[a-z_]+_gizai\b/g,
  /__GIZAI_[A-Z_]+__/g,
  /^(gizai-navigation|gizai-perf|gizai-quit|gizai-models|gizai-unprepared|x-gizai-param-order)$/,
  /\.gizai-save\b/g,
  // the GIZAI_* variables, which Hersir still reads and sets beside the HERSIR_* ones (out of GA-434's scope)
  /\bGIZAI_(?!RESULT\b)[A-Z_]*(\{[a-z]+\})?/g,
  // readers that take both names: the result line (outcome::RESULT_PREFIXES, hersir-tui's run log), links to items
  // (chat::ITEM_LINK_SCHEMES, linked_cards_in and its SQL), local snapshots (db::SNAPSHOT_PREFIXES), the runs' older
  // temp folder (worktree::older_temp_base), the older MCP server's tools (GA-433), older runs' notes (GA-232)
  /^GIZAI_RESULT:$/,
  /^gizai:$/,
  /^gizai:task\/$/,
  /instr\(body_md, 'gizai:task\/'\)/g,
  /^gizai-$/,
  /^gizai\{rest\}$/,
  /mcp__gizai__\w*/g,
  /^Stopped because Gizai quit\.$/,
  /^Gizai pushed $/,
  // the data folder of an install from before the rename and the files in it (out of scope), and the bare older names
  // an install, the keychain, the MCP config, the tray and the data folder are still found by
  /\.local\/share\/gizai\b/g,
  /Application Support\/Gizai\b/g,
  /%APPDATA%\\+Gizai\b/g,
  /\bgizai\.(db|lock)(\.part)?\b/g,
  /^(gizai|Gizai)$/,
  // an install from before 0.17.0 (GA-248): its programs and files, so it updates
  /\bgizai-installed\.txt\b|\bgizai\.exe\b|\blib\/gizai(\/gizai)?\b|\bgizai-launch\b|\bgizai-mcp\b/g,
  /\bai\.gizai\.app\b/g,
  // .gizai-tmp in the worktrees (out of scope)
  /\.gizai-tmp\b/g,
  // the backup format, kept as it is (GA-434's scope note): the marker, its format, the folder an older Hersir made,
  // the snapshots' names in a backups folder and its probe and temporary files
  /\bgizai-backups?(\.json)?\b/g,
  /\bGizai backups\b/g,
  /^gizai-\{\}-\{\}-\{tag\}$/,
  /\.snapshot-gizai-|\.gizai-write-check-|\.cloud-gizai-/g,
  // a team template of an older Hersir (GA-249), still read
  /\.?\bgizai-team(\.json)?\b/g,
  // git refs of Hersir's own
  /\brefs\/gizai\//g,
  // the runs' systemd units (GA-202, GA-369), by which an older Hersir's units are found too
  /\bgizai(-runs)?(-\{[a-z]*\})?\.(slice|scope)\b|\bgizai-runs-/g,
  // gizai-mcp's socket and pipe of an older Hersir (GA-404)
  /pipe\\+gizai-\{\}-\{\}/g,
  /^gizai-\{uid\}$/,
];

/** What a literal says gizai in that KEPT doesn't allow: the literal, or null. */
function unkept(value) {
  if (!/gizai/i.test(value)) return null;
  const rest = KEPT.reduce((text, k) => text.replace(k, ""), value);
  return /gizai/i.test(rest) ? value : null;
}

/** Each literal of `text` (Rust, without its unit tests) that says gizai where KEPT doesn't allow it. */
function found(text) {
  return literals(withoutTests(text)).filter(({ value }) => unkept(value) !== null);
}

describe("no gizai in what Hersir's Rust code shows (GA-434)", () => {
  it("reads every Rust file of the backend and the crates, hersir-tui's too", () => {
    const files = rustFiles();
    for (const f of ["crates/hersir-engine/src/chat.rs", "crates/hersir-engine/src/runs.rs", "crates/hersir-engine/src/logs.rs", "crates/gizai-agents/src/prompt.rs",
      "crates/gizai-agents/src/worktree.rs", "crates/gizai-core/src/seed.rs", "crates/gizai-core/src/workflow.rs", "crates/gizai-core/src/db.rs",
      "crates/hersir-tui/src/markdown.rs", "crates/hersir-tui/src/views/run.rs", "crates/hersir-tui/src/main.rs"])
      expect(files).toContain(f);
    expect(files.filter((f) => f.startsWith("crates/hersir-tui/src/")).length).toBeGreaterThan(20);
    expect(files.length).toBeGreaterThan(150);
  });

  it("no string literal says gizai, but identifiers, the names kept and the readers that take both names", () => {
    const left = rustFiles().flatMap((f) => found(read(f)).map(({ line, value }) => `${f}:${line}: ${value.slice(0, 140)}`));
    expect(left).toEqual([]);
  });

  it("no log line starts with gizai: (the readers' own gizai: has no space after it), and the ones of Hersir's eprintln! start with hersir:", () => {
    const gizai = [];
    const others = [];
    for (const f of rustFiles()) {
      const text = withoutTests(read(f));
      for (const { line, value } of literals(text)) if (/^gizai: /i.test(value)) gizai.push(`${f}:${line}: ${value.slice(0, 100)}`);
      for (const m of text.matchAll(/eprintln!\(\s*"((?:\\.|[^"\\])*)"/g)) {
        // hersir-tui's own usage errors go to the terminal you typed in, and logs.rs repeats lines as they are
        if (f.startsWith("crates/hersir-tui/") || /^\{\w*\}$|^Hersir's log: /.test(m[1])) continue;
        // the MCP helper's own lines name it: hersir-mcp:
        if (!/^hersir(-mcp)?: /.test(m[1])) others.push(`${f}: ${m[1].slice(0, 100)}`);
      }
    }
    expect(gizai).toEqual([]);
    expect(others).toEqual([]);
  });

  it("each kept name is still in the code, so KEPT names nothing the code no longer has", () => {
    const all = rustFiles().flatMap((f) => literals(withoutTests(read(f))).map((l) => l.value));
    for (const k of KEPT) expect(all.some((v) => { k.lastIndex = 0; return k.test(v); }), String(k)).toBe(true);
  });

  it("the check catches gizai where a person sees it, and leaves comments, tests and the kept names alone", () => {
    const flagged = (src) => found(src).map((l) => l.value);
    // a log line, a prompt, a link the Chief writes, a hint, an error and a temp folder that say gizai
    expect(flagged('fn a() { eprintln!("gizai: the backup failed: {e}"); }')).toEqual(["gizai: the backup failed: {e}"]);
    expect(flagged('const P: &str = "End with your GIZAI_RESULT line.";')).toEqual(["End with your GIZAI_RESULT line."]);
    expect(flagged('const L: &str = "Link a card as [GA-12 - Fix](gizai:task/GA-12).";')).toEqual(["Link a card as [GA-12 - Fix](gizai:task/GA-12)."]);
    expect(flagged('let s = r#"Gizai couldn\'t start"#;')).toEqual(["Gizai couldn't start"]);
    expect(flagged('let dir = format!("/var/tmp/gizai-{}", uid);')).toEqual(["/var/tmp/gizai-{}"]);
    expect(flagged('let name = format!("gizai-{label}-{}.db", stamp);')).toEqual(["gizai-{label}-{}.db"]);
    // a comment, the unit tests, an identifier, a GIZAI_ variable and the readers are fine
    expect(flagged('// eprintln!("gizai: x")\n/* "gizai: y" */\nfn a() {}')).toEqual([]);
    expect(flagged('fn a() {}\n#[cfg(test)]\nmod tests {\n    const X: &str = "gizai: z";\n}')).toEqual([]);
    expect(flagged('use gizai_core::chat; let v = env::var("GIZAI_DATA_DIR"); const R: [&str; 2] = ["HERSIR_RESULT:", "GIZAI_RESULT:"];')).toEqual([]);
    expect(flagged('pub const ITEM_LINK_SCHEMES: [&str; 2] = ["hersir:", "gizai:"]; let c = \'"\'; let l = \'a;')).toEqual([]);
  });
});
