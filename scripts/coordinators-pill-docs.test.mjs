// HT-59 QA: docs/features/chief.md says under The chat, word for word and right after the Chief's pill (HT-65), what the
// Coordinators' pill beside it does: "Coordinators · C Opus 5.5 · Max", or "Coordinators · mixed" with how many run on which in
// its tooltip, the same popover, a pick saved as the Coordinators' line in Settings → Defaults that every Coordinator runs on
// from its next turn (one answering finishes on its old line), and not in the phone app. Its link reaches its section.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const cli = read("docs/features/cli.md");

const COORDINATORS = "- **The Coordinators' model and effort:** beside it, a second pill shows what every project's Coordinator answers on, like **Coordinators · C Opus 5.5 · Max**, or **Coordinators · mixed** when they differ; then its tooltip says how many run on which, like \"28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High\". It opens the same popover. A pick saves at once, as the Coordinators' line in Settings → Defaults ([Defaults](cli.md#defaults)), and every Coordinator runs on it from its next turn, also one with a line of its own; one that is answering finishes on the line it started on. It isn't in the phone app.";

/** The heading ids of a Markdown file, as GitHub makes them. */
const ids = (md) => [...md.matchAll(/^#+ (.+)$/gm)].map((m) => m[1].toLowerCase().replace(/[^\w\s-]/g, "").trim().replace(/\s+/g, "-"));

describe("the docs on the Coordinators' pill (HT-59)", () => {
  it("chief.md says what it does, word for word, in The chat, right after the Chief's pill", () => {
    const chat = chief.slice(chief.indexOf("## The chat"));
    const section = chat.slice(0, chat.indexOf("\n## ", 5));
    expect(section).toContain(`\n${COORDINATORS}\n`);
    const lines = section.split("\n");
    const at = lines.indexOf(COORDINATORS);
    // HT-97: the Chief's pill is under the text box, on the right
    expect(lines[at - 1]).toMatch(/^- \*\*Model and effort:\*\* the pill under the text box, on the right, /);
  });

  it("its link reaches its section", () => {
    expect(ids(cli)).toContain("defaults");
  });
});
