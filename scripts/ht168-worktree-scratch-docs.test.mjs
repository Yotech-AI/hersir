// HT-168 QA: docs/features/board.md says, word for word, which files don't keep a worktree (agents' scratch, a change of a
// file's mode alone), with the scratch list the app uses (`worktree::SCRATCH` in crates/gizai-agents/src/worktree.rs), and
// how Settings → Data lists the files that keep one and offers Remove anyway only when every commit is pushed.
// docs/features/tools.md says every card run hears where its scratch goes.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");

const SCRATCH = "Agents' scratch files don't keep a worktree either: they go with it. These are untracked files and folders named like `.qa-*`, `.gizai-tmp*`, `qa-screenshots-*/`, `.qa-shots/`, `*.tsbuildinfo` or `.playwright-mcp/`, at any depth. Nor does a file whose mode alone changed, such as a script that lost its executable bit: it gets its mode back. Any other change keeps the worktree: a changed, deleted or staged file, or any other untracked file. Every card run is told to put its test output, logs, reports and screenshots in its temp folder, never in the worktree.";

const DATA = "Settings → Data lists every card's worktree by project, with the disk use per project and in total, and the uncommitted files that keep it (the first 10, then \"and N more\"). Remove runs in the background: it shows how far it got (\"Removed 12 of 95 · 34 GB freed\"), you can leave the page meanwhile, and it ends with what stayed and why. Stop ends it after the worktree it is on, never halfway through one; the end line says how many went and \"stopped\", and the rest stay. git gets 5 minutes per worktree; one that takes longer is stopped and said so, and the rest go on. For a worktree with uncommitted changes, Remove asks to Remove anyway. Its question names the files (the first 5, then \"and N more\") and says they go into git's stash first, as \"`<card>` leftover, removed in Settings\", so you can get them back; agents' scratch files are deleted. Remove anyway is only there when every commit of the branch is on a remote. A worktree with commits that aren't pushed stays, and Remove says why: push them first. Remove all finished never removes anyway. A worktree with a nested repository in it stays, and says why: git's checks before a removal or a stash could run that repository's own settings. So does one with a submodule whose folder name isn't valid UTF-8, or that git could read two ways, such as an accented letter written as a letter and a separate accent.";

const RUN = "It also says that temporary output, test logs, JSON reports and screenshots go in the temp folder, never in the worktree: a file left there keeps the worktree when its card is done. Output an agent must read after Run this for me goes in a file named `.gizai-tmp-…`, which goes with the worktree ([A worktree for every card](board.md#a-worktree-for-every-card)).";

describe("docs → worktree clean-up frees space in practice (HT-168)", () => {
  it("board.md says what doesn't keep a worktree, and how Settings → Data lists what does, word for word", () => {
    const lines = read("docs/features/board.md").split("\n");
    expect(lines).toContain(SCRATCH);
    expect(lines).toContain(DATA);
  });

  it("the scratch names in board.md are the app's list, in its order", () => {
    const list = read("crates/gizai-agents/src/worktree.rs").match(/pub const SCRATCH: \[&str; \d+\] = \[([^\]]+)\];/)?.[1];
    const names = [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    expect(names).toEqual([".qa-*", ".gizai-tmp*", "qa-screenshots-*/", ".qa-shots/", "*.tsbuildinfo", ".playwright-mcp/"]);
    expect(SCRATCH).toContain(`named like ${names.slice(0, -1).map((n) => `\`${n}\``).join(", ")} or \`${names.at(-1)}\`, at any depth`);
  });

  it("the numbers in Settings → Data's paragraph are the page's own", () => {
    expect(read("src/components/OldWorktrees.tsx")).toMatch(/const SHOWN = 10;/);
    expect(read("src/lib/worktrees.ts")).toMatch(/export const NAMED_FILES = 5;/);
    expect(DATA).toContain("(the first 10, then \"and N more\")");
    expect(DATA).toContain("(the first 5, then \"and N more\")");
    expect(DATA).toContain("as \"`<card>` leftover, removed in Settings\"");
  });

  it("tools.md says every card run hears where its scratch goes, word for word", () => {
    expect(read("docs/features/tools.md").split("\n")).toContain(RUN);
  });
});
