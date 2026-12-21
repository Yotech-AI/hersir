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

  // HT-28 changed this line on purpose: earlier chats are found with Search, so the line no longer sends you to their list.
  it("Earlier chats says they are found with Search and that they are there to read, in the page's own words (HT-9, HT-28)", () => {
    const chief = read("docs/features/chief.md");
    expect(chief).toContain("- **Earlier chats:** every chat besides your one chat is an earlier chat, and **Search**, below, finds what was written in " +
      "them. A message found there opens its chat to read, at that message, under the line \"An earlier chat. Read only.\", with " +
      "**Back to the chat** beside it: it has no text box, and calls of the Chief that wait for your OK there still have Approve and Discard. No chat is hidden or deleted.");
    expect(chief).not.toContain("the link above the first message of your chat");
    const thread = read("src/components/chat/ChatThread.tsx");
    for (const words of ["<span>An earlier chat. Read only.</span>", ">Back to the chat</a>", ">Earlier chats</a>"]) expect(thread).toContain(words);
  });

  it("Search says where it opens, what it looks through, its chips and what Enter does, and a long chat points to it (HT-28)", () => {
    const chief = read("docs/features/chief.md");
    expect(chief).toContain("- **Search:** the search icon in the chat's top bar, or Ctrl+K (Cmd+K on macOS) on any page, looks through every message " +
      "you and the Chief wrote, in your chat and in earlier chats, also those the chat hasn't loaded, and through cards, pull requests and files; " +
      "under Everything also your projects, clients and Memory notes. The chips narrow it to Messages, Cards, Pull requests or Files, each with " +
      "how many it found, and All projects to one project. Hits come in groups, with the words that match marked: a message with who wrote it and " +
      "when, a card with its column, a pull request with its state. ↑ and ↓ move, Enter on a message shows it in its chat, marked, with the " +
      "messages before it loaded when it is further up, Enter on a card or a pull request opens the card in a Card tab beside the chat, and Esc " +
      "closes the search.");
    expect(chief).toContain("So the window's Find (Ctrl+F) only finds words in those; **Search** finds a message further up or down.");
    expect(chief).not.toContain("to find a message further up or down, scroll to it");
    // the words the doc names are the ones on screen
    const page = read("src/pages/ChatPage.tsx"), palette = read("src/lib/palette.ts"), search = read("src/components/CommandPalette.tsx");
    expect(page).toContain('aria-label="Search"');
    for (const name of ['"Everything"', 'messages: "Messages"', 'cards: "Cards"', 'pull_requests: "Pull requests"', 'files: "Files"']) expect(palette).toContain(name);
    expect(search).toContain("All projects");
  });

  it("no doc on what Hersir does tells of New chat, Recent, the Archive, pins or Rename (HT-9)", () => {
    const features = readdirSync(join(ROOT, "docs/features")).filter((f) => f.endsWith(".md")).map((f) => `docs/features/${f}`);
    // HT-13: ten since the Inbox's page went
    expect(features.length).toBeGreaterThanOrEqual(10);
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
    // HT-56: a board check is its project's Coordinator's, and posts in your chat with the Chief only when it did something or asks
    expect(chief).toContain("asks you what it can't decide, labelled Question or Approval: one for each card that needs you ([The chat](#the-chat)). " +
      "A check posts in your chat with the Chief only when it did something or something waits for you.");
    expect(chief).not.toContain("the question's own chat is there to read");
    // HT-13: the Inbox's page went; its list is What waits for you in chief.md, where the blocks are under Waiting for you
    // HT-82 changed this line on purpose: an ask under Waiting for you is the same block as in the chat, with numbered rows
    expect(chief).toContain("1. **From the Chief:** what it asks you in your chat with it, labelled Question or Approval, as the same block as in the " +
      "chat, with its ready answers as numbered rows, Type your own answer and × to dismiss it ([The chat](#the-chat)).");
    expect(chief).toContain("Its notification, and its block under [Waiting for you](#what-waits-for-you), open the chat at it.");
    const tools = read("docs/agent-tools.md");
    expect(tools).toContain("`start_chat` is the tool's other name: both work, and the list of tools has only `ask_you`.");
    for (const name of ["waitingItems()", "dismissItem(id)", "#/chat?item=<id>", "answersItem"]) expect(tools).toContain(name);
  });

  // HT-82 QA: an ask is a block in the chat where it was asked (a Coordinator's under its answer), with numbered rows and the
  // asker's pick marked; it folds once answered, dismissed or closed by its asker; Waiting for you leaves out the last answer's.
  it("what the Chief or a Coordinator asks is a block with numbered rows, Recommended on the pick, and folds once done (HT-82)", () => {
    const chief = read("docs/features/chief.md");
    expect(chief).toContain("It shows as a block in the chat where it was asked, with an accent line on its left; a Coordinator's asks show as blocks " +
      "under its answer. Its head says Question or Approval, who asks, the title and the cards. Its ready answers are numbered rows, 1, 2 and 3, and " +
      "the asker's pick says **Recommended**: a click on a row, or its number while a row has the focus, sends that answer, and **Type your own " +
      "answer** makes your next message the answer.");
    expect(chief).toContain('Once it no longer waits, the block folds to one line: "You answered: …", "You dismissed it", or "Closed by HT ' +
      'Coordinator: …" with why, as the Chief or a Coordinator closes its own ask once it no longer matters. A click on the line opens it again, to read.');
    expect(chief).toContain("What a Coordinator asks shows the same way. The asks under the chat's last answer, right above, don't show here again: " +
      "the pill still counts them, and up and down go to them.");
    // the window's own words
    const asks = read("src/lib/asks.ts");
    expect(asks).toContain('export const TYPE_OWN = "Type your own answer";');
    expect(asks).toContain('case "answered": return a.answer ? `You answered: ${a.answer}` : "You answered it";');
    expect(asks).toContain('case "dismissed": return "You dismissed it";');
    expect(asks).toContain('case "closed": return `Closed by ${a.closed!.by}: ${a.closed!.reason}`;');
    expect(read("src/components/chat/AskBlock.tsx")).toContain('<span className="badge outline ask-pick">Recommended</span>');
    // the words that went: Answer and "or type your own answer below"
    expect(chief).not.toContain("with its ready answers, Answer and ×");
    expect(read("src/components/chat/WaitingForYou.tsx")).not.toContain("or type your own answer below");
  });

  // Claude's sheet and T3 Code's box: the oldest ask waits above the text box, and your own answer goes in the box
  it("the oldest ask waits in a sheet above the text box, which takes your own answer, in the window's words", () => {
    const chief = read("docs/features/chief.md");
    const SHEET = "The oldest ask that waits slides up in a sheet above the text box, as in Claude, and is one line in the chat; it isn't " +
      "under Waiting for you and the pill doesn't count it. Its rows work the same, and the chevron folds it. Ctrl+1, Ctrl+2 and on (Cmd+1 " +
      "on macOS) send an answer from anywhere but a terminal, also while you type, and its rows show those keys; a number alone sends one " +
      "while you aren't typing. It has no row to type in: as in T3 Code, while it is there the text box takes your own answer, saying \"Type your " +
      "own answer, or pick one above\", and Send says **Send answer**. To write the Chief something else first, press **Hide for later** or ×.";
    expect(chief.split(SHEET)).toHaveLength(2);
    const at = chief.indexOf(SHEET);
    expect(chief.lastIndexOf("\n- **", at)).toBe(chief.indexOf("\n- **What the Chief asks you**"));
    const box = read("src/components/chat/Composer.tsx");
    expect(box).toContain('placeholder: "Type your own answer, or pick one above"');
    expect(box).toContain('send: "Send answer"');
    const block = read("src/components/chat/AskBlock.tsx");
    expect(block).toContain("Hide for later</button>");
    expect(block).toContain('const keyOf = (n: number) => (sheet ? `${isMac() ? "⌘" : "Ctrl+"}${n + 1}` : String(n + 1));');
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
