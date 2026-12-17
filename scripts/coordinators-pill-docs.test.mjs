// HT-59 QA: docs/features/chief.md says under The chat, word for word and right after the Chief's pill (HT-65), what the
// Coordinators' pill beside it does: "Coordinators · C Opus 5.5 · Max", or "Coordinators · mixed" with how many run on which in
// its tooltip, the same popover, a pick saved as the Coordinators' line in Settings → Defaults that every Coordinator runs on
// from its next turn (one answering finishes on its old line), and not in the phone app. Its link reaches its section.
// HT-123: the pills became one trigger with a panel: the Coordinators' line is the panel's Coordinators row ("mixed" with
// the counts in its tooltip), with a row under it for each Coordinator the Projects tab lists, whose Default puts it back
// on the Coordinators' line; the line comes right after the trigger's.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const cli = read("docs/features/cli.md");

const COORDINATORS = "- **The Coordinators' model and effort:** the panel's **Coordinators** row sets what every project's Coordinator answers on, or says **mixed** when they differ; then its tooltip says how many run on which, like \"28 on Opus 5.5 · Max, 2 on Sonnet 5.5 · High\". A change saves at once, as the Coordinators' line in Settings → Defaults ([Defaults](cli.md#defaults)), and every Coordinator runs on it from its next turn, also one with a line of its own; one that is answering finishes on the line it started on. Under it is a row for each Coordinator the Projects tab lists, like **HT Coordinator**: a change there is for that Coordinator only, from its next turn, and **Default** puts it back on the Coordinators' line. These rows aren't in the phone app.";

/** The heading ids of a Markdown file, as GitHub makes them. */
const ids = (md) => [...md.matchAll(/^#+ (.+)$/gm)].map((m) => m[1].toLowerCase().replace(/[^\w\s-]/g, "").trim().replace(/\s+/g, "-"));

describe("the docs on the Coordinators' line (HT-59), the panel's Coordinators row since HT-123", () => {
  it("chief.md says what it does, word for word, in The chat, right after the Chief's trigger", () => {
    const chat = chief.slice(chief.indexOf("## The chat"));
    const section = chat.slice(0, chat.indexOf("\n## ", 5));
    expect(section).toContain(`\n${COORDINATORS}\n`);
    const lines = section.split("\n");
    const at = lines.indexOf(COORDINATORS);
    // HT-97: under the text box, on the right; HT-123: one trigger there
    expect(lines[at - 1]).toMatch(/^- \*\*Model and effort:\*\* one trigger under the text box, on the right, /);
  });

  it("its link reaches its section", () => {
    expect(ids(cli)).toContain("defaults");
  });
});
