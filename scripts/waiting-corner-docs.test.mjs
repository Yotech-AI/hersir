// Jeffrey's boss (2026-12-21): with five and more waiting, the chat was out of sight. On a computer Waiting for you floats in
// the chat's bottom right corner: the pill on top, the block you are at open, the others a row each, a fold. QA:
// docs/features/chief.md opens What waits for you with it word for word; every doc that said the blocks are at the end of
// the chat now says where they are; the words are the window's (WaitingForYou.tsx, lib/waiting.ts, ChatThread.tsx).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");

const CORNER = "Everything that needs you waits under **Waiting for you**, the oldest first: the Chief's questions, calls that wait for your OK, commands to run, held cards and cards to review. On a computer it floats in the bottom right corner of your chat with the Chief, so the conversation stays in sight. On top is the pill: how many wait (\"3 waiting for you\"), where you are (\"1 of 3\"), and up and down. Under it the block you are at is open, with its buttons, and each of the others is a row with its title, its card and the first words of its text; a click on a row opens its block. The pill's last button folds it all to the pill, and opens it again. It is as wide as the room beside the chat, from 300 to 360 pixels, and starts folded when the window leaves less, so then it covers the chat only once you open it. It also folds to the pill while the sheet above the text box holds what Claude Code asks before a tool runs, so one thing with buttons is in front of you. In the phone app it is a place of its own, and waits at the end of the chat too, every block open, with no pill above the text box.";

describe("the docs on Waiting for you in the chat's corner", () => {
  it("chief.md opens What waits for you with it, word for word, once", () => {
    expect(chief.split(CORNER)).toHaveLength(2);
    expect(chief.indexOf(CORNER)).toBe(chief.indexOf("## What waits for you\n\n") + "## What waits for you\n\n".length);
  });

  it("no doc still says what waits is at the end of the chat, but for the phone app", () => {
    for (const path of ["docs/features/chief.md", "docs/agent-tools.md", "docs/install.md", "README.md"]) {
      const md = read(path).replace(CORNER, "");
      expect(md, path).not.toMatch(/(waits?|wait for you|Waiting for you\*{0,2}|away from the end of|block under Waiting for you) at the end of (the|your) chat|end of your chat with the Chief/);
    }
  });

  it("names the window's own words and its room", () => {
    const blocks = read("src/components/chat/WaitingForYou.tsx");
    expect(blocks).toContain('aria-label={folded ? "Show what waits" : "Fold"}');
    expect(blocks).toContain('className="wf-row"');
    expect(read("src/lib/waiting.ts")).toContain("export const cornerWidth = (pane: number, col: number): number | null =>");
    expect(read("src/lib/waiting.ts")).toContain("return room >= 300 ? Math.min(360, room) : null;");
    expect(read("src/lib/waiting.ts")).toContain('export const holdsAnswer = (w: Pick<Waiting, "kind" | "card">): boolean => w.kind === "permission" && !w.card;');
    expect(read("src/components/chat/ChatThread.tsx")).toContain("const corner = !phone;");
  });
});
