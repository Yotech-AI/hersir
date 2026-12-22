// Jeffrey's Reply and Edit (T3 Code's buttons under a message), QA: docs/features/chief.md says, word for word under The
// chat, right after File names in an answer, what Copy, Reply and Edit under a message do; that an edited message goes at
// the end of the chat with a line for the Chief and shows as Edited, the old one staying; the line above the text box and
// its X; and where only Copy is. The words are the window's (src/components/chat/ChatMessage.tsx, ChatThread.tsx).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const message = read("src/components/chat/ChatMessage.tsx");
const thread = read("src/components/chat/ChatThread.tsx");
const chat = read("src/lib/chat.ts");

const LINE = '- **Under a message:** resting the pointer on an answer, or on one of your messages, shows a row of buttons under it. **Copy** puts its text on the clipboard. **Reply**, under an answer, puts its start in the text box as a quote, above what you typed. **Edit**, under your message, puts it in the text box, after what you typed, to change. What you send then goes at the end of the chat, and the old message stays where it was: its first line, for the Chief, says which message it replaces, and the chat shows it with "Edited" above it. While you edit, a line above the text box says so; its X makes what you send a plain message. Earlier chats and a Coordinator\'s conversation have Copy only.';

describe("the Chief's doc on Reply and Edit", () => {
  it("says it word for word, once, in The chat, right after File names in an answer", () => {
    expect(chief.split(LINE)).toHaveLength(2);
    const at = chief.indexOf(LINE);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## The chat"));
    expect(chief.lastIndexOf("\n- **", at - 2)).toBe(chief.indexOf("\n- **File names in an answer:**"));
  });

  it("names what the window does", () => {
    expect(message).toContain('aria-label="Reply"');
    expect(message).toContain('aria-label="Edit"');
    expect(message).toContain(">Edited</div>");
    expect(thread).toContain('aria-label="Stop editing"');
    expect(chat).toContain("[Edited: replaces my earlier message");
  });
});
