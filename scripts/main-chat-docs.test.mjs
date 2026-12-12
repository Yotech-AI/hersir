// HT-6 and HT-9 QA: the docs say you write in one chat with the Chief, which the Chat page shows, and that the other chats are
// there to read under Earlier chats, with the words the page has; no doc still says you can carry on in one of those, nor
// tells of New chat, Recent, the Archive, pins or Rename. HT-8: Claude Desktop writes in that chat too, and the first start
// ends in it. HT-4: the chats of the Chief in a terminal are earlier chats too.
import { readdirSync, readFileSync } from "node:fs";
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
      "time, that is the chat you wrote in last; when there is none, Hersir makes one, **Chat with the Chief**. The Chat page shows that chat, with " +
      "a line where each day starts (**Today**, **Yesterday**, **3 Dec**) and the time with each message. What Claude hands the Chief from Claude " +
      'Desktop goes in it too, with a small "From Claude Desktop" line over it ([Ask the Chief](claude-desktop.md#ask-the-chief)). Every other ' +
      'chat is an earlier chat, there to read. So are the chats of the Chief in a terminal, "Chief in the terminal", from the terminal app of ' +
      "0.23.0 and 0.24.0.");
    expect(chief).not.toContain("a new message in an old chat moves it back to the top");
  });

  it("Earlier chats says where they are and that they are there to read, in the page's own words (HT-9)", () => {
    const chief = read("docs/features/chief.md");
    expect(chief).toContain("- **Earlier chats:** the link above the first message of your chat, when there are other chats. It lists them, newest first, and " +
      "searches their titles and the messages you and the Chief wrote. A chat opens to read, under the line \"An earlier chat. Read only.\", with " +
      "**Back to the chat** beside it: it has no text box, and calls of the Chief that wait for your OK there still have Approve and Discard. No chat is hidden or deleted.");
    const thread = read("src/components/chat/ChatThread.tsx");
    for (const words of ["<span>An earlier chat. Read only.</span>", ">Back to the chat</a>", ">Earlier chats</a>"]) expect(thread).toContain(words);
  });

  it("no doc on what Hersir does tells of New chat, Recent, the Archive, pins or Rename (HT-9)", () => {
    const features = readdirSync(join(ROOT, "docs/features")).filter((f) => f.endsWith(".md")).map((f) => `docs/features/${f}`);
    expect(features.length).toBeGreaterThan(10);
    for (const doc of [...features, "docs/agent-tools.md", "README.md"]) {
      const md = read(doc);
      for (const gone of ["New chat", "**Recent", "Recent and Archive", "the Archive", "search in Archive", "Pin to the top", "**Pinned"]) {
        expect(md.includes(gone), `${doc} still says ${gone}`).toBe(false);
      }
    }
    expect(read("docs/features/claude-desktop.md")).not.toContain("after you rename it");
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

  it("the docs on Claude Desktop say it writes in that chat, what it can read there, and what an earlier one says (HT-8)", () => {
    const desktop = read("docs/features/claude-desktop.md");
    expect(desktop).toContain("it goes in your one chat with the Chief ([The chat](chief.md#the-chat)), where it starts the Chief's answer");
    expect(desktop).toContain("Before, these messages went to the chat **From Claude Desktop**; that one is there to read now, like your other earlier chats.");
    expect(desktop).toContain(`nothing is sent and it hears why: "${REFUSED}"`);
    expect(desktop).toContain("- **What Claude can read.** The last 20 messages of your chat with the Chief: yours, also those you typed in Hersir, the " +
      "Chief's and Hersir's notes.");
    expect(read("src-tauri/src/tools/desktop.rs")).toContain("const MAX_MESSAGES: usize = 20;");
    expect(desktop).toContain("- **The Chief's thread.** Your chat with the Chief (its last 20 messages)");
    const tools = read("docs/agent-tools.md");
    expect(tools).toContain("It goes in your one chat with the Chief (`main_chat`, HT-8), which is made when you wrote in no chat yet.");
    expect(tools).toContain(`any other is an earlier chat, refused with "${REFUSED}"`);
    for (const doc of [desktop, tools]) {
      expect(doc).not.toMatch(/carry on with it in Hersir/);
      expect(doc).not.toMatch(/made the first time and the same one after that/);
    }
  });

  it("the first start ends in that chat, not in one of its own (HT-8)", () => {
    const chief = read("docs/features/chief.md");
    expect(chief).toContain("On a new install, the first start ends in your chat with the Chief: it welcomes you");
    for (const doc of [chief, read("docs/install.md"), read("README.md")]) expect(doc).not.toMatch(/welcome chat/);
  });

  it("the sentence is the one Hersir says", () => {
    expect(read("src-tauri/src/chat.rs")).toContain(`pub const EARLIER_CHAT: &str = "${REFUSED}";`);
  });
});
