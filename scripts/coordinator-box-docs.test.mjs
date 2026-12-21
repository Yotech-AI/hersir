// HT-71 QA: docs/features/chief.md says under The chat, word for word and right after the Coordinators' pill (HT-59), that a
// Coordinator's conversation, in its tab beside the chat or on its project's Coordinator tab, has the Chief chat's text box:
// + for files or a link, the hint for @, Send and Stop, a draft of its own apart from the Chief's and each other
// Coordinator's, a file going to that Coordinator with the message, and its own pill, whose first choice, Default · Opus 5.5 ·
// Max, puts it back on the Coordinators' line in Settings → Defaults. The queue's and the working line's paragraphs say a
// Coordinator's conversation works the same way. HT-123: the Chief chat's panel has its lines first (the Chief, the
// Coordinators, then For one request); a Coordinator's conversation comes right after them.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const chief = readFileSync(join(ROOT, "docs/features/chief.md"), "utf8");

const BOX = "- **A Coordinator's conversation,** in its tab beside the chat or on its project's Coordinator tab, has the same text box: + for files or a link, the hint for @, Send and Stop, and what you type and add stays there until you send it, apart from the Chief's and each other Coordinator's. A file you add goes to that Coordinator with your message. Its pill shows what that Coordinator answers on, like **C Opus 5.5 · Max**. A pick changes only that Coordinator, from its next turn; the first choice, **Default · Opus 5.5 · Max**, puts it back on the Coordinators' line in Settings → Defaults.";

describe("the docs on a Coordinator's text box (HT-71)", () => {
  const chat = chief.slice(chief.indexOf("## The chat"));
  const section = chat.slice(0, chat.indexOf("\n## ", 5));
  const lines = section.split("\n");

  it("chief.md says what it has, word for word, in The chat, right after the panel's lines (HT-123: For one request)", () => {
    expect(section).toContain(`\n${BOX}\n`);
    expect(lines[lines.indexOf(BOX) - 1]).toMatch(/^- \*\*For one request:\*\* /);
    expect(lines[lines.indexOf(BOX) - 2]).toMatch(/^- \*\*The Coordinators' model and effort:\*\* /);
  });

  it("the queue and the working line say a Coordinator's conversation has them too", () => {
    expect(lines.find((l) => l.startsWith("- **A queue:**"))).toMatch(/ A Coordinator's conversation works the same way\.$/);
    expect(lines.find((l) => l.startsWith("- **While the Chief answers,**"))).toMatch(/ A Coordinator's conversation has the same line\.$/);
  });
});
