// T3 Code's work log, QA: docs/features/chief.md says, word for word under The chat, that an answer's tool calls fold into
// one line like "3 steps" where the first was, open while the Chief answers and folded once it is written, that a click
// opens it, and that a refused call or one waiting for your OK stays a row of its own. The words are the window's
// (src/components/chat/ChatMessage.tsx).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const message = read("src/components/chat/ChatMessage.tsx");

const LINE = `- **An answer's steps:** the tools the Chief called for an answer fold into one quiet line where the first call was, like "3 steps". While the Chief answers, the line is open, with a row for each call; once the answer is written it folds, and a click opens it again. A call that was refused, or one that waits for your OK, stays in sight as a row of its own. A Coordinator's conversation folds its steps the same way.`;

describe("the Chief's doc on an answer's steps", () => {
  it("says it word for word, once, in The chat, right after the line under the answer", () => {
    expect(chief.split(LINE)).toHaveLength(2);
    const at = chief.indexOf(LINE);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## The chat"));
    expect(chief.lastIndexOf("\n- **", at - 2)).toBe(chief.indexOf("\n- **While the Chief answers,**"));
  });

  it("names the window's own words", () => {
    expect(message).toContain('${steps.length === 1 ? "step" : "steps"}');
  });
});
