// HT-6 QA: the docs say you write in one chat with the Chief, with the sentence Hersir refuses a message in any other with, and
// no doc still says you can carry on in one of those.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const REFUSED = "This is an earlier chat. Write in the chat with the Chief.";

describe("one chat with the Chief in the docs", () => {
  it("The chat says which chat that is, that it stays, and what another one says", () => {
    const chief = read("docs/features/chief.md");
    expect(chief).toContain("- **One chat:** you write in one chat with the Chief, and it goes on where you left it, also after a restart. The first " +
      "time, that is the chat you wrote in last; when there is none, Hersir makes one, **Chat with the Chief**. Every other chat is an earlier " +
      `chat, there to read: sending in it says "${REFUSED}" What you send under New chat goes in your one chat too.`);
    expect(chief).not.toContain("a new message in an old chat moves it back to the top");
  });

  it("what the Chief asks lands in that chat, with where you see it, your answer and × (HT-7)", () => {
    const chief = read("docs/features/chief.md");
    expect(chief).toContain("- **What the Chief asks you** lands in that chat too: a question or an approval about one or more cards, from a board " +
      "check for example, as a message of the Chief's labelled Question or Approval. It waits for you until you answer or dismiss it.");
    expect(chief).toContain("up to three ready answers from the Chief: a click sends one as written.");
    expect(chief).toContain("A question that waited in a chat of its own, from before this, is moved to your one chat when Hersir starts.");
    expect(chief).toContain("asks you what it can't decide in your chat with it, labelled Question or Approval: one for each card that needs you");
    expect(chief).not.toContain("the question's own chat is there to read");
    expect(read("docs/features/inbox.md")).toContain("1. **From the Chief:** what it asks you in your chat with it, labelled Question or Approval: a click opens the chat at it, × dismisses it");
    const tools = read("docs/agent-tools.md");
    expect(tools).toContain("`start_chat` is the tool's other name: both work, and the list of tools has only `ask_you`.");
    for (const name of ["waitingItems()", "dismissItem(id)", "#/chat?item=<id>", "answersItem"]) expect(tools).toContain(name);
  });

  it("the docs on Claude Desktop say its chat is there to read in Hersir", () => {
    const desktop = read("docs/features/claude-desktop.md");
    expect(desktop).toContain("In Hersir that chat is there to read: you write in your own chat with the Chief ([The chat](chief.md#the-chat)).");
    const tools = read("docs/agent-tools.md");
    expect(tools).toContain(`any other is an earlier chat, refused with "${REFUSED}"`);
    for (const doc of [desktop, tools]) expect(doc).not.toMatch(/carry on with it in Hersir/);
  });

  it("the sentence is the one Hersir says", () => {
    expect(read("src-tauri/src/chat.rs")).toContain(`pub const EARLIER_CHAT: &str = "${REFUSED}";`);
  });
});
