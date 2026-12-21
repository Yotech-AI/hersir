// Chief questions (tickets/chief-questions.md): ask_you asks more than plain answers: a line under an answer, several picks,
// two to four questions at once and a preview per answer. QA: docs/features/chief.md says what you see, word for word, as the
// bullet after What the Chief asks you; docs/agent-tools.md names the arguments and their limits; the words are the window's
// (AskBlock.tsx) and the limits the code's (gizai-core chat.rs, the tool's schema).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");

const BULLET = "- **More than plain answers:** the Chief can put a line under an answer that says what it means. When you may pick more " +
  "than one, the rows have tick boxes: a click ticks an answer or takes the tick back, and **Send 2 answers** sends the ones ticked, " +
  "joined by commas. With two to four questions at once, the block asks them one at a time, \"Question 1 of 3\" over the rows: a pick " +
  "goes on to the next one (with tick boxes, **Next** does), **Back** goes back with your picks kept, and **Send answers** on the last " +
  "one sends a line for each question. An answer can also have a preview, such as a piece of code or a sketch. It shows beside the " +
  "rows, named over it: the preview of the answer you point at or move to, and before that the recommended one's. Where there is no " +
  "room beside the rows, it goes under them. The keys pick as a click does. The bar above the text box offers no ready answers for " +
  "tick boxes or several questions: you answer those on the block. In the phone app the block shows no lines under answers " +
  "and no previews, and has no buttons for tick boxes or several questions: you type the answer.";

describe("the docs on Chief questions", () => {
  it("chief.md says what you see, word for word, once, as the bullet after What the Chief asks you", () => {
    const chief = read("docs/features/chief.md");
    expect(chief.split(BULLET)).toHaveLength(2);
    const at = chief.indexOf(BULLET);
    expect(chief.lastIndexOf("\n- **", at - 2)).toBe(chief.indexOf("\n- **What the Chief asks you**"));
  });

  it("agent-tools.md names the arguments, their limits, what the asker hears and where they are kept", () => {
    const tools = read("docs/agent-tools.md");
    for (const words of ["`{label, description, preview}`", "one line of at most 160 characters", "Markdown of at most 2,000 characters",
      "`multiple: true`", "the asker hears the picks joined by commas", "`questions` asks two to four questions at once",
      "its words at most 200 characters, with two or three ready answers", "a line per question: its words, then the answer",
      "and `questions` when it asks more than plain answers", "So do its `questions` when it asks more than plain answers"]) {
      expect(tools, words).toContain(words);
    }
  });

  it("the words are the window's, and the limits the code's", () => {
    const block = read("src/components/chat/AskBlock.tsx");
    for (const words of ['several ? "Send answers" : `Send ${mine.length} ${mine.length === 1 ? "answer" : "answers"}`', ">Next</button>",
      ">Back</button>", "`Question ${qi + 1} of ${qs.length}`", ">No preview</span>", 'className="ask-preview-of"']) {
      expect(block, words).toContain(words);
    }
    expect(read("src/lib/asks.ts")).toContain("export const oneClick = (a: Pick<ChatAsk, \"questions\">): boolean => !a.questions || (a.questions.length === 1 && !a.questions[0]!.multiple);");
    expect(read("src/components/chat/Answering.tsx")).toContain("{item.answers.length > 0 && oneClick(item) && (");
    const core = read("crates/gizai-core/src/chat.rs");
    for (const limit of ["QUESTIONS_MAX: usize = 4", "QUESTION_MAX: usize = 200", "DESCRIPTION_MAX: usize = 160", "PREVIEW_MAX: usize = 2_000"]) {
      expect(core, limit).toContain(limit);
    }
    expect(read("src/lib/asks.ts")).toContain('.filter(Boolean).join(", ")');
  });
});
