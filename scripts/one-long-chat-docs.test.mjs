// HT-11 QA: the Chief's doc says, word for word, that the one chat starts a fresh session now and then, with the numbers,
// the quiet line and the share from the cache that Hersir has; the Memory doc says a chat answer gets the Memory in its message.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");

describe("one long chat in the docs (HT-11)", () => {
  it("the Chief's doc says when the Chief starts fresh, what the new session gets and what the chat shows", () => {
    expect(read("docs/features/chief.md")).toContain("- **A fresh start now and then:** the chat stays one chat, but the Chief doesn't keep one session " +
      "for ever. A message 12 hours after its last answer, or after an answer that filled more than 60% of the model's context, starts a new session " +
      "with a short hand-over: the last 20 messages, what waits for you and the cards that run. The chat shows one quiet line, \"The Chief started " +
      "fresh here\". Today's date and the Chief's Memory go with your message only when they changed, so the Chief's rules stay the same from " +
      "message to message and Claude Code's prompt cache keeps working. An answer's details (the Chief's runs) say how much of its input came " +
      "from that cache, like \"80% from cache\".\n");
  });

  it("the numbers, the line and the words are the ones Hersir has", () => {
    const core = read("crates/gizai-core/src/chat.rs");
    expect(core).toContain("pub const RENEW_AFTER_MS: i64 = 12 * 60 * 60 * 1000;");
    expect(core).toContain("pub const RENEW_AT_PERCENT: i64 = 60;");
    const app = read("src-tauri/src/chat.rs");
    expect(app).toContain('pub const STARTED_FRESH: &str = "The Chief started fresh here";');
    expect(app).toContain("const RENEW_MESSAGES: usize = 20;");
    expect(read("src/lib/runs.ts")).toContain("`${pct}% from cache`");
  });

  // HT-89: a board check gets no Memory; HT-90 rewrote docs/memory.md, which keeps the chat answer's part.
  it("the Memory doc says a chat answer gets the Memory in its message, not in its system prompt", () => {
    const memory = read("docs/memory.md").split("\n").join(" ");
    expect(memory).toContain("A chat answer gets the Chief's Memory block in its message, at the start of a session and whenever it changed, " +
      "so the system prompt stays the same and Claude Code's prompt cache holds (HT-11).");
    expect(memory).not.toContain("Every chat answer and every board check has the Chief's Memory block at the end of its system prompt");
  });
});
