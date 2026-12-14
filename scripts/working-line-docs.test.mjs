// HT-61 QA: docs/features/chief.md says what the line under the Chief's answer shows, word for word, under The chat: what it
// does and for how long, counting every second, in the window's own words ("Starting Claude Code", "Thinking", "Writing",
// "Running" and the tool, "Compacting the conversation", "Waiting for your OK below", "The API is busy, trying again"), the
// whole answer's time once it had more than one step, and the same line in a Coordinator's conversation. Its link reaches
// its section. The window's words are the ones the doc names (src/lib/chatSteps.ts).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const steps = read("src/lib/chatSteps.ts");

const LINE = `- **While the Chief answers,** a quiet line under its answer says what it does and for how long, counting every second: "Starting Claude Code", "Thinking", "Writing", "Running" and the tool, "Compacting the conversation", "Waiting for your OK below" (its Claude Code asks you something under [Waiting for you](#what-waits-for-you)) or "The API is busy, trying again". Once the answer has had more than one step, the line adds how long the whole answer took, like "Running Bash · 8 s · 1 min 3 s in all". A Coordinator's conversation has the same line.`;

/** GitHub's anchor for a heading: lower case, without punctuation, spaces as dashes. */
const anchor = (heading) => heading.toLowerCase().replace(/[^\w\s-]/g, "").trim().replace(/\s/g, "-");
const anchors = new Set([...chief.matchAll(/^#{1,6} (.+)$/gm)].map((m) => anchor(m[1])));

describe("the Chief's doc on the line under its answer (HT-61)", () => {
  it("says it word for word, once, in The chat, after the queue and before Earlier chats", () => {
    expect(chief.split(LINE)).toHaveLength(2);
    const at = chief.indexOf(LINE);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## The chat"));
    expect(chief.indexOf("- **A queue:**")).toBeLessThan(at);
    expect(at).toBeLessThan(chief.indexOf("- **Earlier chats:**"));
  });

  it("no longer says the old words of the line", () => {
    expect(chief).not.toContain("The Chief is answering");
    expect(chief).not.toContain("Coordinator is working…");
  });

  it("names the window's own words for each step", () => {
    for (const words of ["Starting Claude Code", "Thinking", "Writing", "Running", "Compacting the conversation", "Waiting for your OK below",
      "The API is busy, trying again"]) {
      expect(LINE).toContain(`"${words}"`);
      expect(steps).toContain(`"${words}"`);
    }
    expect(steps).toContain("`${elapsed(now - s.startedAt)} in all`");
  });

  it("links to a section that is there", () => {
    expect(anchors.has("what-waits-for-you")).toBe(true);
    expect(anchors.has("the-chat")).toBe(true);
  });
});
