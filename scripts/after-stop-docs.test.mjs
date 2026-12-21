// T3 Code's after-Stop row, QA: docs/features/chief.md says, word for word under The chat, that a stopped answer ends with
// a row that says "Stopped by you", that Send in the empty box then says Resume and sends "Continue where you stopped.", that
// the note after Hersir quit works the same, and that a Coordinator's conversation has both. The words are the window's
// (src/components/chat/ChatMessage.tsx and Composer.tsx).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const message = read("src/components/chat/ChatMessage.tsx");
const composer = read("src/components/chat/Composer.tsx");

const LINE = `- **After Stop:** where the answer ended, a quiet row with a stop sign says "Stopped by you", under what the Chief had written so far. While that row is the chat's last word and the text box is empty, Send says **Resume**: it sends "Continue where you stopped." as your message, and the Chief goes on. After Hersir quit mid-answer, the row says "Stopped because Hersir quit." and Resume works the same. A Coordinator's conversation has the same row and button.`;

describe("the Chief's doc on the row after Stop", () => {
  it("says it word for word, once, in The chat, right after an answer's steps", () => {
    expect(chief.split(LINE)).toHaveLength(2);
    const at = chief.indexOf(LINE);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## The chat"));
    expect(chief.lastIndexOf("\n- **", at - 2)).toBe(chief.indexOf("\n- **An answer's steps:**"));
  });

  it("names the window's own words", () => {
    expect(message).toContain('Stopped <span className="note-by">by you</span>');
    expect(message).toContain('export const RESUME = "Continue where you stopped.";');
    expect(message).toContain('"Stopped because Hersir quit."');
    expect(composer).toContain('{resume ? "Resume" :');
  });
});
