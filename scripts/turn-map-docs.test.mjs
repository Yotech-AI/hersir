// T3 Code's turn map, QA: docs/features/chief.md says, word for word under The chat, right after A long chat, that a dash
// left of the chat stands for each message you sent, the one in view brighter; that resting on one or tabbing to it shows
// your message and the start of the answer, and a click goes there; that it covers the messages loaded; and when it shows.
// The words are the window's (src/components/chat/TurnMap.tsx).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const map = read("src/components/chat/TurnMap.tsx");

const LINE = "- **The turn map:** left of the chat, a short dash stands for each message you sent, and the dash of the part in view is brighter. Resting the pointer on a dash, or tabbing to it, shows your message and the start of the answer to it; a click goes there. The dashes cover the messages the chat has loaded, so the earliest show once you scroll up to them. It shows once you have sent two messages, and not on a phone.";

describe("the Chief's doc on the turn map", () => {
  it("says it word for word, once, in The chat, right after A long chat", () => {
    expect(chief.split(LINE)).toHaveLength(2);
    const at = chief.indexOf(LINE);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## The chat"));
    expect(chief.lastIndexOf("\n- **", at - 2)).toBe(chief.indexOf("\n- **A long chat**"));
  });

  it("names what the window does", () => {
    expect(map).toContain('aria-label="Turns"');
    expect(map).toContain("if (turns.length < 2) return null;");
  });
});
