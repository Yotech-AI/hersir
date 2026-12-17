// HT-70 QA: docs/features/chief.md says what the row under each block of What waits for you holds, word for word: the
// cards it is about as chips with their open pull request on the left (a click beside the chat, Ctrl+click or Cmd+click
// the card's page, Pull request #316 on GitHub or Bitbucket), filled in by Hersir; the buttons on the right, the main one
// last; the same links under a question or an approval in the chat. Cards that need you no longer name Open card. The
// window's words are the ones the doc names (src/lib/waiting.ts, src/components/chat/WaitingLinks.tsx).
// HT-93: Cards that need you name no card waiting for your deploy: a card waits only while its pull request is open (or it
// has none), and a card in Deploy doesn't wait.
// HT-84: the cards to review are one block, Ready for review, with a row per card: its title and #459 are its links, Send
// back and Merge its buttons (Open on Bitbucket in Merge's place), and a card without a pull request has Open card and Send
// back; the merged line's card is a chip and its #459 a link. The doc names the window's own words (src/lib/waiting.ts,
// src/lib/chatBlocks.ts).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const read = (path) => readFileSync(join(ROOT, path), "utf8");
const chief = read("docs/features/chief.md");
const waiting = read("src/lib/waiting.ts");
const links = read("src/components/chat/WaitingLinks.tsx");
const message = read("src/components/chat/ChatMessage.tsx");

const ROW = `Under its text each block has one row. On the left are the cards it is about, each as a chip with its open pull request: a click on a chip opens the card beside the chat, Ctrl+click (Cmd+click on macOS) its page, and **Pull request #316** opens it on GitHub or Bitbucket. Hersir fills these in from the cards themselves, whoever asks. On the right are its buttons, the main one last. A question or an approval in the chat has the same links under it.`;
const CARDS = `3. **Cards that need you:** a card on hold, with why and Clear hold. The cards waiting for your review are one block, **Ready for review**, with how many ("3 cards"), where the oldest of them would be. It has a row per card, the oldest first, and after five rows "and 2 more". A row's title opens the card beside the chat (Ctrl+click or Cmd+click its page), and its **#459**, with GitHub's or Bitbucket's icon, opens the pull request. Then come the card's identifier, "branch → base", its checks or QA's verdict, **Conflicts** when it has conflicts with its base, the lines and files, and the screenshots. On the right are Send back, which opens a comment field under the row, and **Merge**. Merge is off, and says why, while the pull request has conflicts or its checks failed. On Bitbucket the row has **Open on Bitbucket** in Merge's place: Hersir merges on GitHub only. A card without a pull request says "No pull request", with Open card and Send back. The pill counts each card, and up and down step to the block once. Hide for later hides the whole block; a card that reaches Review later shows it again. A card in Review waits for you unless another person reviews it, so a card the Chief or a Coordinator made waits for you too. It waits while its pull request is open, or when it has none: once Hersir's pull request check sees it merged or closed, the card no longer waits and leaves the block, also while it is still in Review. A card in Deploy doesn't wait here: you deploy from the board.`;

describe("the Chief's doc on the links under each block (HT-70)", () => {
  it("says it word for word, once, under What waits for you, after the list of blocks and before the blocks you dealt with", () => {
    expect(chief.split(ROW)).toHaveLength(2);
    const at = chief.indexOf(ROW);
    expect(chief.lastIndexOf("\n## ", at)).toBe(chief.indexOf("\n## What waits for you"));
    expect(chief.indexOf(CARDS)).toBeGreaterThan(-1);
    expect(chief.indexOf(CARDS)).toBeLessThan(at);
    expect(at).toBeLessThan(chief.indexOf("A block you dealt with leaves;"));
  });

  it("Cards that need you name Open card only for a card to review without a pull request: a row's title opens the card", () => {
    expect(chief.split(CARDS)).toHaveLength(2);
    const section = chief.slice(chief.indexOf("\n## What waits for you"), chief.indexOf("### Why a card is on hold"));
    expect(section.split("Open card")).toHaveLength(2);
    expect(section).toContain('A card without a pull request says "No pull request", with Open card and Send back.');
  });

  it("names the window's own words: Pull request #316, GitHub or Bitbucket; the same links under a question in the chat", () => {
    expect(waiting).toContain("export const pullLink = (n: number): string => `Pull request #${n}`;");
    expect(waiting).toContain('`Open pull request #${n} on ${provider === "bitbucket" ? "Bitbucket" : "GitHub"}`');
    expect(links).toContain('<ItemChip kind="task" itemKey={l.card.id}>');
    // HT-82 changed this on purpose: a question or an approval in the chat is its block (AskBlock), with the links in its head
    expect(message).toContain("{item && id ? <AskBlock id={id} who={who ?? CHIEF_ASKS} seed={item} text={md} /> : <MarkdownView md={md} />}");
    expect(read("src/components/chat/AskBlock.tsx")).toContain("<AskLinks ask={{ taskIds: a.taskIds ?? [], tasks: a.tasks ?? [] }} />");
  });
});

describe("the Chief's doc on the cards to review as one block (HT-84)", () => {
  const blocks = read("src/lib/chatBlocks.ts");
  const MERGED = `A merge by the Chief or a Coordinator leaves a line too, such as "HT Coordinator merged HT-61 · #459", and so does one made on GitHub or Bitbucket: "HT-61 was merged on GitHub · #459". In such a line the card is a chip that opens it beside the chat, and **#459** opens the pull request.`;

  it("Cards that need you describe the block, its rows and its buttons with the window's own words", () => {
    for (const words of ["**Ready for review**", '("3 cards")', '"and 2 more"', "**Conflicts**", "**Open on Bitbucket**", '"No pull request"']) {
      expect(CARDS, words).toContain(words);
    }
    expect(waiting).toContain('export const READY_FOR_REVIEW = "Ready for review";');
    expect(waiting).toContain('export const cardCount = (n: number): string => `${n} ${n === 1 ? "card" : "cards"}`;');
    expect(waiting).toContain('export const NO_PULL_REQUEST = "No pull request";');
    expect(waiting).toContain('export const OPEN_ON_BITBUCKET = "Open on Bitbucket";');
    expect(blocks).toContain('export const CONFLICTS = "Conflicts";');
  });

  it("the merged line's paragraph says its card is a chip and its #459 a link, once, after the list of blocks", () => {
    expect(chief.split(MERGED)).toHaveLength(2);
    expect(chief.indexOf(MERGED)).toBeGreaterThan(chief.indexOf(CARDS));
    expect(chief.indexOf(MERGED)).toBeGreaterThan(chief.indexOf("A block you dealt with leaves;"));
    expect(message).toContain('m.meta?.kind === "merged" ? <MergedText m={m} /> : m.bodyMd');
  });
});
