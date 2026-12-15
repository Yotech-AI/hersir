// HT-90 QA: docs/memory.md says what HT-90 built: Memory is the Chief's, at most 10,000 characters in Chief/, all of which
// go into every Chief turn; everything else is in Chief/Archive/, read only and found by memory_search and memory_read;
// the one-time move after a backup; no import of Claude Code's memory at start. The sentences are the code's, word for word
// (crates/gizai-core/src/memory.rs).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
/** A doc on one line: Markdown wraps its paragraphs. */
const flat = (path) => read(path).replace(/\s+/g, " ");
const memory = flat("docs/memory.md");
const code = read("crates/gizai-core/src/memory.rs");

const FULL = "Memory is full (10,000 characters): make a note shorter or move it to Chief/Archive/ first.";

describe("docs/memory.md: Memory is the Chief's, with a limit (HT-90)", () => {
  it("says the limit of 10,000 characters, all of it in every Chief turn", () => {
    expect(memory).toContain("It holds at most **10,000 characters**, and all of it goes into every Chief turn");
    expect(memory).toContain("The notes in `Chief/` outside `Chief/Archive/` have at most 10,000 characters together (`memory::LIMIT`).");
    expect(code).toContain("pub const LIMIT: usize = 10_000;");
  });

  it("quotes the refusal word for word, as the code has it", () => {
    expect(memory).toContain(`is refused: "${FULL}"`);
    expect(code).toContain(`pub const FULL: &str = "${FULL}";`);
    expect(memory).toContain("A save that makes the notes shorter goes through, even while they are over the limit.");
  });

  it("says how the Chief's block starts, with the count, and that it has no archived note", () => {
    expect(memory).toContain("The block starts `Memory: 3,114 of 10,000 characters.`, then has every note in `Chief/` in full, " +
      "`Chief/Notes` first: no archived note and no list of paths.");
    expect(code).toContain('format!("## Memory\\n\\nMemory: {} of {} characters.\\n\\n{intro}\\n"');
  });

  it("says the archive is read only, out of every prompt, and found by memory_search and memory_read", () => {
    expect(memory).toContain("- **`Chief/Archive/`**: everything else. Its notes are read only, out of every prompt and out of the limit, and " +
      "`memory_search` and `memory_read` still find them.");
    expect(memory).toContain("Search covers the archive too.");
    expect(code).toContain('pub const ARCHIVE: &str = "Chief/Archive";');
  });

  it("says the one-time move after a backup, with its file and its setting", () => {
    expect(memory).toContain("\n### Everything else moved to the archive (HT-90)\n".replace(/\s+/g, " "));
    expect(memory).toContain("it backs up the database (`backups/hersir-before-chief-memory-<time>.db`), then moves every note outside " +
      "`Chief/` to `Chief/Archive/<its path>`");
    expect(memory).toContain("It runs once per database (the `memory_chief_only` setting).");
    expect(memory).toContain("when anything fails, the backup included, nothing moves and the next start tries again.");
    expect(code).toContain('const CHIEF_ONLY: &str = "memory_chief_only";');
    expect(read("src-tauri/src/lib.rs")).toContain('backup_data_dir(&dir, "before-chief-memory")');
  });

  it("says Claude Code's memory is no longer imported at start", () => {
    expect(memory).toContain("Hersir no longer imports Claude Code's memory folders when it starts (HT-90).");
    expect(memory).not.toMatch(/notes agents kept in Claude Code's own memory come in/i);
  });

  it("no longer lists the shared folders or the agents' folders as places to write", () => {
    const md = read("docs/memory.md");
    for (const folder of ["Clients", "Projects", "Standards", "Workflows", "Deployments", "Dependencies", "Decisions", "Lessons", "Agents"]) {
      expect(md, folder).not.toMatch(new RegExp(`^- \\*\\*\`${folder}/`, "m"));
    }
    const folders = md.split("\n### Folders\n")[1].split("\n### ")[0];
    expect(folders.split("\n").filter((l) => l.startsWith("- **"))).toEqual([
      "- **`Chief/`**: the Chief's notes, `Chief/Notes` first. All of them count for the limit and go into every Chief turn.",
      "- **`Chief/Archive/`**: everything else. Its notes are read only, out of every prompt and out of the limit, and",
    ]);
    expect(memory).toContain('A new note anywhere else is refused, with the folder named: "Projects/ is not a memory folder: Memory is the ' +
      "Chief's, so a note goes in Chief/, like Chief/Notes\".");
  });

  it("names the read command memory_size and its answer as the contract has it", () => {
    expect(memory).toContain('The read command `memory_size` answers how full Memory is: `{ "chars": 3114, "limit": 10000 }`.');
    expect(read("src/types.ts")).toContain("export type MemorySize = { chars: number; limit: number };");
    expect(read("src/api.ts")).toContain("export const memorySize = (): Promise<T.MemorySize> =>");
    expect(read("src-tauri/src/remote/dispatch.rs")).toContain("read memory_size = commands::memory_size [st] ();");
  });

  it("says a project's decision goes in record_decision, handed to its Coordinator", () => {
    expect(memory).toContain("A project's decisions and their reasons go in its decision records (`record_decision`), on its Docs page under Decisions.");
    expect(memory).toContain("and that a project's decision goes in `record_decision`, not in `Decisions/`: the Chief hands it to that " +
      "project's Coordinator, which records it.");
  });
});

// HT-90 QA: what Hersir does at start, read in its code: the import of Claude Code's own memory is gone, and the one-time
// move to Chief/Archive/ runs after GA-258's move, after a backup named before-chief-memory, then the Chief's new line.
describe("start-up: no import of Claude Code's memory, the move to the archive once (HT-90)", () => {
  const lib = read("src-tauri/src/lib.rs");
  const appMemory = read("src-tauri/src/memory.rs");

  it("no longer imports Claude Code's memory at start, nor anywhere in the app", () => {
    expect(lib).not.toMatch(/import_claude/);
    expect(appMemory).not.toMatch(/fn import_claude|memory_import::import\(/);
    const callers = ["src-tauri/src/lib.rs", "src-tauri/src/memory.rs", "src-tauri/src/commands.rs"].filter((f) => /memory_import::/.test(read(f)));
    expect(callers).toEqual([]);
  });

  it("moves the notes to Chief/Archive/ after a backup named before-chief-memory, after the Chief's folder move", () => {
    const folder = lib.indexOf("gizai_core::memory::lead_folder_to_chief(");
    const archive = lib.indexOf("gizai_core::memory::chief_only(&db, &seed.you_id, || backup_data_dir(&dir, \"before-chief-memory\")");
    const line = lib.indexOf("gizai_core::seed::chief_memory_in_instructions(&db, &seed.you_id)");
    expect(folder).toBeGreaterThan(0);
    expect(archive).toBeGreaterThan(folder);
    expect(line).toBeGreaterThan(archive);
  });

  it("no longer gives agents folders or moves their learned lines at start", () => {
    expect(lib).not.toMatch(/ensure_agent_folders|learned_to_projects/);
  });
});
