// HT-88 QA: Bring your own CLI (docs/features/cli.md) says, word for word, how a card's run and a Coordinator get a
// repository's AGENTS.md, and its limit is the code's (`gizai_agents::agents_md`). AGENTS.md's Migrations line names the
// migration snapshots as `crates/gizai-core/src/db.rs` names them: hersir-before-vNN. Read with LF line ends: a checkout
// on Windows can have CRLF.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8").replace(/\r\n/g, "\n");

const SECTION = `## AGENTS.md

A repository's \`AGENTS.md\` has its rules for every coding agent: how to set up, run, test and build, its conventions and its gotchas. It may have 10,000 characters of the project's own text; a Laravel Boost block doesn't count.

- **A card's run:** when its worktree has an \`AGENTS.md\`, How this run works says how long it is, asks the agent to read it first, and to add what the next agent needs to know in its pull request. Codex reads the file itself, and Claude Code through CLAUDE.md's \`@AGENTS.md\`.
- **A Coordinator:** gets its project's \`AGENTS.md\` from its copy of the code, at the start of a session and again when the file changed, and in each board check and look at an agent's question. When the file is over its limit, the Coordinator plans a card that makes it shorter.
`;

describe("Bring your own CLI says how card runs and Coordinators get AGENTS.md (HT-88)", () => {
  const cli = read("docs/features/cli.md");

  it("has the AGENTS.md section word for word, once, after What each CLI gets and before Usage", () => {
    // HT-103: OpenCode's own section may come between What each CLI gets and this one
    expect(cli).toContain(`\n\n${SECTION}\n## Usage\n`);
    expect(cli.indexOf("\n## AGENTS.md\n")).toBeGreaterThan(cli.indexOf("[Tools per agent](tools.md)."));
    expect(cli.split("\n## AGENTS.md\n").length).toBe(2);
  });

  it("names the limit the code has, and the lines the agents get say it the same way", () => {
    const code = read("crates/gizai-agents/src/agents_md.rs");
    expect(code).toContain("pub const LIMIT: usize = 10_000;");
    expect(code).toContain("of 10,000 characters of its own text). Read it first");
    expect(code).toContain('format!("## AGENTS.md ({} of 10,000 characters)", thousands(own))');
    expect(code).toContain('"(AGENTS.md is over its limit of 10,000 characters: plan a card that makes it shorter.)"');
    expect(code).toContain('const BOOST_OPEN: &str = "<laravel-boost-guidelines>";');
  });
});

describe("AGENTS.md names migration snapshots as Hersir makes them (HT-88)", () => {
  it("its Migrations line says hersir-before-vNN, and db.rs makes hersir- snapshots", () => {
    const agents = read("AGENTS.md");
    const line = agents.split("\n").find((l) => l.startsWith("- **Migrations:**"));
    expect(line).toBe(
      "- **Migrations:** a new one takes the next number in `crates/gizai-core/migrations` and raises `SCHEMA_VERSION` in `crates/gizai-core/src/db.rs`; about 20 core tests pin it or the `hersir-before-vNN` names.",
    );
    expect(agents).not.toContain("gizai-before-v");
    const db = read("crates/gizai-core/src/db.rs");
    expect(db).toContain('dest_dir.join(format!("hersir-{label}-{}.db"');
    expect(db).toContain('format!("before-v{SCHEMA_VERSION}")');
  });
});
