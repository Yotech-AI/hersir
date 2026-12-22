// T3 Code's file links, QA: docs/features/chief.md says, word for word under The chat, right after Open in terminal under an
// answer, that a file the Chief names in code is a link with a file icon when Hersir finds it, that a click opens it in an
// Editor tab beside the chat (at its line when it names one), and that a name it can't find stays plain code. The link is
// the window's (src/components/MarkdownView.tsx, src/components/chat/AnswerRow.tsx).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const view = read("src/components/MarkdownView.tsx");
const row = read("src/components/chat/AnswerRow.tsx");

const LINE = "- **File names in an answer:** a file the Chief names in code, like `src/api.ts` or `src/api.ts:12`, is a link with a file icon when it is a file in the chat project's folder or one of your Editor folders. A click opens it in an Editor tab beside the chat, at that line when it names one. A name Hersir can't find there stays plain code.";

describe("the Chief's doc on file names in an answer", () => {
  it("says it word for word, once, in The chat, right after Open in terminal under an answer", () => {
    expect(chief.split(LINE)).toHaveLength(2);
    const at = chief.indexOf(LINE);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## The chat"));
    expect(chief.lastIndexOf("\n- **", at - 2)).toBe(chief.indexOf("\n- **Open in terminal under an answer:**"));
  });

  it("names what the window does: the file icon, and the Editor tab it opens", () => {
    expect(view).toContain('<FileCode className="icon sm" /><code>{children}</code>');
    expect(row).toContain("open: () => openEditorTab(f.folder.id, f.path, f.line)");
  });
});
