// Jeffrey's boss (2026-12-21): with five and more waiting, the chat was out of sight, so on a computer Waiting for you
// floated in the chat's corner. Jeffrey (2026-12-22): the corner was too narrow to read, so it is the pill above the text box
// again, as wide as the box, closed at first; open, it lies over the chat. QA: docs/features/chief.md opens What waits for
// you with it word for word; no doc says the blocks are at the end of the chat or in its corner; the words and the layout
// are the code's (WaitingForYou.tsx, lib/waiting.ts, ChatThread.tsx, components.css).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");

const CORNER = "Everything that needs you waits under **Waiting for you**, the oldest first: the Chief's questions, calls that wait for your OK, commands to run, held cards and cards to review. On a computer it is the pill above the text box, as wide as the box: how many wait (\"3 waiting for you\"), where you are (\"1 of 3\"), up and down, and a button that opens it. It starts closed. Open, it lies over the chat above the pill, so the conversation doesn't move: the block you are at is open, with its buttons, and each of the others is a row with its title, its card and the first words of its text; a click on a row opens its block. Up and down open it too, and the pill's button closes it again. It closes when the sheet above the text box takes what Claude Code asks before a tool runs, so one thing with buttons is in front of you, and once nothing waits. In the phone app it is a place of its own, and waits at the end of the chat too, every block open, with no pill above the text box.";

describe("the docs on Waiting for you above the text box", () => {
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

  it("names the pill's own words and its place", () => {
    const blocks = read("src/components/chat/WaitingForYou.tsx");
    expect(blocks).toContain('aria-label={folded ? "Show what waits" : "Fold"}');
    expect(blocks).toContain('className="wf-row"');
    expect(read("src/lib/waiting.ts")).toContain('export const holdsAnswer = (w: Pick<Waiting, "kind" | "card">): boolean => w.kind === "permission" && !w.card;');
    const thread = read("src/components/chat/ChatThread.tsx");
    expect(thread).toContain("const corner = !phone;");
    expect(thread).toContain("const folded = pillCount > 0 && (fold ?? true);");
    expect(thread).toContain("useEffect(() => { setFold(null); }, [sheetTool?.id, pillCount === 0]);");
    expect(thread).toContain("const watch = new ResizeObserver(() => setRoom(s.clientHeight - 16));");
    expect(thread).toContain('style={room === null ? undefined : { "--corner-max": `${room}px` } as React.CSSProperties}>');
    // open, it lies over the chat above the pill, as wide as the box's column, and never above the conversation's top
    const css = read("src/styles/components.css");
    expect(css).toContain(".waiting-corner .waiting-for-you { position: absolute; z-index: 6; right: 0; bottom: calc(100% + 8px); left: 0;");
    expect(css).toContain("max-height: var(--corner-max, 60vh);");
    expect(css).toContain(".waiting-corner.takes .waiting-for-you { position: static;");
  });
});
