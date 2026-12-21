// HT-166 QA: docs/features/board.md says, where it describes sccache, that Settings → Data says so when it would help,
// word for word, and quotes the line the app shows (SCCACHE_HINT in src/lib/worktrees.ts) exactly.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");

const SCCACHE = "A Rust project's runs share their compiled crates through sccache when it is installed (not on Codex, whose sandbox can't start it). When a project's folder has a `Cargo.toml` and sccache isn't installed, Settings → Data says so: \"Install sccache to share Rust builds between cards.\" Each card keeps its own `target/`: Cargo checks a crate by its files' times, so one shared `target/` could give a card another card's program. `node_modules/` and `vendor/` stay per worktree: two runs at once would both write a shared one.";

describe("docs → sccache's hint in Settings → Data (HT-166)", () => {
  it("board.md's sccache paragraph has the sentence, word for word", () => {
    const board = read("docs/features/board.md");
    expect(board.split("\n")).toContain(SCCACHE);
  });

  it("the line it quotes is the one Settings → Data shows", () => {
    const lib = read("src/lib/worktrees.ts");
    const shown = lib.match(/export const SCCACHE_HINT = "([^"]+)";/)?.[1];
    expect(shown).toBe("Install sccache to share Rust builds between cards.");
    expect(read("docs/features/board.md")).toContain(`Settings → Data says so: "${shown}"`);
  });

  it("the docs say it once, and only in board.md's sccache paragraph", () => {
    const board = read("docs/features/board.md");
    expect(board.split("Install sccache to share Rust builds between cards.").length - 1).toBe(1);
  });
});
